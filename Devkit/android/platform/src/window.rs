use crate::{
    activity, display::AndroidDisplay, motion::Motion, pacing::Pacing, platform::stroke, signal,
    text_input::TextInput,
};
use gpui::{
    BackdropEffect, BackgroundExecutor, Bounds, Capslock, DevicePixels, DrawOutcome, EffectBuild, EffectState, GpuSpecs, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, ModifiersChangedEvent, Pixels,
    PlatformAtlas, PlatformDisplay, PlatformInput, PlatformWindow, Point, RequestFrameOptions, Scene, Size, TextInputConfiguration, WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowCallbacks,
    WindowInsets, WindowVisibility, px, size,
};
use gpui_renderer_wgpu::{GpuContext, WgpuRenderer, WgpuSurfaceConfig};
use ndk::{
    native_window::NativeWindow,
    trace::{Section, is_trace_enabled},
};
use raw_window_handle::{AndroidDisplayHandle, AndroidNdkWindowHandle, DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub struct Surface(NativeWindow);

impl Surface {
    pub fn new(window: NativeWindow) -> Self {
        Self(window)
    }

    fn size(&self) -> Size<DevicePixels> {
        size(DevicePixels(self.0.width().max(1)), DevicePixels(self.0.height().max(1)))
    }

    fn config(&self) -> WgpuSurfaceConfig {
        WgpuSurfaceConfig { size: self.size(), transparent: false, preferred_present_mode: Some(gpui_renderer_wgpu::wgpu::PresentMode::Mailbox) }
    }
}

impl HasWindowHandle for Surface {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let handle = AndroidNdkWindowHandle::new(self.0.ptr().cast());
        Ok(unsafe { WindowHandle::borrow_raw(handle.into()) })
    }
}

impl HasDisplayHandle for Surface {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(unsafe { DisplayHandle::borrow_raw(AndroidDisplayHandle::new().into()) })
    }
}

pub fn appearance() -> WindowAppearance {
    if activity::surroundings().chrome_dark { WindowAppearance::Dark } else { WindowAppearance::Light }
}

struct State {
    layers: Option<Box<crate::layers::Layers>>,
    renderer: WgpuRenderer,
    surface: Option<Surface>,
    is_given_back: bool,
    size: Size<DevicePixels>,
    scale: f32,
    appearance: WindowAppearance,
    insets: WindowInsets,
}

pub struct WindowInner {
    pub callbacks: Rc<WindowCallbacks>,
    background_executor: BackgroundExecutor,
    gpu: GpuContext,
    state: RefCell<State>,
    pointer: Cell<Point<Pixels>>,
    modifiers: Cell<Modifiers>,
    background: Cell<WindowBackgroundAppearance>,
    preparing: Cell<bool>,
    last_draw: Cell<Option<Instant>>,
    needs_frame: Cell<bool>,
    needs_redraw: Cell<bool>,
    pacing: RefCell<Pacing>,
    motion: Motion,
    is_active: Cell<bool>,
    is_visible: Cell<bool>,
    paused_particles: Cell<bool>,
    is_closed: Cell<bool>,
}

impl WindowInner {
    pub fn is_closed(&self) -> bool {
        self.is_closed.get()
    }

    pub fn is_active(&self) -> bool {
        self.is_active.get()
    }

    pub fn attach(&self, surface: &Surface) {
        let mut state = self.state.borrow_mut();
        if let Some(layers) = &mut state.layers { layers.reset(); }
        let attached = if state.is_given_back {
            state.renderer.recover(surface)
        } else {
            let gpu = self.gpu.borrow();
            let Some(context) = gpu.as_ref() else { return };
            state.renderer.replace_surface(surface, surface.config(), &context.instance)
        };
        match attached {
            Ok(()) => (state.surface, state.is_given_back) = (Some(surface.clone()), false),
            Err(error) => log::error!("surface: {error:#}"),
        }
        self.require_redraw(90);
    }

    pub fn detach(&self) {
        self.motion.stop();
        let mut state = self.state.borrow_mut();
        if let Some(layers) = &mut state.layers { layers.reset(); }
        state.renderer.unconfigure_surface();
        state.surface = None;
    }

    pub fn prepare_layers(self: &Rc<Self>, executor: &gpui::ForegroundExecutor) {
        use gpui_renderer_wgpu::TransitionResource::*;
        crate::fonts::collect_emoji(self.state.borrow().scale);
        let weak = Rc::downgrade(self);
        let worker = executor.background_executor();
        executor.spawn_when_idle(None, async move {
            let mut steps = [Layer, Images, Instances, Uploads, Uniforms].into_iter();
            let mut interval = 16;
            for _ in 0..90 {
                worker.timer(Duration::from_millis(interval)).await;
                interval = 16;
                let Some(window) = weak.upgrade() else { break };
                if !window.preparing.get() || window.is_closed() { break; }
                if !window.is_active() || window.wants_frame() { continue; }
                if window.last_draw.get().is_none_or(|at| at.elapsed() < Duration::from_millis(48)) { continue; }
                let mut state = window.state.borrow_mut();
                if state.surface.is_none() { continue; }
                interval = 8;
                if let Some(next) = steps.next() {
                    if matches!(next, Images) && state.renderer.sprite_atlas().memory_stats().image_bytes != 0 { continue; }
                    state.renderer.prepare_transition(next);
                } else if !crate::fonts::prepare_emoji() {
                    break;
                }
            }
            crate::fonts::stop_collecting();
            if let Some(window) = weak.upgrade() {
                window.preparing.set(false);
            }
        }).detach();
    }

    pub fn give_back(&self, pressure: bool) {
        self.preparing.set(false);
        let mut state = self.state.borrow_mut();
        if state.is_given_back {
            return;
        }
        if state.surface.is_some() || !pressure {
            state.renderer.release_idle_buffers();
            return;
        }
        state.renderer.forget_uploads();
        state.renderer.destroy();
        state.renderer.sprite_atlas().schedule_reclaim_poll();
        state.is_given_back = true;
    }

    fn require_redraw(&self, reason: u32) {
        crate::requested(reason);
        self.needs_redraw.set(true);
        self.needs_frame.set(true);
    }

    pub fn update(&self, is_active: bool) {
        let (is_resized, is_recolored, is_visible, content, scale, moved) = {
            let mut state = self.state.borrow_mut();
            let size = state.surface.as_ref().map_or(state.size, Surface::size);
            let scale = activity::scale();
            let is_resized = size != state.size || scale != state.scale;
            if is_resized {
                if let Some(layers) = &mut state.layers { layers.reset(); }
                state.renderer.update_drawable_size(size);
                (state.size, state.scale) = (size, scale);
            }
            let appearance = appearance();
            let is_recolored = std::mem::replace(&mut state.appearance, appearance) != appearance;
            let insets = activity::surroundings().window_insets(scale);
            let moved = (state.insets != insets).then(|| insets.clone());
            state.insets = insets;
            (is_resized, is_recolored, state.surface.is_some(), content_size(&state), scale, moved)
        };
        if is_resized {
            self.callbacks.resize.with(|callback| callback(content, scale));
            self.require_redraw(91);
        }
        if let Some(insets) = moved {
            self.callbacks.insets_changed.with(|callback| callback(insets));
        }
        if is_recolored {
            self.callbacks.appearance_changed.with(|callback| callback());
            self.require_redraw(92);
        }
        if self.is_visible.replace(is_visible) != is_visible {
            self.callbacks.visibility_change.with(|callback| callback(self.visibility()));
        }
        let pause = activity::pause_particles();
        if self.paused_particles.replace(pause) && !pause && is_visible {
            self.require_redraw(98);
        }
        if self.is_active.replace(is_active) != is_active {
            if !is_active {
                self.motion.stop();
            }
            self.callbacks.active_status_change.with(|callback| callback(is_active));
        }
    }

    fn visibility(&self) -> WindowVisibility {
        if self.is_visible.get() { WindowVisibility::Visible } else { WindowVisibility::Hidden }
    }

    pub fn dispatch(&self, input: PlatformInput) -> bool {
        if matches!(&input, PlatformInput::Touch(_) | PlatformInput::Scroll(_)) { self.preparing.set(false); }
        match &input {
            PlatformInput::Touch(touch) => {
                if touch.phase == gpui::TouchPhase::Started {
                    self.begin_motion();
                }
                self.pointer.set(touch.position);
            }
            PlatformInput::Scroll(scroll) => self.pointer.set(scroll.position),
            _ => {}
        }
        self.callbacks.dispatch_input(input)
    }

    pub fn change_modifiers(&self, modifiers: Modifiers) {
        if self.modifiers.replace(modifiers) != modifiers {
            self.dispatch(PlatformInput::ModifiersChanged(ModifiersChangedEvent { modifiers, capslock: Capslock::default() }));
        }
    }

    pub fn key(&self, keystroke: Keystroke, pressed: bool, is_held: bool) {
        self.change_modifiers(keystroke.modifiers);
        if !pressed {
            self.dispatch(PlatformInput::KeyUp(KeyUpEvent { keystroke }));
            return;
        }
        let is_command = keystroke.modifiers.control || keystroke.modifiers.platform;
        let text = keystroke.key_char.clone().filter(|_| !is_command);
        let is_handled = self.dispatch(PlatformInput::KeyDown(KeyDownEvent { keystroke, is_held, prefer_character_input: false }));
        if let Some(text) = text.filter(|_| !is_handled) {
            self.callbacks.input_handler.with(|handler| handler.replace_text_in_range(None, &text));
        }
    }

    pub fn press(&self, name: &str, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.key(stroke(name, modifiers), pressed, false);
        }
        self.change_modifiers(Modifiers::default());
    }

    fn wants_frame(&self) -> bool {
        self.needs_frame.get() && self.is_visible.get()
    }

    pub fn next_frame(&self) -> Option<Instant> {
        if !self.wants_frame() {
            return None;
        }
        let now = Instant::now();
        let mut pacing = self.pacing.borrow_mut();
        if pacing.ask(now) {
            signal::ask();
        }
        Some(pacing.next(now))
    }

    pub fn refreshed(&self) -> Option<Duration> {
        let mut pacing = self.pacing.borrow_mut();
        let is_measured = signal::take().is_some_and(|at| pacing.signal(at));
        let is_told = signal::interval().is_some_and(|interval| pacing.told(interval));
        (is_measured || is_told).then(|| pacing.interval())
    }

    pub fn finger_moved(&self) {
        self.pacing.borrow_mut().moved(Instant::now());
    }

    pub fn finger_left(&self) {
        self.pacing.borrow_mut().left();
    }

    pub fn worked(&self) {
        self.pacing.borrow_mut().worked(Instant::now());
    }

    fn begin_motion(&self) {
        if self.is_active() && self.is_visible.get() {
            self.motion.start(self.pacing.borrow().interval());
        }
    }

    pub fn show_frame(&self) {
        if !self.wants_frame() {
            self.motion.stop();
            return;
        }
        let start = Instant::now();
        let Some(time) = self.pacing.borrow_mut().show(start) else { return };
        let _frame = traced("Loom frame");
        self.recover();
        self.needs_frame.set(false);
        let force_render = self.needs_redraw.take();
        let options = RequestFrameOptions { require_presentation: force_render, force_render, ..RequestFrameOptions::default() };
        signal::at(time, || self.callbacks.request_frame.with(|callback| callback(options)));
        self.motion.report(self.pacing.borrow().interval(), start.elapsed());
        if self.wants_frame() {
            self.begin_motion();
        } else {
            self.motion.stop();
        }
    }

    fn recover(&self) {
        let mut state = self.state.borrow_mut();
        let State { renderer, surface: Some(surface), layers, .. } = &mut *state else { return };
        if !renderer.device_lost() {
            return;
        }
        if let Some(layers) = layers { layers.reset(); }
        if let Err(error) = renderer.recover(surface) {
            log::error!("graphics: {error:#}");
        }
        crate::requested(94);
        self.needs_redraw.set(true);
    }

    fn draw(&self, scene: &Scene, required: bool) -> DrawOutcome {
        let mut state = self.state.borrow_mut();
        if state.surface.is_none() {
            return DrawOutcome::Deferred;
        }
        if signal::in_frame() && !self.needs_redraw.get() {
            self.needs_frame.set(false);
        }
        if !scene.system_layers.is_empty() {
            let State { renderer, layers: Some(layers), .. } = &mut *state else { return DrawOutcome::Deferred };
            let gpu = self.gpu.borrow();
            let Some(context) = gpu.as_ref() else { return DrawOutcome::Deferred };
            let _draw = traced("Loom layers");
            let outcome = layers.draw(context, renderer, scene);
            if matches!(outcome, DrawOutcome::Deferred) || renderer.needs_redraw() {
                self.require_redraw(93);
            }
            return outcome;
        }
        let leaving = state.layers.as_deref().is_some_and(crate::layers::Layers::active);
        if !leaving && !required && !self.needs_redraw.get() && state.renderer.shows(scene) {
            return DrawOutcome::Unchanged;
        }
        let is_presented = {
            let _draw = traced("Loom draw");
            state.renderer.draw(scene)
        };
        if state.renderer.needs_redraw() {
            self.require_redraw(93);
        }
        if is_presented {
            let size = state.size;
            if let Some(layers) = &mut state.layers { layers.inline(size); }
            if self.preparing.get() { self.last_draw.set(Some(Instant::now())); }
            return DrawOutcome::Presented;
        }
        crate::requested(95);
        self.needs_frame.set(true);
        DrawOutcome::Deferred
    }
}

fn traced(name: &str) -> Option<Section> {
    is_trace_enabled().then(|| Section::new(name).ok()).flatten()
}

fn content_size(state: &State) -> Size<Pixels> {
    state.size.map(|side| px(side.0 as f32 / state.scale))
}

pub struct AndroidWindow {
    inner: Rc<WindowInner>,
    display: Rc<AndroidDisplay>,
    text_input: Rc<RefCell<TextInput>>,
}

impl AndroidWindow {
    pub fn new(
        gpu: GpuContext,
        background_executor: BackgroundExecutor,
        surface: Surface,
        display: Rc<AndroidDisplay>,
        text_input: Rc<RefCell<TextInput>>,
        prepare: impl FnOnce(&gpui_renderer_wgpu::WgpuContext),
    ) -> anyhow::Result<Self> {
        let renderer = WgpuRenderer::new_with_options(gpu.clone(), &surface, surface.config(), None, false, prepare)?;
        if let Some(specs) = renderer.gpu_specs() {
            log::info!("{specs:?}");
        }
        let scale = activity::scale();
        let insets = activity::surroundings().window_insets(scale);
        let state = State { renderer, layers: crate::layers::Layers::open(), size: surface.size(), surface: Some(surface), is_given_back: false, scale, appearance: appearance(), insets };
        let inner = WindowInner {
            callbacks: Rc::default(),
            background_executor,
            gpu,
            state: RefCell::new(state),
            pointer: Cell::default(),
            modifiers: Cell::default(),
            background: Cell::new(WindowBackgroundAppearance::Opaque),
            preparing: Cell::new(true),
            last_draw: Cell::new(None),
            needs_frame: Cell::new(true),
            needs_redraw: Cell::new(true),
            pacing: RefCell::default(),
            motion: Motion::default(),
            is_active: Cell::new(true),
            is_visible: Cell::new(true),
            paused_particles: Cell::new(false),
            is_closed: Cell::new(false),
        };
        Ok(Self {
            inner: Rc::new(inner),
            display,
            text_input,
        })
    }

    pub fn inner(&self) -> Rc<WindowInner> {
        self.inner.clone()
    }
}

impl Drop for AndroidWindow {
    fn drop(&mut self) {
        self.inner.is_closed.set(true);
        self.inner.detach();
    }
}

impl HasWindowHandle for AndroidWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

impl HasDisplayHandle for AndroidWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::android())
    }
}

impl PlatformWindow for AndroidWindow {
    fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(Point::default(), self.content_size())
    }

    fn is_maximized(&self) -> bool {
        false
    }

    fn window_bounds(&self) -> WindowBounds {
        WindowBounds::Windowed(self.bounds())
    }

    fn content_size(&self) -> Size<Pixels> {
        content_size(&self.inner.state.borrow())
    }

    fn insets(&self) -> WindowInsets {
        self.inner.state.borrow().insets.clone()
    }

    fn resize(&mut self, _size: Size<Pixels>) {}

    fn scale_factor(&self) -> f32 {
        self.inner.state.borrow().scale
    }

    fn appearance(&self) -> WindowAppearance {
        appearance()
    }

    fn display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        Some(self.display.clone())
    }

    fn mouse_position(&self) -> Point<Pixels> {
        self.inner.pointer.get()
    }

    fn modifiers(&self) -> Modifiers {
        self.inner.modifiers.get()
    }

    fn capslock(&self) -> Capslock {
        Capslock::default()
    }

    fn activate(&self) {}

    fn is_active(&self) -> bool {
        self.inner.is_active()
    }

    fn visibility(&self) -> WindowVisibility {
        self.inner.visibility()
    }

    fn is_hovered(&self) -> bool {
        self.inner.is_active()
    }

    fn background_appearance(&self) -> WindowBackgroundAppearance {
        self.inner.background.get()
    }

    fn set_background_appearance(&self, background: WindowBackgroundAppearance) {
        self.inner.background.set(background);
    }

    fn set_title(&mut self, _title: &str) {}

    fn minimize(&self) {
        activity::loom_android_leave();
    }

    fn zoom(&self) {}

    fn toggle_fullscreen(&self) {}

    fn is_fullscreen(&self) -> bool {
        false
    }

    fn frame_waker(&self) -> Option<Rc<dyn Fn()>> {
        let inner = Rc::downgrade(&self.inner);
        Some(Rc::new(move || {
            if let Some(inner) = inner.upgrade() {
                crate::requested(96);
                inner.needs_frame.set(true);
            }
        }))
    }

    fn callbacks(&self) -> Rc<WindowCallbacks> {
        self.inner.callbacks.clone()
    }

    fn draw(&self, scene: &Scene) -> DrawOutcome {
        self.inner.draw(scene, true)
    }

    fn system_layer_target(&self, layer: &gpui::SystemLayer) -> Option<gpui::LayerTarget> {
        let mut state = self.inner.state.borrow_mut();
        let State { renderer, layers, surface, size, .. } = &mut *state;
        let gpu = self.inner.gpu.borrow();
        layers.as_mut()?.reserve(&surface.as_ref()?.0, *size, gpu.as_ref()?, renderer, layer)
    }

    fn draw_if_changed(&self, scene: &Scene) -> DrawOutcome {
        self.inner.draw(scene, false)
    }

    fn schedule_frame(&self) {
        crate::requested(97);
        if !self.inner.needs_frame.replace(true) && signal::starts_motion() {
            self.inner.begin_motion();
        }
    }

    fn sprite_atlas(&self) -> Rc<dyn PlatformAtlas> {
        self.inner.state.borrow().renderer.sprite_atlas().clone()
    }

    fn gpu_specs(&self) -> Option<GpuSpecs> {
        self.inner.state.borrow().renderer.gpu_specs()
    }

    fn initial_effect_frame_time(&self) -> Option<std::time::Duration> {
        self.inner.state.borrow().renderer.initial_effect_frame_time(&self.inner.background_executor)
    }

    fn supports_backdrop_effects(&self) -> bool {
        self.inner.state.borrow().renderer.supports_backdrop_effects()
    }

    fn prepare_backdrop_effect(&self, effect: &BackdropEffect) -> (EffectState, Option<EffectBuild>) {
        self.inner.state.borrow().renderer.prepare_backdrop_effect(effect)
    }

    fn set_text_input_configuration(&mut self, _configuration: TextInputConfiguration) {}

    fn show_soft_keyboard(&self) {
        self.text_input.borrow().show_again();
    }

    fn update_ime_position(&self, _bounds: Bounds<Pixels>) {}
}
