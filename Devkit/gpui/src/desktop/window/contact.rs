use super::{MOMENTUM, SHOWN, STAGING, NEXT, Shown, frame_time, input, page_size, stage, step};
use gpui::{App, MouseMoveEvent, Pixels, Point, Window};
use loom_render::presentation::Motion;
use std::{cell::Cell, rc::Rc, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Source {
    Drag,
    Glide,
    Wheel,
}

#[derive(Clone, Copy)]
pub(super) struct Change {
    at: Point<Pixels>,
    dy: f32,
    source: Source,
    last: Instant,
    requested: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Route {
    at: Point<Pixels>,
    started: f64,
    initial: Option<f64>,
}

pub(super) fn begin(at: Point<Pixels>, vertical: bool) {
    ROUTE.set(vertical.then(|| Route {
        at, started: super::staged_at(),
        initial: SHOWN.with_borrow(|shown| shown.as_ref()?.scene.indicator_offset()),
    }));
}

fn follows(at: Point<Pixels>, band: &stage::ScrollBand) -> bool {
    ROUTE.get().is_some_and(|route| route.at == at && route.started != super::staged_at()
        && route.initial != Some(band.origin))
}

thread_local! {
    pub(super) static ACTING: Cell<Option<u64>> = const { Cell::new(None) };
    pub(super) static ROUTE: Cell<Option<Route>> = const { Cell::new(None) };
    pub(super) static HELD: Cell<Option<Change>> = const { Cell::new(None) };
}

pub(super) fn flush() {
    let Some(Change { at, dy, source, .. }) = HELD.take() else { return };
    if dy == 0. { return; }
    if source == Source::Glide {
        step(at.x.into(), at.y.into(), 0., dy);
    } else {
        input(|h| (h.scroll)(at.x.into(), at.y.into(), 0., dy, true));
    }
}

pub(in crate::desktop) fn stationary(event: &MouseMoveEvent, window: &Window) -> bool {
    event.pressed_button.is_none() && event.modifiers == Default::default()
        && HELD.get().is_some_and(|change| change.at == event.position)
        && SHOWN.with_borrow(|s| s.as_ref().is_some_and(|shown| eligible(shown, window)))
}

pub(super) fn travel(event: &MouseMoveEvent, window: &Window, cx: &mut App) -> bool {
    if event.pressed_button.is_some() || event.modifiers != Default::default()
        || STAGING.get() || crate::desktop::pointer_lock::is_held() { return false; }
    #[cfg(feature = "desktop")]
    if let Some((handle, kind, changed)) = SHOWN.with_borrow(|s| {
        s.as_ref().filter(|s| eligible(s, window))?.scene.travel(event.position)
    }) {
        let leaving = ACTING.get().is_some_and(|previous| previous != handle);
        if changed || leaving {
            ACTING.set(changed.then_some(handle));
            return false;
        }
        NEXT.with_borrow_mut(|next| {
            if let Some(shown) = next {
                shown.scene.move_cursor(kind);
            } else if let Some(mut shown) = SHOWN.with_borrow(Option::clone) && shown.scene.move_cursor(kind) {
                cx.notify(shown.view);
                *next = Some(shown);
            }
        });
        return true;
    }
    false
}

fn eligible(shown: &Shown, window: &Window) -> bool {
    !shown.waits && !shown.private_scene && shown.private_page.is_none() && shown.window == window.window_handle()
        && shown.viewport == page_size(window) && shown.scale == window.scale_factor()
}

const REST: Duration = Duration::from_millis(120);

fn send_at_rest(window: &mut Window, cx: &mut App) {
    window.spawn(cx, async move |cx| {
        let mut wait = REST;
        loop {
            cx.background_executor().timer(wait).await;
            let Ok(Some(delay)) = cx.update(|window, cx| {
                super::panes::enter(window);
                let change = HELD.get().filter(|change| change.source == Source::Wheel)?;
                let rest = (change.last + REST).saturating_duration_since(cx.background_executor().now());
                if !rest.is_zero() { return Some(rest); }
                flush();
                super::settle(window, cx);
                None
            }) else { break };
            wait = delay;
        }
    }).detach();
}

fn request_rows(window: &mut Window, cx: &mut App) {
    window.spawn(cx, async move |cx| {
        let _ = cx.update(|window, cx| {
            super::panes::enter(window);
            let Some(change) = HELD.get().filter(|h| h.requested) else { return };
            if !SHOWN.with_borrow(|s| s.as_ref().is_some_and(|s| eligible(s, window))) {
                return finish();
            }
            flush();
            super::loom_host_drawing();
            super::restage(window, cx);
            if NEXT.with_borrow(|s| s.as_ref().is_some_and(|s| eligible(s, window) && s.scene.indicator_offset().is_some())) {
                HELD.set(Some(Change { dy: 0., requested: false, ..change }));
            }
        });
    }).detach();
}

pub(super) fn shift(at: Point<Pixels>, dx: f32, dy: f32, source: Source, window: &mut Window, cx: &mut App) -> bool {
    let previous = HELD.get();
    if dx != 0. || dy == 0. || STAGING.get() || previous.is_some_and(|h| h.at != at || h.source != source)
        || previous.is_none() && NEXT.with_borrow(Option::is_some)
    {
        return false;
    }
    let Some(mut shown) = NEXT.with_borrow(Option::clone).or_else(|| SHOWN.with_borrow(Option::clone)).filter(|s| eligible(s, window)) else { return false };
    let time = frame_time(cx);
    if previous.is_some() && shown.scene.scroll_sample(0).is_some() {
        if shown.scene.shift_by(at, time, f64::from(dy)).is_none() {
            if let Some(held) = previous.filter(|h| h.requested) {
                HELD.set(Some(Change { dy: held.dy + dy, last: cx.background_executor().now(), ..held }));
                return true;
            }
            return false;
        }
    } else {
        let band = shown.scene.strip(at, 0, |position| Motion::hold(time, position - f64::from(dy)));
        #[cfg(feature = "desktop")]
        let band = band.or_else(|| (source == Source::Wheel).then(|| shown.scene.start_wheel(at, time, f64::from(dy))).flatten());
        let Some(band) = band else { return false };
        if source != Source::Wheel && !follows(at, &band) || shown.scene.hold(band, time).is_none() { return false; }
        shown.steps = Some(Rc::new(stage::Steps::new(&shown.scene, shown.scale, cx)));
    }
    if source == Source::Wheel && previous.is_none() {
        send_at_rest(window, cx);
    }
    let requested = previous.is_some_and(|p| p.requested);
    #[cfg(feature = "desktop")]
    let requested = requested || source == Source::Wheel && shown.scene.needs_rows(dy) && {
        request_rows(window, cx);
        true
    };
    cx.notify(shown.view);
    HELD.set(Some(Change { at, dy: previous.map_or(dy, |p| p.dy + dy), source, last: cx.background_executor().now(), requested }));
    NEXT.set(Some(shown));
    true
}

pub(in crate::desktop) fn finish() {
    if let Some(held) = HELD.get() {
        NEXT.with_borrow_mut(|next| { next.take_if(|s| s.scene.scroll_sample(0).is_some()); });
        flush();
        if held.source == Source::Glide {
            MOMENTUM.take();
            step(held.at.x.into(), held.at.y.into(), 0., 0.);
        }
    }
}

#[cfg(all(test, feature = "capture"))]
pub(in crate::desktop) fn move_scene(scene: stage::Scene, at: Point<Pixels>) -> (gpui::TestAppContext, stage::Scene, stage::Scene) {
    use super::{TEST_TIME, capture_context, forget, install_hooks, screen};
    use gpui::{AnyWindowHandle, AppContext, PlatformInput, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point, px, size};
    extern "C" fn glided(_: f32, _: f32, _: f32, dy: f32) -> bool {
        scroll(0., 0., 0., dy, true);
        dy != 0.
    }
    thread_local! { static MOVES: Cell<(usize, f32)> = const { Cell::new((0, 0.)) }; }
    thread_local! { static CALLS: Cell<usize> = const { Cell::new(0) }; }
    extern "C" fn called() { CALLS.set(CALLS.get() + 1); }
    extern "C" fn ignored() {}
    extern "C" fn frame(_: f32, _: f32, _: f32, _: f64) { called(); }
    extern "C" fn mouse(_: u32, _: f32, _: f32, _: u32, _: u32, _: u32) { called(); }
    extern "C" fn scroll(_: f32, _: f32, _: f32, dy: f32, _: bool) {
        called();
        let (count, delta) = MOVES.get();
        MOVES.set((count + 1, delta + dy));
    }
    extern "C" fn key(_: u32, _: u32, _: u32) { called(); }
    forget();
    TEST_TIME.set(Some(0.));
    install_hooks(frame, mouse, scroll, key);
    crate::desktop::idle::loom_input_observe(called);
    let mut cx = capture_context();
    let handle: AnyWindowHandle = cx.open_headless_window(size(px(360.), px(800.)), screen).unwrap().into();
    cx.platform().window(handle).unwrap().simulate_scale_factor_change(2.);
    let shifted = cx.update_window(handle, |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        SHOWN.with_borrow_mut(|s| s.as_mut().unwrap().scene = scene);
        MOVES.set((0, 0.));
        let original = SHOWN.with_borrow(Option::clone);
        CALLS.set(0);
        for delta in [ScrollDelta::Pixels(point(px(0.), px(-5.))), ScrollDelta::Lines(point(0., -0.25))] {
            window.dispatch_event(PlatformInput::Scroll(ScrollEvent { position: at, delta, ..Default::default() }), cx);
            window.draw(cx).clear(cx);
            assert_eq!(CALLS.get(), 0, "covered wheel");
        }
        assert_eq!(SHOWN.with_borrow(|s| s.as_ref()?.scene.indicator_offset()), Some(899.));
        flush();
        flush();
        assert_eq!(MOVES.get(), (1, -15.));
        SHOWN.set(original);
        MOVES.set((0, 0.));
        begin(at, true);
        assert!(!shift(at, 0., -5., Source::Drag, window, cx));
        ROUTE.set(Some(Route { at, started: -1., initial: Some(876.) }));
        CALLS.set(0);
        for dy in [-5., -2.5] {
            let event = ScrollEvent {
                position: at, source: ScrollSource::Touch, touch_phase: TouchPhase::Moved,
                delta: ScrollDelta::Pixels(point(px(0.), px(dy))), ..Default::default()
            };
            window.dispatch_event(PlatformInput::Scroll(event), cx);
            let hover = MouseMoveEvent { position: at, pressed_button: None, modifiers: Default::default() };
            window.dispatch_event(PlatformInput::MouseMove(hover), cx);
            window.draw(cx).clear(cx);
            assert_eq!(CALLS.get(), 0, "covered drag and stationary hover");
        }
        assert_eq!(MOVES.get(), (0, 0.));
        assert!(!shift(at, 0., -70., Source::Drag, window, cx));
        flush();
        flush();
        assert_eq!(MOVES.get(), (1, -7.5));
        SHOWN.with_borrow(|s| s.as_ref().unwrap().scene.clone())
    }).unwrap();
    super::STEP.set(Some(glided));
    MOMENTUM.set(super::Momentum::lifted(false, 0.));
    MOVES.set((0, 0.));
    CALLS.set(0);
    let mut advance = |time: f64, dy: f32, touch_phase| {
        TEST_TIME.set(Some(time));
        cx.update_window(handle, |_, window, cx| {
            let event = ScrollEvent {
                position: at, source: ScrollSource::Touch, touch_phase,
                delta: ScrollDelta::Pixels(point(px(0.), px(dy))), ..Default::default()
            };
            window.dispatch_event(PlatformInput::Scroll(event), cx);
            window.draw(cx).clear(cx);
            SHOWN.with_borrow(|s| s.as_ref().unwrap().clone())
        }).unwrap()
    };
    let first = advance(0.01, -4., TouchPhase::Moved);
    assert_eq!(CALLS.get(), 0, "first momentum frame");
    let last = advance(0.02, -3.5, TouchPhase::Moved);
    assert_eq!(MOVES.get(), (0, 0.));
    assert_eq!(CALLS.get(), 0, "continuing momentum frame");
    assert!(Rc::ptr_eq(first.steps.as_ref().unwrap(), last.steps.as_ref().unwrap()));
    assert!(first.scene.shares_strip(&last.scene));
    advance(0.03, 0., TouchPhase::Ended);
    assert_eq!(MOVES.get(), (2, -7.5));
    crate::desktop::idle::loom_input_observe(ignored);
    super::STEP.set(None);
    TEST_TIME.set(None);
    forget();
    (cx, shifted, last.scene)
}

#[cfg(all(test, feature = "capture", feature = "desktop"))]
#[test]
fn pointer_travel_across_a_hosted_page_only_reports_an_action() {
    use super::{capture_context, forget, install_hooks, screen, tests::page_config, TEST_TIME, loom_host_page_begin, loom_host_page_child, loom_host_page_place};
    use gpui::{AnyWindowHandle, AppContext, PlatformInput, point, px, size};
    thread_local! {
        static PAGES: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
        static CALLS: Cell<usize> = const { Cell::new(0) };
    }
    extern "C" fn called() { CALLS.set(CALLS.get() + 1); }
    extern "C" fn ignored() {}
    extern "C" fn mouse(_: u32, _: f32, _: f32, _: u32, _: u32, _: u32) { called(); }
    extern "C" fn scroll(_: f32, _: f32, _: f32, _: f32, _: bool) { called(); }
    extern "C" fn key(_: u32, _: u32, _: u32) { called(); }
    extern "C" fn draw(_: f32, _: f32, scale: f32, _: f64) {
        called();
        let (root, child) = PAGES.get();
        loom_host_page_begin();
        loom_host_page_child(c"body".into(), child, 0, false);
        loom_host_page_child(c"empty".into(), 0, 0, false);
        loom_host_page_place(root, 200., 100., scale, 20., 10., 1., 1., false, 0);
    }
    let _guard = crate::desktop::media::tests::exclusive();
    forget();
    crate::desktop::surface::recycle();
    TEST_TIME.set(Some(10.));
    let open = |source| {
        let options = loom_compiler::Options {
            trust: loom_compiler::Trust::App, prelude: None, libraries: &loom_compiler::libraries::Libraries::standard(),
            resolver: None, source_id: None, lints: false, pixels: false,
        };
        let doc = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
        let config = page_config(1., 0, &[]);
        let page = loom_bridge::loom_page_open(doc.as_ptr(), doc.len(), 2, config.as_ptr(), config.len());
        assert_eq!(page.state, 0);
        let tick = [b"LPI0".as_slice(), &10_f64.to_le_bytes()].concat();
        assert_eq!(loom_bridge::loom_page_advance(page.id, tick.as_ptr(), tick.len()).state, 0);
        page.id
    };
    let root = open(r#"ZStack {
        Media("body").frame(width: 200, height: 100)
        Media("empty").frame(width: 200, height: 100)
    }"#);
    let child = open(r##"HStack(spacing: 0) {
        Rect().fill("#ffffff").frame(width: 80, height: 100).cursor("pointer")
        Rect().fill("#eeeeee").frame(width: 80, height: 100)
        Rect().fill("#eeeeee").frame(width: 40, height: 100).hoverColor(.red)
    }"##);
    PAGES.set((root, child));
    install_hooks(draw, mouse, scroll, key);
    crate::desktop::idle::loom_input_observe(called);
    let mut cx = capture_context();
    let window: AnyWindowHandle = cx.open_headless_window(size(px(240.), px(120.)), screen).unwrap().into();
    cx.update_window(window, |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        CALLS.set(0);
        for (x, cursor) in [(40., 1), (80., 1), (110., 0), (150., 0), (200., 0)] {
            let position = point(px(x), px(50.));
            let event = MouseMoveEvent { position, pressed_button: None, modifiers: Default::default() };
            window.dispatch_event(PlatformInput::MouseMove(event), cx);
            if x == 200. {
                assert_eq!(CALLS.get(), 2);
                break;
            }
            if NEXT.with_borrow(Option::is_some) { window.draw(cx).clear(cx); }
            assert_eq!(CALLS.get(), 0, "travel to {x}");
            assert_eq!(SHOWN.with_borrow(|s| s.as_ref()?.scene.travel(position)), Some((child, cursor, false)));
        }
    }).unwrap();
    crate::desktop::idle::loom_input_observe(ignored);
    assert!(loom_bridge::loom_bridge_free(root) && loom_bridge::loom_bridge_free(child));
    TEST_TIME.set(None);
    forget();
}

#[cfg(all(test, feature = "capture", feature = "desktop"))]
#[test]
fn a_long_wheel_scroll_requests_each_new_strip_outside_dispatch_and_draw() {
    use super::{TEST_TIME, capture_context, forget, install_hooks, screen, loom_host_page_begin, loom_host_page_place};
    use gpui::{AnyWindowHandle, AppContext, PlatformInput, ScrollDelta, ScrollEvent, point, px, size};
    thread_local! {
        static ROOT: Cell<u64> = const { Cell::new(0) };
        static PAGE: Cell<u64> = const { Cell::new(0) };
        static CALLS: Cell<usize> = const { Cell::new(0) };
        static SUM: Cell<f32> = const { Cell::new(0.) };
        static WHEELS: Cell<usize> = const { Cell::new(0) };
    }
    extern "C" fn called() { CALLS.set(CALLS.get() + 1); }
    extern "C" fn ignored() {}
    extern "C" fn mouse(_: u32, _: f32, _: f32, _: u32, _: u32, _: u32) { called(); }
    extern "C" fn key(_: u32, _: u32, _: u32) { called(); }
    fn packet(dy: f32) -> Vec<u8> {
        let list = |items: Vec<Vec<u8>>| [vec![6], (items.len() as u32).to_le_bytes().to_vec(), items.concat()].concat();
        let number = |value: f64| [vec![4], value.to_le_bytes().to_vec()].concat();
        let int = |value: i64| [vec![3], value.to_le_bytes().to_vec()].concat();
        let settings = list(vec![number(360.), number(800.), number(TEST_TIME.get().unwrap()), number(1.), number(1.), int(16 | 4096), vec![0], int(0)]);
        let moves = if dy == 0. { Vec::new() } else {
            let scroll = loom_bridge::with_page_snapshot(PAGE.get(), |s| {
                (0..s.session.instances().len()).find(|&i| s.layout.element(i).is_some_and(|e| s.layout.layout.tree.n(e).kind == loom_render::Kind::Scroll))
            }).flatten().unwrap();
            vec![list(vec![int(scroll as i64), number(-f64::from(dy))])]
        };
        [b"LPI1".to_vec(), list(vec![settings, list(vec![]), list(vec![]), list(moves)])].concat()
    }
    extern "C" fn wheel(_: f32, _: f32, _: f32, dy: f32, _: bool) {
        called();
        let change = packet(dy);
        let answer = loom_bridge::loom_page_advance(PAGE.get(), change.as_ptr(), change.len());
        if answer.state == 0 {
            WHEELS.set(WHEELS.get() + 1);
            SUM.set(SUM.get() - dy);
        }
    }
    extern "C" fn draw(w: f32, h: f32, scale: f32, _: f64) {
        called();
        loom_host_page_begin();
        super::loom_host_page_child(c"body".into(), PAGE.get(), 0, false);
        loom_host_page_place(ROOT.get(), w, h, scale, 0., 0., 1., 1., false, 0);
    }
    let _guard = crate::desktop::media::tests::exclusive();
    forget();
    crate::desktop::surface::recycle();
    let options = loom_compiler::Options {
        trust: loom_compiler::Trust::App, prelude: None, libraries: &loom_compiler::libraries::Libraries::standard(),
        resolver: None, source_id: None, lints: false, pixels: false,
    };
    let doc = loom_compiler::compile(r##"ScrollView { List {
        for i in range(200) key i {
            HStack(spacing: 0) {
                Rect().fill("#00ff00").frame(width: 40, height: 24)
                Rect().fill("#0000ff").frame(width: 40, height: 24)
                Rect().fill("#ff0000").frame(width: 40, height: 24)
            }.frame(width: 360, height: 72).background(i % 2 == 0 ? "#ffffff" : "#eeeeee")
        }
    } }.frame(width: 360, height: 800)"##, &options).unwrap().document.encoded().unwrap();
    TEST_TIME.set(Some(1.));
    let config = packet(0.);
    let page = loom_bridge::loom_page_open(doc.as_ptr(), doc.len(), 2, config.as_ptr(), config.len());
    assert_eq!(page.state, 0);
    assert_eq!(loom_bridge::loom_page_advance(page.id, config.as_ptr(), config.len()).state, 0);
    let body = loom_compiler::compile(r#"Media("body").frame(width: 360, height: 800)"#, &options).unwrap().document.encoded().unwrap();
    let root = loom_bridge::loom_page_open(body.as_ptr(), body.len(), 2, config.as_ptr(), config.len());
    assert_eq!(root.state, 0);
    assert_eq!(loom_bridge::loom_page_advance(root.id, config.as_ptr(), config.len()).state, 0);
    ROOT.set(root.id);
    PAGE.set(page.id);
    install_hooks(draw, mouse, wheel, key);
    crate::desktop::idle::loom_input_observe(called);
    let mut cx = capture_context();
    let handle: AnyWindowHandle = cx.open_headless_window(size(px(360.), px(800.)), screen).unwrap().into();
    cx.update_window(handle, |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    }).unwrap();
    for n in 1..=1700 {
        TEST_TIME.set(Some(1. + f64::from(n) / 120.));
        CALLS.set(0);
        cx.update_window(handle, |_, window, cx| {
            let event = ScrollEvent {
                position: point(px(160.), px(400.)), delta: ScrollDelta::Pixels(point(px(0.), px(-8.))),
                ..Default::default()
            };
            window.dispatch_event(PlatformInput::Scroll(event), cx);
            window.refresh();
            window.draw(cx).clear(cx);
            let offset = SHOWN.with_borrow(|s| s.as_ref()?.scene.indicator_offset());
            assert_eq!(offset, Some(f64::from(n) * 8.), "wheel event {n}, {} moves, sum {}, calls {}", WHEELS.get(), SUM.get(), CALLS.get());
            assert_eq!(CALLS.get(), 0, "synchronous calls on frame {n}");
        }).unwrap();
        cx.run_until_parked();
    }
    cx.advance_clock(Duration::from_millis(125));
    cx.run_until_parked();
    assert_eq!(SUM.get(), 13600.);
    assert!((2..120).contains(&WHEELS.get()), "row requests {}", WHEELS.get());
    crate::desktop::idle::loom_input_observe(ignored);
    assert!(loom_bridge::loom_bridge_free(page.id) && loom_bridge::loom_bridge_free(root.id));
    TEST_TIME.set(None);
    forget();
}
