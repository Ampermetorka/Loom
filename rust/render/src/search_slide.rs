use loom_runtime::{controls::search_slide::Slide, identity::InstanceId, layout::page::PageLayout};
use std::collections::HashMap;

#[derive(Default)]
pub struct SearchSlides {
    session: u64,
    slides: HashMap<InstanceId, Slide>,
    time: Option<f64>,
}

impl SearchSlides {
    pub fn begin(&mut self, session: u64, layout: &PageLayout) {
        if self.session != session {
            self.session = session;
            self.slides.clear();
        }
        self.time = layout.field_time().filter(|_| !layout.is_still());
        self.slides.retain(|_, slide| std::mem::take(&mut slide.drawn));
    }

    pub fn offset(&mut self, id: InstanceId, x: f64, focused: bool) -> f64 {
        let slide = self.slides.entry(id).or_default();
        slide.offset(x, focused, self.time.is_none(), self.time.unwrap_or(0.))
    }
}
