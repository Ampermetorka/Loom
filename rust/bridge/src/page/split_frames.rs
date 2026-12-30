use super::{motion, stage::Stage};
use crate::split::{self, LoomSplitAct, LoomSplitAsk, LoomSplitHost, LoomSplitInsets, LoomSplitPlan};
use loom_runtime::model::Frame;

const SPLIT: &str = include_str!("../../../compiler/plans/SplitLayout.loom");
const LIVE: LoomSplitInsets = LoomSplitInsets { top: 0., leading: 0., bottom: 0., trailing: 0., is_live: true };

struct Window {
    id: u64,
    stage: Stage,
    now: f64,
}

impl Drop for Window {
    fn drop(&mut self) {
        crate::free(self.id);
    }
}

impl Window {
    fn open(now: f64) -> Self {
        let mut window = Self { id: split::new().id, stage: Stage::open(SPLIT), now };
        window.stage.size = [1000., 300.];
        for (index, min) in [300., 0.].into_iter().enumerate() {
            window.tell(LoomSplitAsk { kind: 1, pane: index as u64 + 1, index, min, max: min, ..Default::default() });
        }
        window.lay_out();
        window
    }

    fn tell(&self, ask: LoomSplitAsk) -> (LoomSplitPlan, Vec<u32>) {
        let host = LoomSplitHost { now: self.now, ..split::tests::host(false) };
        let plan = split::tell(self.id, self.stage.id, host, ask, Some(&[LIVE; 2]));
        let mut acts = vec![LoomSplitAct::default(); plan.act_count];
        assert!(split::take_acts(self.id, Some(&mut acts)));
        (plan, acts.iter().map(|act| act.kind).collect())
    }

    fn lay_out(&self) {
        self.tell(LoomSplitAsk { kind: 9, ..Default::default() });
    }

    fn slide_the_list_to(&self, width: f64) {
        self.tell(LoomSplitAsk { kind: 7, animated: true, ..Default::default() });
        self.tell(LoomSplitAsk { kind: 3, pane: 1, sizes: true, min: width, max: width, ..Default::default() });
        self.lay_out();
        self.tell(LoomSplitAsk { kind: 8, ..Default::default() });
    }

    fn list(&self) -> Frame {
        let element = self.stage.element("pane:1");
        self.stage.page(|live| live.page.snapshot().unwrap().layout.layout.tree.n(element).frame)
    }

    fn steps(&self) -> usize {
        self.stage.page(|live| live.page.session().effects().len())
    }

    fn moves(&self) -> bool {
        let answer = motion(self.stage.id);
        let is_moving = crate::find::<Vec<u8>>(answer.id).unwrap()[0] & 1 != 0;
        assert!(crate::free(answer.id));
        is_moving
    }
}

#[test]
fn the_page_places_the_panes_and_rests() {
    let mut window = Window::open(f64::NAN);
    assert_eq!(window.stage.draw(0., &[]), None);
    assert_eq!((window.list(), window.steps()), (Frame { x: 0., y: 0., width: 300., height: 300. }, 0));
    assert!(!window.moves());
}

#[test]
fn a_slide_runs_with_the_frames_of_the_page_and_the_host_asks_only_for_what_the_app_does() {
    let mut window = Window::open(f64::NAN);
    window.stage.draw(0., &[]);
    window.slide_the_list_to(400.);
    assert!(window.moves());
    let mut seams = vec![300.];
    while window.moves() {
        assert!(seams.len() < 1000, "the slide ends");
        std::thread::sleep(std::time::Duration::from_millis(5));
        let time = window.stage.time + 0.01;
        window.stage.draw(time, &[]);
        assert_eq!(window.steps(), 1, "each frame wakes the host once");
        let (_, acts) = window.tell(LoomSplitAsk::default());
        assert!(acts.iter().all(|kind| [2, 5, 16].contains(kind)), "no pane is placed by the host: {acts:?}");
        if acts.contains(&2) {
            window.lay_out();
        }
        seams.push(window.list().width);
        window.stage.draw(time, &[]);
        assert_eq!((window.list().width, window.steps()), (seams[seams.len() - 1], 0), "one frame is one step");
    }
    assert!(seams.is_sorted() && seams.iter().any(|&seam| seam > 300. && seam < 400.), "{seams:?}");
    window.stage.draw(100., &[]);
    assert_eq!((window.list().width, window.steps()), (400., 0));
}

#[test]
fn a_clock_of_the_host_moves_nothing_on_its_own() {
    let mut window = Window::open(0.);
    window.stage.draw(0., &[]);
    window.slide_the_list_to(400.);
    window.stage.draw(1., &[]);
    assert_eq!((window.list().width, window.moves()), (300., false));
    for now in [0., 9., 9.1] {
        window.now = now;
        window.tell(LoomSplitAsk { kind: 11, ..Default::default() });
    }
    window.stage.draw(1., &[]);
    assert!(window.list().width > 300. && window.list().width < 400.);
}

#[test]
fn a_command_to_the_page_sees_the_panes_that_were_told_before_it() {
    let window = Window::open(f64::NAN);
    window.stage.set("wallpaper", loom_runtime::session::Input::Null);
    assert!(window.stage.value("view").contains("pane:1"));
}
