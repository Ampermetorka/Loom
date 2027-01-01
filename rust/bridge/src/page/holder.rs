mod wheel;

pub use wheel::{Offer, Roll, scroll_places};

use super::{PageHandle, pointer};
use loom_runtime::{controls::Point, identity::InstanceId, page::Page};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pointer {
    Move { held: bool },
    Press,
    Release,
    Leave,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub page: u64,
    pub pointer: Pointer,
    pub at: Option<Point>,
}

pub struct Slot {
    media: InstanceId,
    pub name: String,
    pub size: [f64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub page: u64,
    pub passes_through: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Inner {
    page: u64,
    media: InstanceId,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    Outer,
    Inner(Inner),
    Gone,
}

pub struct Holder {
    page: u64,
    at: Point,
    under: Option<Inner>,
    press: Option<Press>,
    keys_away: bool,
    gesture: wheel::Gesture,
}

fn with<T>(page: u64, work: impl FnOnce(&mut Page<'static>) -> Option<T>) -> Option<T> {
    let handle = crate::find::<PageHandle>(page)?;
    let mut guard = handle.try_lock().ok()?;
    work(&mut guard.as_mut()?.page)
}

pub fn inner_slots(page: u64) -> Vec<Slot> {
    with(page, |page| {
        let view = page.snapshot().ok()?;
        let paint = loom_render::page_paint::PagePaint::new(view.session);
        Some(paint.presented_media(view.layout, view.display).filter_map(Result::ok).filter_map(|(layer, media)| {
            let (frame, _) = loom_render::page_paint::PagePaint::media_geometry(view.layout, &layer).ok()?;
            let media_id = view.layout.identity(layer.element);
            Some(Slot { media: media_id, name: media.source.into_owned(), size: [frame.width, frame.height] })
        }).collect())
    }).unwrap_or_default()
}

impl Holder {
    pub fn new(page: u64) -> Self {
        Self { page, at: Point::default(), under: None, press: None, keys_away: false, gesture: Default::default() }
    }

    pub fn under(&self) -> Option<u64> {
        self.under.map(|inner| inner.page)
    }

    pub fn keys(&self) -> Option<u64> {
        (!self.keys_away).then_some(self.page)
    }

    pub fn take_keys(&mut self) {
        self.keys_away = false;
    }

    pub fn holds(&self) -> bool {
        self.under.is_some() || matches!(self.press, Some(Press::Inner(_)))
    }

    pub fn pointer(&mut self, pointer: Pointer, at: Point, inner: impl Fn(&str) -> Option<Held>) -> Vec<Step> {
        self.at = at;
        let mut steps = Vec::new();
        match pointer {
            Pointer::Move { held: false } => {
                self.press = None;
                self.enter(self.choose(at, &inner), at, &mut steps);
                steps.push(self.step(self.under, pointer, at));
            }
            Pointer::Move { held: true } => self.to_press(pointer, at, &inner, &mut steps),
            Pointer::Press => {
                self.enter(self.choose(at, &inner), at, &mut steps);
                self.press = Some(self.under.map_or(Press::Outer, Press::Inner));
                self.keys_away = self.under.is_some();
                steps.push(self.step(self.under, pointer, at));
            }
            Pointer::Release => {
                self.to_press(pointer, at, &inner, &mut steps);
                self.press = None;
                let target = self.choose(at, &inner);
                if target != self.under {
                    self.enter(target, at, &mut steps);
                    steps.push(self.step(target, Pointer::Move { held: false }, at));
                }
            }
            Pointer::Leave => {
                if let Some(old) = self.under.take() {
                    steps.push(Step { page: old.page, pointer, at: None });
                }
                steps.push(Step { page: self.page, pointer, at: None });
            }
            Pointer::Cancel => {
                self.to_press(pointer, at, &inner, &mut steps);
                self.press = None;
            }
        }
        steps
    }

    pub fn settle(&mut self, inner: impl Fn(&str) -> Option<Held>) -> Vec<Step> {
        let mut steps = Vec::new();
        if !self.holds() {
            return steps;
        }
        if let Some(Press::Inner(held)) = self.press && !self.is_shown(held, &inner) {
            self.press = Some(Press::Gone);
            steps.push(Step { page: held.page, pointer: Pointer::Cancel, at: Some(Point::default()) });
        }
        if self.under.is_some_and(|held| !self.is_shown(held, &inner)) {
            let at = self.at;
            self.enter(self.choose(at, &inner), at, &mut steps);
            steps.push(self.step(self.under, Pointer::Move { held: false }, at));
        }
        steps
    }

    fn choose(&self, at: Point, inner: &impl Fn(&str) -> Option<Held>) -> Option<Inner> {
        with(self.page, |page| {
            let targets = pointer::targets(page, at, None, &[])?;
            if targets.bar.is_some() { return None; }
            let (next, slot, _) = pointer::inner_at(page, targets.children, |name, slot, local| {
                let refused = Some((!slot.blocks).then_some(None));
                let Some(held) = inner(name) else { return refused? };
                if held.passes_through && !pointer::takes_pointer(held.page, local.x, local.y, 0)? { return refused? }
                Some(Some(held.page))
            })??;
            Some(Inner { page: next, media: slot.id })
        })
    }

    fn enter(&mut self, target: Option<Inner>, at: Point, steps: &mut Vec<Step>) {
        if self.under == target {
            return;
        }
        if let Some(old) = self.under {
            steps.push(Step { page: old.page, pointer: Pointer::Leave, at: self.local(old, at) });
        }
        if target.is_some() {
            steps.push(Step { page: self.page, pointer: Pointer::Leave, at: Some(at) });
        }
        self.under = target;
    }

    fn step(&self, target: Option<Inner>, pointer: Pointer, at: Point) -> Step {
        match target.and_then(|held| Some((held, self.local(held, at)?))) {
            Some((held, at)) => Step { page: held.page, pointer, at: Some(at) },
            None => Step { page: self.page, pointer, at: Some(at) },
        }
    }

    fn to_press(&mut self, pointer: Pointer, at: Point, inner: &impl Fn(&str) -> Option<Held>, steps: &mut Vec<Step>) {
        match self.press {
            Some(Press::Gone) => (),
            Some(Press::Inner(held)) => {
                match self.local(held, at).filter(|_| self.is_shown(held, inner)) {
                    Some(local) => steps.push(Step { page: held.page, pointer, at: Some(local) }),
                    None => {
                        self.press = Some(Press::Gone);
                        steps.push(Step { page: held.page, pointer: Pointer::Cancel, at: Some(Point::default()) });
                    }
                }
            }
            Some(Press::Outer) | None => steps.push(Step { page: self.page, pointer, at: Some(at) }),
        }
    }

    fn is_shown(&self, held: Inner, inner: &impl Fn(&str) -> Option<Held>) -> bool {
        inner_slots(self.page).iter().any(|slot| slot.media == held.media && inner(&slot.name).is_some_and(|inner| inner.page == held.page))
    }

    fn local(&self, held: Inner, at: Point) -> Option<Point> {
        with(self.page, |page| {
            let inside = page.element_point(held.media, at).ok()??;
            let view = page.snapshot().ok()?;
            let element = view.layout.element(view.layout.mounted_instance(held.media)? as usize)?;
            let inset = view.layout.insets(element);
            Some(Point { x: inside.x - inset.leading, y: inside.y - inset.top })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{super::state_tests::PointerPage, *};

    struct Window {
        page: PointerPage,
        holder: Holder,
        inner: Vec<(&'static str, bool, PointerPage)>,
    }

    type Told = (&'static str, Pointer, Option<[f64; 2]>);

    const HOVER: Pointer = Pointer::Move { held: false };
    const DRAG: Pointer = Pointer::Move { held: true };
    const EMBEDDED: &str = r#"VStack(spacing: 0) {
        Rect().frame(width: 200, height: 40)
        Media("child").padding(10).frame(width: 200, height: 160)
    }.fillWidth().fillHeight()"#;

    fn page(source: &str) -> PointerPage {
        PointerPage::at_size(source, 0, [200, 200], 1., 0)
    }

    fn held(inner: &[(&str, bool, PointerPage)], name: &str) -> Option<Held> {
        inner.iter().find(|held| held.0 == name).map(|held| Held { page: held.2.0, passes_through: held.1 })
    }

    fn told(page: &'static str, pointer: Pointer, x: f64, y: f64) -> Told {
        (page, pointer, Some([x, y]))
    }

    impl Window {
        fn with(source: &str, inner: Vec<(&'static str, bool, PointerPage)>) -> Self {
            let page = page(source);
            Self { holder: Holder::new(page.0), page, inner }
        }

        fn open(source: &str) -> Self {
            Self::with(source, vec![("child", false, page("Rect()"))])
        }

        fn send(&mut self, pointer: Pointer, x: f64, y: f64) -> Vec<Told> {
            let inner = &self.inner;
            let steps = self.holder.pointer(pointer, Point { x, y }, |name| held(inner, name));
            self.named(steps)
        }

        fn named(&self, steps: Vec<Step>) -> Vec<Told> {
            let name = |page| if page == self.page.0 { "outer" } else { self.inner.iter().find(|held| held.2.0 == page).unwrap().0 };
            steps.into_iter().map(|step| (name(step.page), step.pointer, step.at.map(|at| [at.x, at.y]))).collect()
        }

        fn lands(&mut self, x: f64, y: f64) -> (&'static str, [f64; 2]) {
            let (page, _, at) = *self.send(Pointer::Press, x, y).last().unwrap();
            self.send(Pointer::Cancel, x, y);
            (page, at.unwrap())
        }
    }

    fn lands(source: &str, x: f64, y: f64) -> Option<[f64; 2]> {
        let (page, at) = Window::open(source).lands(x, y);
        (page == "child").then_some(at)
    }

    #[test]
    fn a_pointer_crosses_an_inner_page_in_the_order_of_swift() {
        let mut window = Window::open(EMBEDDED);
        assert_eq!(window.send(HOVER, 10., 20.), [told("outer", HOVER, 10., 20.)]);
        assert_eq!(window.send(HOVER, 20., 60.), [told("outer", Pointer::Leave, 20., 60.), told("child", HOVER, 10., 10.)]);
        assert_eq!(window.send(HOVER, 30., 25.), [told("child", Pointer::Leave, 20., -25.), told("outer", HOVER, 30., 25.)]);
        assert_eq!(window.send(HOVER, 40., 70.), [told("outer", Pointer::Leave, 40., 70.), told("child", HOVER, 30., 20.)]);
        assert_eq!(window.send(Pointer::Leave, 40., 70.), [("child", Pointer::Leave, None), ("outer", Pointer::Leave, None)]);
    }

    #[test]
    fn an_inner_page_takes_what_falls_on_it_and_not_on_something_above_it() {
        assert_eq!(lands(EMBEDDED, 30., 60.), Some([20., 10.]));
        assert_eq!(lands(EMBEDDED, 30., 20.), None);
        let handle = r#"ZStack(alignment: .topLeading) {
            Media("child").frame(width: 200, height: 200)
            Rect().frame(width: 8, height: 200).onDrag { emit("resize") }
            Rect().frame(width: 8, height: 200).margin(leading: 100).onDrag { emit("off") }.disabled()
        }"#;
        assert_eq!(lands(handle, 4., 100.), None);
        assert_eq!(lands(handle, 104., 100.), Some([104., 100.]));
        assert_eq!(lands(r#"Media("other").frame(width: 200, height: 200)"#, 10., 10.), None);
    }

    #[test]
    fn an_inner_page_is_hit_where_it_is_drawn() {
        let moved = r#"Media("child").frame(width: 100, height: 100).offset(x: 20, y: 30).frame(width: 200, height: 200, alignment: .topLeading)"#;
        assert_eq!(lands(moved, 25., 35.), Some([5., 5.]));
        assert_eq!(lands(moved, 10., 10.), None);
        let scaled = r#"ZStack { Media("child").frame(width: 100, height: 100).scale(2) }.frame(width: 200, height: 200)"#;
        assert_eq!(lands(scaled, 20., 40.), Some([10., 20.]));
        let clipped = r#"VStack(spacing: 0) {
            VStack(spacing: 0) { Media("child").frame(width: 200, height: 200) }.frame(width: 200, height: 50, alignment: .top).clip()
            Spacer()
        }.frame(width: 200, height: 200)"#;
        assert_eq!(lands(clipped, 10., 40.), Some([10., 40.]));
        assert_eq!(lands(clipped, 10., 60.), None);
    }

    const STACKED: &str = r#"
        state order = ["back", "front"]
        ZStack {
            Rect().onTap { emit("outer") }.frame(width: 200, height: 200)
            for name in order key name { Media(name).frame(width: 200, height: 200) }
        }.frame(width: 200, height: 200)
    "#;

    fn stacked() -> Window {
        let front = r#"ZStack { Rect().frame(width: 100, height: 200).onTap { emit("front") } }.frame(width: 200, height: 200, alignment: .leading)"#;
        let back = r#"ZStack { Rect().frame(width: 200, height: 100).onTap { emit("back") } }.frame(width: 200, height: 200, alignment: .top)"#;
        Window::with(STACKED, vec![("front", true, page(front)), ("back", true, page(back))])
    }

    #[test]
    fn the_inner_page_drawn_on_top_is_asked_first_and_what_it_refuses_goes_below() {
        let mut window = stacked();
        assert_eq!(window.lands(50., 50.), ("front", [50., 50.]));
        assert_eq!(window.lands(150., 50.), ("back", [150., 50.]));
        assert_eq!(window.lands(150., 150.), ("outer", [150., 150.]));
        let mut window = stacked();
        assert_eq!(window.send(HOVER, 150., 50.), [told("outer", Pointer::Leave, 150., 50.), told("back", HOVER, 150., 50.)]);
        window.inner[0].1 = false;
        assert_eq!(window.lands(150., 150.), ("front", [150., 150.]));
    }

    fn put_front_below(page: u64) {
        use super::super::{commands, program::command_page};
        use loom_runtime::session::Input::{Bool, Double, Int, List, Text};
        let order = [Text("front"), Text("back")];
        let set = [Int(commands::SET), Int(0), List(&order)];
        command_page(page, &[Text("send"), Double(0.), List(&set), Bool(false)]).unwrap();
        let surface = [Int(200), Int(200), Double(0.), Int(1), Int(1), Int(0), Int(0), Int(0)];
        command_page(page, &[Text("render"), List(&surface), List(&[])]).unwrap();
    }

    #[test]
    fn a_new_drawn_order_counts_at_the_next_event() {
        let mut window = stacked();
        assert_eq!(window.lands(50., 50.).0, "front");
        put_front_below(window.page.0);
        assert_eq!(window.lands(50., 50.).0, "back");
    }

    #[test]
    fn a_press_taken_by_the_page_below_stays_with_it() {
        let mut window = stacked();
        assert_eq!(window.send(Pointer::Press, 150., 50.), [told("outer", Pointer::Leave, 150., 50.), told("back", Pointer::Press, 150., 50.)]);
        assert_eq!(window.send(DRAG, 50., 150.), [told("back", DRAG, 50., 150.)]);
        assert_eq!(window.send(Pointer::Release, 50., 150.), [
            told("back", Pointer::Release, 50., 150.), told("back", Pointer::Leave, 50., 150.),
            told("outer", Pointer::Leave, 50., 150.), told("front", HOVER, 50., 150.),
        ]);
    }

    #[test]
    fn a_press_stays_with_the_page_it_began_on() {
        let mut window = Window::open(EMBEDDED);
        assert_eq!(window.send(Pointer::Press, 40., 100.), [told("outer", Pointer::Leave, 40., 100.), told("child", Pointer::Press, 30., 50.)]);
        assert_eq!(window.send(DRAG, 40., 20.), [told("child", DRAG, 30., -30.)]);
        assert_eq!(window.send(Pointer::Release, 40., 20.), [
            told("child", Pointer::Release, 30., -30.), told("child", Pointer::Leave, 30., -30.), told("outer", HOVER, 40., 20.),
        ]);
        assert_eq!(window.send(Pointer::Press, 40., 20.), [told("outer", Pointer::Press, 40., 20.)]);
        assert_eq!(window.send(DRAG, 40., 100.), [told("outer", DRAG, 40., 100.)]);
        assert_eq!(window.send(Pointer::Release, 40., 100.), [
            told("outer", Pointer::Release, 40., 100.), told("outer", Pointer::Leave, 40., 100.), told("child", HOVER, 30., 50.),
        ]);
    }

    #[test]
    fn no_page_has_the_keys_after_a_press_on_an_inner_page_until_the_outer_one_is_pressed() {
        let mut window = Window::open(EMBEDDED);
        let outer = Some(window.page.0);
        window.send(HOVER, 40., 100.);
        assert_eq!(window.holder.keys(), outer);
        window.send(Pointer::Press, 40., 100.);
        window.send(Pointer::Release, 40., 100.);
        assert_eq!(window.holder.keys(), None);
        let steps = window.holder.settle(|_| None);
        assert!(!steps.is_empty());
        assert_eq!(window.holder.keys(), None);
        window.send(Pointer::Press, 40., 20.);
        assert_eq!(window.holder.keys(), outer);
    }

    #[test]
    fn a_press_ends_when_its_inner_page_is_taken_away() {
        let mut window = Window::open(EMBEDDED);
        window.send(Pointer::Press, 40., 100.);
        let steps = window.holder.settle(|_| None);
        assert_eq!(window.named(steps), [
            told("child", Pointer::Cancel, 0., 0.), told("child", Pointer::Leave, 30., 50.), told("outer", HOVER, 40., 100.),
        ]);
        assert_eq!(window.send(DRAG, 40., 20.), []);
        assert_eq!(window.send(Pointer::Release, 40., 20.), []);
        assert_eq!(window.send(HOVER, 40., 20.), [told("outer", HOVER, 40., 20.)]);
    }
}
