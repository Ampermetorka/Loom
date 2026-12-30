use crate::window::Surface;
use gpui::{Bounds, DevicePixels, DrawOutcome, LayerTarget, Scene, Size, SystemLayer};
use gpui_renderer_wgpu::{WgpuContext, WgpuRenderer, wgpu};
use ndk::native_window::NativeWindow;
use ndk_sys::{AHardwareBuffer, AHardwareBuffer_UsageFlags, AIMAGE_FORMATS, AImage, AImageReader, ANativeWindow, ARect};
use std::{ffi::{CStr, c_char, c_void}, ptr::{NonNull, null_mut}, sync::{Arc, OnceLock}};

type Control = *mut c_void;
type Transaction = *mut c_void;
type Stats = *mut c_void;
type Complete = unsafe extern "C" fn(*mut c_void, Stats);

struct Api {
    create: unsafe extern "C" fn(*mut ANativeWindow, *const c_char) -> Control,
    release: unsafe extern "C" fn(Control),
    begin: unsafe extern "C" fn() -> Transaction,
    delete: unsafe extern "C" fn(Transaction),
    apply: unsafe extern "C" fn(Transaction),
    reparent: unsafe extern "C" fn(Transaction, Control, Control),
    order: unsafe extern "C" fn(Transaction, Control, i32),
    geometry: unsafe extern "C" fn(Transaction, Control, *const ARect, *const ARect, i32),
    buffer: unsafe extern "C" fn(Transaction, Control, *mut AHardwareBuffer, i32),
    complete: unsafe extern "C" fn(Transaction, *mut c_void, Complete),
    fence: unsafe extern "C" fn(Stats, Control) -> i32,
    reader: unsafe extern "C" fn(i32, i32, i32, u64, i32, *mut *mut AImageReader) -> i32,
    window: unsafe extern "C" fn(*mut AImageReader, *mut *mut ANativeWindow) -> i32,
    close: unsafe extern "C" fn(*mut AImageReader),
    acquire: unsafe extern "C" fn(*mut AImageReader, *mut *mut AImage, *mut i32) -> i32,
    hardware: unsafe extern "C" fn(*mut AImage, *mut *mut AHardwareBuffer) -> i32,
    retire: unsafe extern "C" fn(*mut AImage, i32),
}

impl Api {
    fn submit(&self, tx: Transaction, previous: [Option<Buffer>; 2]) {
        unsafe {
            if previous.iter().any(Option::is_some) {
                (self.complete)(tx, Box::into_raw(Box::new(previous)).cast(), released);
            }
            (self.apply)(tx);
            (self.delete)(tx);
        }
    }

    fn load() -> Option<&'static Self> {
        static API: OnceLock<Option<Api>> = OnceLock::new();
        API.get_or_init(|| {
            let android = unsafe { libc::dlopen(c"libandroid.so".as_ptr(), libc::RTLD_NOW) };
            let media = unsafe { libc::dlopen(c"libmediandk.so".as_ptr(), libc::RTLD_NOW) };
            let load = || {
                if android.is_null() || media.is_null() { return None; }
                macro_rules! symbol {
                    ($library:expr, $name:expr) => {{
                        let ptr = NonNull::new(unsafe { libc::dlsym($library, $name.as_ptr()) })?;
                        unsafe { std::mem::transmute(ptr.as_ptr()) }
                    }};
                }
                Some(Api {
                    create: symbol!(android, c"ASurfaceControl_createFromWindow"),
                    release: symbol!(android, c"ASurfaceControl_release"),
                    begin: symbol!(android, c"ASurfaceTransaction_create"),
                    delete: symbol!(android, c"ASurfaceTransaction_delete"),
                    apply: symbol!(android, c"ASurfaceTransaction_apply"),
                    reparent: symbol!(android, c"ASurfaceTransaction_reparent"),
                    order: symbol!(android, c"ASurfaceTransaction_setZOrder"),
                    geometry: symbol!(android, c"ASurfaceTransaction_setGeometry"),
                    buffer: symbol!(android, c"ASurfaceTransaction_setBuffer"),
                    complete: symbol!(android, c"ASurfaceTransaction_setOnComplete"),
                    fence: symbol!(android, c"ASurfaceTransactionStats_getPreviousReleaseFenceFd"),
                    reader: symbol!(media, c"AImageReader_newWithUsage"),
                    window: symbol!(media, c"AImageReader_getWindow"),
                    close: symbol!(media, c"AImageReader_delete"),
                    acquire: symbol!(media, c"AImageReader_acquireNextImageAsync"),
                    hardware: symbol!(media, c"AImage_getHardwareBuffer"),
                    retire: symbol!(media, c"AImage_deleteAsync"),
                })
            };
            let api = load();
            if api.is_none() {
                for library in [android, media] {
                    if !library.is_null() { unsafe { libc::dlclose(library); } }
                }
            }
            api
        }).as_ref()
    }
}

struct Owner {
    api: &'static Api,
    control: Control,
    reader: *mut AImageReader,
}

impl Drop for Owner {
    fn drop(&mut self) {
        unsafe {
            if !self.reader.is_null() { (self.api.close)(self.reader); }
            (self.api.release)(self.control);
        }
    }
}

struct Buffer {
    owner: Arc<Owner>,
    image: *mut AImage,
    hardware: *mut AHardwareBuffer,
    fence: i32,
}

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { (self.owner.api.retire)(self.image, self.fence); }
    }
}

unsafe extern "C" fn released(context: *mut c_void, stats: Stats) {
    let mut previous = unsafe { Box::from_raw(context.cast::<[Option<Buffer>; 2]>()) };
    for buffer in previous.iter_mut().flatten() {
        buffer.fence = unsafe { (buffer.owner.api.fence)(stats, buffer.owner.control) };
    }
}

struct Target {
    surface: wgpu::Surface<'static>,
    size: Size<DevicePixels>,
    shown: Option<Buffer>,
    owner: Arc<Owner>,
}

impl Target {
    fn open(api: &'static Api, parent: &NativeWindow, gpu: &WgpuContext, size: Size<DevicePixels>, name: &CStr) -> Option<Self> {
        let (width, height) = (size.width.0, size.height.0);
        let max = gpu.device.limits().max_texture_dimension_2d as i32;
        if width <= 0 || height <= 0 || width > max || height > max { return None; }
        let control = unsafe { (api.create)(parent.ptr().as_ptr(), name.as_ptr()) };
        if control.is_null() { return None; }
        let mut owner = Owner { api, control, reader: null_mut() };
        let format = AIMAGE_FORMATS::AIMAGE_FORMAT_RGBA_8888.0 as i32;
        let usage = AHardwareBuffer_UsageFlags::AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE.0 as u64;
        let mut window = null_mut();
        if unsafe { (api.reader)(width, height, format, usage, 2, &mut owner.reader) } != 0 || owner.reader.is_null()
            || unsafe { (api.window)(owner.reader, &mut window) } != 0 { return None; }
        let native = unsafe { NativeWindow::clone_from_ptr(NonNull::new(window)?) };
        let surface = gpu.instance.create_surface(Surface::new(native)).ok()?;
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC
            | (caps.usages & wgpu::TextureUsages::TEXTURE_BINDING);
        if !caps.formats.contains(&format) || !caps.usages.contains(usage) { return None; }
        surface.configure(&gpu.device, &wgpu::SurfaceConfiguration {
            usage, format, width: width as u32, height: height as u32,
            color_space: wgpu::SurfaceColorSpace::Auto,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 1,
            alpha_mode: *caps.alpha_modes.first()?,
            view_formats: Vec::new(),
        });
        Some(Self { surface, size, shown: None, owner: Arc::new(owner) })
    }

    fn draw(&self, gpu: &WgpuContext, renderer: &mut WgpuRenderer, scene: &Scene) -> Option<Buffer> {
        let wgpu::CurrentSurfaceTexture::Success(frame) = self.surface.get_current_texture() else { return None };
        renderer.draw_layer(scene, &frame.texture, &[Bounds::new(Default::default(), self.size)]).ok()?;
        gpu.queue.present(frame);
        let (mut image, mut fence) = (null_mut(), -1);
        let api = self.owner.api;
        if unsafe { (api.acquire)(self.owner.reader, &mut image, &mut fence) } != 0 || image.is_null() { return None; }
        let mut buffer = Buffer { owner: self.owner.clone(), image, hardware: null_mut(), fence };
        if unsafe { (api.hardware)(image, &mut buffer.hardware) } != 0 || buffer.hardware.is_null() { return None; }
        Some(buffer)
    }

    fn set(&mut self, tx: Transaction, mut buffer: Buffer, order: i32) -> Option<Buffer> {
        let owner = &self.owner;
        unsafe {
            (owner.api.order)(tx, owner.control, order);
            (owner.api.buffer)(tx, owner.control, buffer.hardware, std::mem::replace(&mut buffer.fence, -1));
        }
        self.shown.replace(buffer)
    }
}

fn rect(bounds: Bounds<DevicePixels>) -> ARect {
    ARect { left: bounds.left().0, top: bounds.top().0, right: bounds.right().0, bottom: bounds.bottom().0 }
}

fn area(size: Size<DevicePixels>) -> u64 {
    u64::from(size.width) * u64::from(size.height)
}

struct Targets {
    root: Target,
    content: Target,
    plan: Option<SystemLayer>,
}

impl Drop for Targets {
    fn drop(&mut self) {
        let api = self.root.owner.api;
        unsafe {
            let tx = (api.begin)();
            if !tx.is_null() {
                for target in [&self.root, &self.content] {
                    (api.reparent)(tx, target.owner.control, null_mut());
                }
                api.submit(tx, [self.root.shown.take(), self.content.shown.take()]);
            }
        }
    }
}

#[derive(Default)]
struct Counts {
    draws: u64,
    pixels: u64,
    transactions: u64,
    roots: u64,
    root_pixels: u64,
    refused: u64,
    inline: u64,
    inline_pixels: u64,
    proposals: u64,
    proposed_pixels: u64,
    busy: u64,
    unchanged: u64,
    peak_acquired: usize,
}

pub(crate) struct Layers {
    api: &'static Api,
    targets: Option<Targets>,
    counts: Counts,
    failed: bool,
}

pub fn system_layer_mode() -> Option<bool> {
    let mut value = [0; libc::PROP_VALUE_MAX as usize];
    let count = unsafe { libc::__system_property_get(c"debug.loom.system_layers".as_ptr(), value.as_mut_ptr()) };
    match (count, value[0] as u8) {
        (1, b'0') => Some(false),
        (1, b'1') => Some(true),
        _ => gpui::system_layers_enabled().then_some(true),
    }
}

impl Layers {
    pub(crate) fn open() -> Option<Box<Self>> {
        let enabled = system_layer_mode()?;
        let api = Api::load()?;
        log::info!("system layers enabled={enabled}");
        Some(Box::new(Self { api, targets: None, counts: Counts::default(), failed: !enabled }))
    }

    pub(crate) fn reset(&mut self) {
        self.targets = None;
    }

    pub(crate) fn active(&self) -> bool {
        self.targets.is_some()
    }

    pub(crate) fn inline(&mut self, size: Size<DevicePixels>) {
        self.reset();
        self.counts.inline += 1;
        self.counts.inline_pixels += area(size);
        self.report();
    }

    pub(crate) fn reserve(&mut self, parent: &NativeWindow, size: Size<DevicePixels>, gpu: &WgpuContext, renderer: &WgpuRenderer, layer: &SystemLayer) -> Option<LayerTarget> {
        self.counts.proposals += 1;
        self.counts.proposed_pixels += area(layer.clip.size);
        if self.failed || crate::PROTECTED.get() { return None; }
        if renderer.layer_format() != Some(wgpu::TextureFormat::Rgba8Unorm) || !renderer.supports_backdrop_effects()
            || !layer.opaque || layer.opacity != 1.
            || layer.clip != Bounds::new(layer.position, layer.crop.size) || layer.crop.is_empty()
            || !layer.crop.is_contained_within(&Bounds::new(Default::default(), layer.size))
            || !layer.clip.is_contained_within(&Bounds::new(Default::default(), size))
            || layer.size.width > size.width || layer.size.height.0 > size.height.0.checked_mul(2)? {
            self.counts.refused += 1;
            return None;
        }
        if self.targets.is_none() {
            self.targets = Target::open(self.api, parent, gpu, size, c"GPUI frame").and_then(|root| {
                let content = Target::open(self.api, parent, gpu, layer.size, c"GPUI content")?;
                Some(Targets { root, content, plan: None })
            });
            if self.targets.is_none() {
                self.failed = true;
                self.counts.refused += 1;
                log::warn!("system layers could not reserve targets");
                return None;
            }
        }
        let targets = self.targets.as_ref()?;
        if targets.content.size != layer.size || targets.root.size != size {
            self.counts.refused += 1;
            return None;
        }
        Some(match &targets.plan {
            Some(old) if old.id == layer.id && old.revision == layer.revision => LayerTarget::Reuse,
            _ => LayerTarget::Draw,
        })
    }

    pub(crate) fn draw(&mut self, gpu: &WgpuContext, renderer: &mut WgpuRenderer, scene: &Scene) -> DrawOutcome {
        if crate::PROTECTED.get() { return DrawOutcome::Deferred; }
        if let Some(outcome) = self.present(gpu, renderer, scene) { return outcome; }
        self.failed = true;
        self.counts.refused += 1;
        log::warn!("system layers refused during presentation");
        DrawOutcome::Deferred
    }

    fn present(&mut self, gpu: &WgpuContext, renderer: &mut WgpuRenderer, scene: &Scene) -> Option<DrawOutcome> {
        let [frame] = scene.system_layers.as_slice() else { return None };
        let targets = self.targets.as_mut()?;
        let layer = &frame.layer;
        if self.failed || targets.content.size != layer.size || renderer.device_lost() { return None; }
        let root_dirty = targets.plan.is_none() || !renderer.shows(scene);
        if !root_dirty && targets.plan.as_ref() == Some(layer) {
            self.counts.unchanged += 1;
            return Some(DrawOutcome::Unchanged);
        }
        let dirty = targets.plan.as_ref().is_none_or(|old| old.id != layer.id || old.revision != layer.revision);
        if (root_dirty && Arc::strong_count(&targets.root.owner) > 2) || (dirty && Arc::strong_count(&targets.content.owner) > 2) {
            self.counts.busy += 1;
            return Some(DrawOutcome::Deferred);
        }
        let content = if dirty { Some(targets.content.draw(gpu, renderer, frame.content.as_deref()?)?) } else { None };
        let root = if root_dirty { Some(targets.root.draw(gpu, renderer, scene)?) } else { None };
        let api = self.api;
        let tx = unsafe { (api.begin)() };
        if tx.is_null() { return None; }
        let mut previous = [None, None];
        if let Some(buffer) = root {
            previous[0] = targets.root.set(tx, buffer, 1);
            self.counts.roots += 1;
            self.counts.root_pixels += area(targets.root.size);
            renderer.record_layer_frame(scene);
        }
        if let Some(buffer) = content {
            previous[1] = targets.content.set(tx, buffer, 2);
            self.counts.draws += 1;
            self.counts.pixels += area(layer.size);
        }
        unsafe {
            (api.geometry)(tx, targets.content.owner.control, &rect(layer.crop), &rect(layer.clip), 0);
        }
        let held = Arc::strong_count(&targets.content.owner) + Arc::strong_count(&targets.root.owner) - 2;
        self.counts.peak_acquired = held.max(self.counts.peak_acquired);
        api.submit(tx, previous);
        targets.plan = Some(layer.clone());
        self.counts.transactions += 1;
        self.report();
        Some(DrawOutcome::Presented)
    }

    fn report(&self) {
        let Counts { draws, pixels, transactions, roots, root_pixels, refused, inline, inline_pixels,
            proposals, proposed_pixels, busy, unchanged, peak_acquired } = self.counts;
        if !(transactions + inline).is_multiple_of(100) { return; }
        let (content, root, images) = self.targets.as_ref().map_or((0, 0, 0), |targets| {
            (area(targets.content.size) * 4, area(targets.root.size) * 4,
                Arc::strong_count(&targets.content.owner) + Arc::strong_count(&targets.root.owner) - 2)
        });
        log::info!("system layers inline={inline} inline_pixels={inline_pixels} proposals={proposals} proposed_pixels={proposed_pixels} transactions={transactions} draws={draws} pixels={pixels} layer_copies=0 roots={roots} root_pixels={root_pixels} refused={refused} busy={busy} unchanged={unchanged} content_bytes={content} root_bytes={root} acquired={images} peak_acquired={peak_acquired}");
    }
}
