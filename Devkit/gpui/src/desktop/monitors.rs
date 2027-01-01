use super::{
    panes,
    screens::{Connected, LoomScreen, numbers, ordered, rate},
};
use futures::{StreamExt, channel::mpsc};
use gpui::{App, Bounds, Pixels, Window};
use safer_ffi::prelude::*;
use std::{
    cell::Cell,
    sync::{LazyLock, Mutex, PoisonError},
    time::Duration,
};

mod wayland;
mod x11;

const SETTLE: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Monitor {
    bounds: Area,
    work: Area,
    scale: f64,
    refresh: f64,
    primary: bool,
}

impl From<Bounds<Pixels>> for Area {
    fn from(Bounds { origin, size }: Bounds<Pixels>) -> Self {
        Self { x: origin.x.into(), y: origin.y.into(), width: size.width.into(), height: size.height.into() }
    }
}

impl Area {
    fn size(self) -> f64 {
        self.width * self.height
    }

    fn shared(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let width = (self.x + self.width).min(other.x + other.width) - x;
        let height = (self.y + self.height).min(other.y + other.height) - y;
        Self { x, y, width: width.max(0.), height: height.max(0.) }
    }
}

type Named = (String, Monitor);
type Shown = (Area, LoomScreen);

impl Connected for Named {
    fn name(&self) -> &str {
        &self.0
    }

    fn start(&self) -> [f64; 2] {
        [self.1.bounds.x, self.1.bounds.y]
    }

    fn is_primary(&self) -> bool {
        self.1.primary
    }

    fn has_origin(&self) -> bool {
        let Area { x, y, width, height } = self.1.bounds;
        (x..x + width).contains(&0.) && (y..y + height).contains(&0.)
    }
}

enum Session {
    Wayland(wayland::Outputs),
    X11(x11::Screen),
}

type Changes = mpsc::UnboundedSender<()>;

struct Watched {
    session: Session,
    changes: Option<mpsc::UnboundedReceiver<()>>,
}

pub static FRONT: Mutex<Area> = Mutex::new(Area { x: 0., y: 0., width: 0., height: 0. });
static SHOWN: Mutex<Vec<Shown>> = Mutex::new(Vec::new());
static WATCHED: LazyLock<Mutex<Option<Watched>>> = LazyLock::new(|| Mutex::new(connect()));

thread_local! {
    static CHANGED: Cell<Option<extern "C" fn()>> = const { Cell::new(None) };
}

fn connect() -> Option<Watched> {
    let (sender, changes) = mpsc::unbounded();
    let session = match wayland::connect(sender.clone()) {
        Some(outputs) => Session::Wayland(outputs),
        None => Session::X11(x11::connect(sender)?),
    };
    Some(Watched { session, changes: Some(changes) })
}

fn watched<T>(f: impl FnOnce(&mut Watched) -> T) -> Option<T> {
    WATCHED.lock().unwrap_or_else(PoisonError::into_inner).as_mut().map(f)
}

fn monitors() -> Vec<Named> {
    watched(|w| match &mut w.session {
        Session::Wayland(outputs) => outputs.monitors(),
        Session::X11(screen) => screen.monitors().unwrap_or_default(),
    })
    .unwrap_or_default()
}

fn shown(mut monitors: Vec<Named>) -> Vec<Shown> {
    monitors.retain(|(_, monitor)| monitor.bounds.size() > 0.);
    let monitors = ordered(monitors);
    let Some(main) = monitors.first().map(|(_, monitor)| monitor.bounds) else { return Vec::new() };
    let corner = |area: Area| [area.x - main.x, main.y + main.height - area.y - area.height];
    let screen = |((_, monitor), id): (&Named, u32)| {
        let Monitor { bounds, scale, .. } = *monitor;
        let work = Some(bounds.shared(monitor.work)).filter(|work| work.size() > 0.).unwrap_or(bounds);
        let ([x, y], [work_x, work_y]) = (corner(bounds), corner(work));
        let (width, height, work_width, work_height) = (bounds.width, bounds.height, work.width, work.height);
        let rate = rate(monitor.refresh);
        (bounds, LoomScreen { x, y, width, height, work_x, work_y, work_width, work_height, scale, id, rate, active: false })
    };
    monitors.iter().zip(numbers(&monitors)).map(screen).collect()
}

fn with_active(shown: &[Shown], front: Area) -> Vec<LoomScreen> {
    let active = largest(shown.iter().map(|(bounds, _)| *bounds), front).unwrap_or(0);
    shown.iter().enumerate().map(|(index, (_, screen))| LoomScreen { active: index == active, ..*screen }).collect()
}

fn largest(areas: impl Iterator<Item = Area>, target: Area) -> Option<usize> {
    areas
        .map(|area| area.shared(target).size())
        .enumerate()
        .filter(|(_, shared)| *shared > 0.)
        .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(index, _)| index)
}

fn refresh() {
    show(shown(monitors()));
}

fn show(next: Vec<Shown>) {
    let mut kept = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let is_changed = *kept != next;
    *kept = next;
    drop(kept);
    if is_changed && let Some(changed) = CHANGED.get() {
        changed();
    }
}

pub fn watch(cx: &mut App) {
    if CHANGED.get().is_none() {
        return;
    }
    let Some(mut changes) = watched(|w| w.changes.take()).flatten() else { return };
    cx.spawn(async move |cx| {
        while changes.next().await.is_some() {
            cx.background_executor().timer(SETTLE).await;
            while changes.try_recv().is_ok() {}
            refresh();
        }
    })
    .detach();
}

pub fn follow(pane: u32, window: &Window, cx: &App) {
    if panes::is_front(pane) {
        let changed = update_scale(window);
        name_front(window, cx, changed);
    }
}

pub fn bounds_changed(pane: u32, window: &Window, cx: &App) {
    if panes::is_front(pane) && update_scale(window) {
        name_front(window, cx, true);
    }
}

fn update_scale(window: &Window) -> bool {
    CHANGED.get().is_some() && watched(|w| match &mut w.session {
        Session::X11(screen) => screen.set_scale(window.scale_factor(), window.content_scale()),
        Session::Wayland(_) => false,
    }) == Some(true)
}

fn name_front(window: &Window, cx: &App, changed: bool) {
    if let Some(display) = window.display(cx) {
        *FRONT.lock().unwrap_or_else(PoisonError::into_inner) = display.bounds().into();
    }
    if changed {
        refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn monitor(name: &str, [x, y, width, height]: [f64; 4]) -> Named {
        let bounds = Area { x, y, width, height };
        (name.to_owned(), Monitor { bounds, work: bounds, scale: 1., refresh: 60., primary: false })
    }

    fn main((name, monitor): Named) -> Named {
        (name, Monitor { primary: true, ..monitor })
    }

    fn work((name, monitor): Named, [x, y, width, height]: [f64; 4]) -> Named {
        (name, Monitor { work: Area { x, y, width, height }, ..monitor })
    }

    fn screens(monitors: &[Named]) -> Vec<LoomScreen> {
        shown(monitors.to_vec()).into_iter().map(|(_, screen)| screen).collect()
    }

    fn frame(screen: &LoomScreen) -> [f64; 4] {
        [screen.x, screen.y, screen.width, screen.height]
    }

    fn work_area(screen: &LoomScreen) -> [f64; 4] {
        [screen.work_x, screen.work_y, screen.work_width, screen.work_height]
    }

    #[test]
    fn screens_are_measured_up_from_the_lower_corner_of_the_primary_one() {
        let (name, primary) = work(main(monitor("DP-1", [0., 0., 1920., 1080.])), [0., 32., 1920., 1048.]);
        let primary = (name, Monitor { scale: 1.5, refresh: 143.98, ..primary });
        let (name, left) = work(monitor("HDMI-1", [-1920., -120., 1920., 1200.]), [-2500., -500., 500., 500.]);
        let left = (name, Monitor { refresh: 0., ..left });
        let empty = monitor("VIRTUAL-1", [0., 0., 0., 1080.]);
        let found = screens(&[left.clone(), empty, primary.clone()]);
        assert_eq!(found.iter().map(frame).collect::<Vec<_>>(), [[0., 0., 1920., 1080.], [-1920., 0., 1920., 1200.]]);
        assert_eq!(found.iter().map(work_area).collect::<Vec<_>>(), [[0., 0., 1920., 1048.], [-1920., 0., 1920., 1200.]]);
        assert_eq!(found.iter().map(|screen| (screen.scale, screen.rate)).collect::<Vec<_>>(), [(1.5, 144), (1., 60)]);
        assert_eq!(screens(&[primary, left]), found);
        assert!(screens(&[]).is_empty());
    }

    #[test]
    fn a_primary_monitor_away_from_the_origin_keeps_its_logical_size() {
        let (name, primary) = work(main(monitor("DP-1", [1920., 200., 2560., 1440.])), [1920., 232., 2560., 1408.]);
        let found = screens(&[monitor("DP-2", [0., 0., 1920., 1080.]), (name, Monitor { scale: 1.5, ..primary })]);
        assert_eq!(found.iter().map(frame).collect::<Vec<_>>(), [[0., 0., 2560., 1440.], [-1920., 560., 1920., 1080.]]);
        assert_eq!(work_area(&found[0]), [0., 0., 2560., 1408.]);
    }

    #[test]
    fn without_a_primary_monitor_the_one_around_the_origin_comes_first() {
        let found = screens(&[monitor("DP-1", [-2020., -100., 1920., 1080.]), monitor("DP-2", [-100., -100., 2560., 1440.])]);
        assert_eq!(found.iter().map(frame).collect::<Vec<_>>(), [[0., 0., 2560., 1440.], [-1920., 360., 1920., 1080.]]);
    }

    #[test]
    fn a_monitor_keeps_its_number_when_it_moves_and_twins_get_two() {
        let first = main(monitor("eDP-1", [0., 0., 1920., 1080.]));
        let beside = |name, x| screens(&[first.clone(), monitor(name, [x, 0., 1920., 1080.])]).iter().map(|screen| screen.id).collect::<Vec<_>>();
        assert_eq!(beside("DP-2", 1920.), beside("dp-2", -1920.));
        let twins = beside("eDP-1", 1920.);
        assert_ne!(twins[0], twins[1]);
    }

    #[test]
    fn the_monitor_with_most_of_the_front_window_is_active_or_else_the_primary_one() {
        let monitors = [main(monitor("DP-1", [0., 0., 1920., 1080.])), monitor("HDMI-1", [1920., 0., 3840., 2160.])];
        let active = |monitors: &[Named], [x, y, width, height]: [f64; 4]| {
            let screens = with_active(&shown(monitors.to_vec()), Area { x, y, width, height });
            screens.iter().map(|screen| screen.active).collect::<Vec<_>>()
        };
        assert_eq!(active(&monitors, [1800., 0., 1000., 1000.]), [false, true]);
        for front in [[0., 0., 1920., 1080.], [0.; 4], [9000., 0., 100., 100.]] {
            assert_eq!(active(&monitors, front), [true, false]);
        }
        assert_eq!(active(&monitors[..1], [1800., 0., 1000., 1000.]), [true]);
    }

    #[test]
    fn the_app_hears_of_a_different_arrangement_after_it_can_be_read() {
        thread_local! { static SCALES: RefCell<Vec<Vec<f64>>> = const { RefCell::new(Vec::new()) }; }
        extern "C" fn changed() {
            thread_local! { static READ: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) }; }
            extern "C" fn screen(screen: LoomScreen) {
                READ.with_borrow_mut(|read| read.push(screen.scale));
            }
            loom_displays_screens(screen);
            SCALES.with_borrow_mut(|scales| scales.push(READ.take()));
        }
        let primary = main(monitor("eDP-1", [0., 0., 1920., 1080.]));
        let larger = (primary.0.clone(), Monitor { scale: 2., ..primary.1 });
        show(shown(vec![primary.clone()]));
        CHANGED.set(Some(changed));
        for monitors in [vec![primary], vec![larger.clone()], vec![larger], vec![]] {
            show(shown(monitors));
        }
        CHANGED.set(None);
        assert_eq!(SCALES.take(), [vec![2.], vec![]]);
    }
}

#[cfg(all(test, feature = "capture"))]
#[test]
#[ignore = "requires a private X11 server and GPUI_TEST_ISOLATED_DISPLAY=$DISPLAY"]
fn the_host_can_read_the_new_scale_during_notification() {
    use gpui::{AppContext, TestAppContext};
    assert_eq!(std::env::var("GPUI_TEST_ISOLATED_DISPLAY").unwrap(), std::env::var("DISPLAY").unwrap());
    thread_local! { static TOLD: Cell<Vec<f64>> = const { Cell::new(Vec::new()) }; }
    extern "C" fn changed() {
        let mut told = TOLD.take();
        if FRONT.lock().unwrap().width > 0. {
            told.extend(monitors().first().map(|(_, monitor)| monitor.scale));
        }
        TOLD.set(told);
    }
    use x11rb::{connection::Connection, protocol::xproto::{AtomEnum, ConnectionExt as _, PropMode}, wrapper::ConnectionExt as _};
    let (writer, index) = x11rb::rust_connection::RustConnection::connect(None).unwrap();
    let root = writer.setup().roots[index].root;
    let property = AtomEnum::RESOURCE_MANAGER;
    let saved = writer.get_property(false, root, property, AtomEnum::STRING, 0, u32::MAX).unwrap().reply().unwrap();
    let set = |data: &[u8]| writer.change_property8(PropMode::REPLACE, root, property, AtomEnum::STRING, data).unwrap().check().unwrap();
    let use_xft = std::env::var_os("GPUI_X11_SCALE_FACTOR").is_none();
    if use_xft {
        set(b"Xft.dpi: 172.8\n");
    }
    let mut cx = TestAppContext::single();
    let handle = cx.add_window(|_, _| gpui::Empty);
    assert!(loom_displays_observe(changed));
    let initial = monitors()[0].1.scale;
    cx.update_window(handle.into(), |_, window, cx| {
        let pane = panes::front_id();
        if use_xft {
            let start = monitors();
            assert_eq!(initial, 172.8 / 96.);
            let apply = |dpi: f32, zoom: f32, window: &mut Window, cx: &mut App| {
                window.set_content_scale(zoom, cx);
                window.set_scale_factor(dpi / 96. * zoom);
                bounds_changed(pane, window, cx);
            };
            window.set_content_scale(1.25, cx);
            window.set_scale_factor(172.8_f32 / 96. * 1.25);
            follow(pane, window, cx);
            apply(172.8, 1., window, cx);
            let startup = TOLD.take();
            let unzoomed = monitors();
            set(b"Xft.dpi: 96\n");
            apply(96., 1.2, window, cx);
            let physical = monitors();
            set(b"Xft.dpi: 168.5\n");
            assert_eq!(monitors(), physical);
            apply(168.5, 1.2, window, cx);
            let zoomed = monitors();
            apply(168.5, 1., window, cx);
            let transition = TOLD.take();
            if saved.type_ == x11rb::NONE {
                writer.delete_property(root, property.into()).unwrap().check().unwrap();
            } else {
                set(&saved.value);
            }
            assert_eq!((startup, transition), (vec![], vec![1., 168.5 / 96.]));
            assert_eq!(unzoomed, start);
            assert_eq!(monitors(), zoomed);
            for layout in [&start, &zoomed] {
                assert_eq!(layout.len(), physical.len());
                for ((_, before), (_, after)) in physical.iter().zip(layout) {
                    let logical = |rect: Area| Area {
                        x: rect.x / after.scale, y: rect.y / after.scale,
                        width: rect.width / after.scale, height: rect.height / after.scale,
                    };
                    assert_eq!(after.bounds, logical(before.bounds));
                    assert_eq!(after.work, logical(before.work));
                }
            }
        }
        window.set_content_scale(0.85, cx);
        window.set_scale_factor(1.5 * 0.85);
        follow(pane, window, cx);
        window.set_content_scale(0.9, cx);
        window.set_scale_factor(1.5 * 0.9);
        bounds_changed(pane, window, cx);
        window.set_scale_factor(3. * 0.9);
        bounds_changed(pane, window, cx);
        follow(pane, window, cx);
    }).unwrap();
    CHANGED.set(None);
    let expected: &[f64] = if initial == 1.5 { &[3.] } else { &[1.5, 3.] };
    assert_eq!(TOLD.take(), expected);
}

#[ffi_export]
pub fn loom_displays_observe(changed: extern "C" fn()) -> bool {
    refresh();
    CHANGED.set(Some(changed));
    watched(|_| ()).is_some()
}

#[ffi_export]
pub fn loom_displays_screens(screen: extern "C" fn(LoomScreen)) {
    let front = *FRONT.lock().unwrap_or_else(PoisonError::into_inner);
    let screens = with_active(&SHOWN.lock().unwrap_or_else(PoisonError::into_inner), front);
    for value in screens {
        screen(value);
    }
}
