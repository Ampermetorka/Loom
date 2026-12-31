use super::{Loop, LoopPart, finite::Tracks};
use crate::{
    controls::{search::{Layout, Search}, search_input::SearchState, search_slide::Slide},
    layout::SEARCH_SLIDE,
};
use loom_motion::slide_curve;

const FADE: f64 = 0.3;

#[derive(Clone, Default)]
pub struct SearchFieldSample {
    pub search: Search,
    pub layout: Layout,
    pub hint: String,
    pub slide: Option<Loop>,
    pub fade: Option<Loop>,
}

#[derive(Default)]
pub(crate) struct SearchMemory {
    pub(crate) instance: u32,
    slide: Slide,
    shown: Option<f64>,
    pub(crate) sample: SearchFieldSample,
}

impl SearchMemory {
    pub(crate) fn update(&mut self, state: &SearchState<'_>, time: Option<f64>, still: bool) -> Option<f64> {
        let now = time.unwrap_or(0.);
        let still = still || time.is_none();
        let (search, was) = (state.search, self.sample.search);
        if still || !search.clear() {
            self.shown = None;
        } else if self.slide.target.is_some() && search.focused && !was.focused && !was.clear() {
            self.shown = Some(now);
        }
        self.shown = self.shown.filter(|&start| now < start + FADE);
        self.slide.offset(state.layout.holder().x, search.focused, still, now);
        let mut slide = Tracks::default();
        if self.slide.remaining(now) != 0. {
            let start = self.slide.start;
            slide.scalar(5, start, SEARCH_SLIDE, 2., |elapsed| self.slide.remaining(start + elapsed));
        }
        let mut fade = Tracks::default();
        if let Some(start) = self.shown {
            fade.scalar(0, start, FADE, 255., |elapsed| slide_curve(FADE).progress(elapsed));
        }
        let play = |tracks: Tracks| (!tracks.rows.is_empty()).then(|| tracks.play(LoopPart::Turn));
        let sample = &mut self.sample;
        (sample.search, sample.layout) = (search, state.layout);
        state.hint.clone_into(&mut sample.hint);
        (sample.slide, sample.fade) = (play(slide), play(fade));
        [&sample.slide, &sample.fade].into_iter().flatten().filter_map(Loop::cleanup).reduce(f64::max)
    }
}
