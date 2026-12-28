use super::{Stage, theme::Rgba};
use crate::hashing::Map;
use crate::layout::page::PageLayout;
use loom_motion::{Curve, letter_morph};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextMorph {
    pub start: f64,
    pub elapsed: f64,
    pub curve: Option<Curve>,
    pub was_blank: bool,
    pub blank_color: Option<Rgba>,
    pub only_fades: bool,
}

struct Active {
    morph: TextMorph,
    lasts: Cell<Option<f64>>,
}

impl Active {
    fn end(&self) -> f64 {
        self.lasts.get().unwrap_or_else(|| letter_morph::one_line(self.morph.curve))
    }
}

#[derive(Default)]
pub(crate) struct TextMorphs {
    labels: Map<u32, String>,
    colors: Map<u32, Rgba>,
    pending: Map<u32, (Option<Curve>, String, Rgba)>,
    active: Map<u32, Active>,
}

impl TextMorphs {
    pub(crate) fn holds(&self, element: u32) -> bool {
        !self.labels.is_empty() && self.labels.contains_key(&element)
    }

    pub(crate) fn forget(&mut self, element: u32) {
        if !self.labels.is_empty() {
            self.labels.remove(&element);
        }
        if !self.colors.is_empty() {
            self.colors.remove(&element);
        }
        if !self.pending.is_empty() {
            self.pending.remove(&element);
        }
        if !self.active.is_empty() {
            self.active.remove(&element);
        }
    }

    pub(crate) fn update(&mut self, element: u32, text: String, curve: Option<Curve>, color: Rgba) {
        if self.labels.get(&element) == Some(&text) {
            self.colors.insert(element, color);
            return;
        }
        if let Some(shown) = self.labels.insert(element, text) {
            let shown_color = self.colors.get(&element).copied().unwrap_or(color);
            self.pending
                .entry(element)
                .and_modify(|p| p.0 = curve)
                .or_insert((curve, shown, shown_color));
        }
        self.colors.insert(element, color);
    }

    pub(crate) fn tick(&mut self, stage: Stage) -> bool {
        let mut changed = !self.pending.is_empty();
        let running = self.active.len();
        self.active.retain(|_, active| stage.time.is_finite() && (active.morph.only_fades || !stage.reduces_motion));
        changed |= self.active.len() != running;
        if !stage.time.is_finite() {
            self.pending.clear();
            return changed;
        }
        for (element, (curve, shown, shown_color)) in self.pending.drain() {
            let next = self.labels.get(&element).map_or("", String::as_str);
            if shown != next {
                let was_blank = shown.chars().all(char::is_whitespace);
                let morph = TextMorph {
                    start: stage.time,
                    elapsed: 0.,
                    curve,
                    was_blank,
                    blank_color: was_blank.then_some(shown_color),
                    only_fades: stage.reduces_motion,
                };
                self.active.insert(element, Active { morph, lasts: Cell::new(None) });
            }
        }
        self.active.retain(|_, active| {
            let elapsed = stage.time - active.morph.start;
            changed |= elapsed != active.morph.elapsed;
            active.morph.elapsed = elapsed;
            elapsed >= 0. && elapsed < active.end()
        });
        changed
    }
}

impl PageLayout {
    pub fn text_morphing(&self) -> bool {
        !self.text_morphs.active.is_empty()
    }

    pub fn text_morph(&self, element: u32) -> Option<TextMorph> {
        self.text_morphs.active.get(&element).map(|active| active.morph)
    }

    pub fn is_view_moving(&self, element: u32) -> bool {
        self.movers.moves(element)
    }

    pub fn text_morph_lasts(&self, element: u32, seconds: f64) {
        if let Some(active) = self.text_morphs.active.get(&element) {
            active.lasts.set(Some(seconds));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_morph_without_source_glyphs_brings_in_every_letter() {
        let mut labels = TextMorphs::default();
        labels.update(7, String::new(), None, [0., 0., 0., 1.]);
        labels.tick(Stage::at(0.));
        for (text, was_blank) in [("label", true), (" ", false), ("label", true)] {
            labels.update(7, text.into(), None, [0., 0., 0., 1.]);
            assert!(labels.tick(Stage::at(0.)));
            assert_eq!(labels.active[&7].morph.was_blank, was_blank);
        }
        labels.tick(Stage::at(0.32));
        assert!(labels.active.is_empty());
    }

    #[test]
    fn text_morph_remembers_the_color_of_an_empty_source() {
        let mut labels = TextMorphs::default();
        let old = [0.1, 0.2, 0.3, 1.];
        let new = [0.8, 0.7, 0.6, 1.];
        labels.update(7, String::new(), None, old);
        labels.tick(Stage::at(0.));
        labels.update(7, "shown".into(), None, new);
        labels.tick(Stage::at(1.));
        assert_eq!(labels.active[&7].morph.blank_color, Some(old));
    }

    #[test]
    fn text_morph_lasts_as_long_as_its_drawing_says() {
        let mut labels = TextMorphs::default();
        for (time, text) in [(0., "long"), (0., "longer")] {
            labels.update(5, text.into(), None, [0., 0., 0., 1.]);
            labels.tick(Stage::at(time));
        }
        labels.active[&5].lasts.set(Some(0.62));
        labels.tick(Stage::at(0.5));
        assert_eq!(labels.active[&5].morph.elapsed, 0.5);
        labels.tick(Stage::at(0.63));
        assert!(labels.active.is_empty());
    }

    #[test]
    fn text_morph_starts_from_the_text_shown_last() {
        let mut labels = TextMorphs::default();
        for text in ["a", "b", "a"] {
            labels.update(3, text.into(), None, [0., 0., 0., 1.]);
            if text == "a" {
                labels.tick(Stage::at(0.));
            }
        }
        assert!(labels.active.is_empty());
    }

    #[test]
    fn text_morph_ticks_only_until_settled() {
        let mut labels = TextMorphs::default();
        labels.update(3, "1".into(), None, [0., 0., 0., 1.]);
        assert!(!labels.tick(Stage::at(1.)));
        labels.update(3, "2".into(), None, [0., 0., 0., 1.]);
        assert!(labels.tick(Stage::at(1.)));
        assert_eq!(labels.active[&3].morph.elapsed, 0.);
        assert!(!labels.tick(Stage::at(1.)));
        labels.update(3, "2".into(), None, [0., 0., 0., 1.]);
        assert!(labels.tick(Stage::at(1.08)));
        assert_eq!(labels.active[&3].morph.start, 1.);
        assert!(labels.tick(Stage::at(1.18)));
        assert!(!labels.active.is_empty());
        assert!(labels.tick(Stage::at(1.33)));
        assert!(labels.active.is_empty());
        assert!(!labels.tick(Stage::at(2.)));
    }

    #[test]
    fn text_morph_only_fades_with_reduced_motion() {
        let mut labels = TextMorphs::default();
        let calm = |time| Stage { reduces_motion: true, ..Stage::at(time) };
        for (time, text) in [(0., "a"), (0., "b"), (0.1, "")] {
            labels.update(3, text.into(), None, [0., 0., 0., 1.]);
            labels.tick(calm(time));
        }
        let morph = labels.active[&3].morph;
        assert_eq!((morph.only_fades, morph.start), (true, 0.1));
        labels.tick(calm(0.2));
        assert_eq!(labels.active[&3].morph.elapsed, 0.1);
    }

    #[test]
    fn text_morph_retarget_and_cancel() {
        let mut labels = TextMorphs::default();
        for (i, text) in ["a", "b", "c"].into_iter().enumerate() {
            labels.update(3, text.into(), Some(Curve::named("linear", 0.5, 0.)), [0., 0., 0., 1.]);
            labels.tick(Stage::at(i as f64 * 0.125));
        }
        let movement = |labels: &TextMorphs| {
            let morph = labels.active[&3].morph;
            morph.curve.unwrap().progress(morph.elapsed)
        };
        assert_eq!(movement(&labels), 0.);
        labels.tick(Stage::at(0.5));
        assert_eq!(movement(&labels), 0.5);
        assert!(labels.tick(Stage {
            reduces_motion: true,
            ..Stage::at(0.5)
        }));
        assert!(labels.active.is_empty());
        labels.update(3, "d".into(), None, [0., 0., 0., 1.]);
        labels.forget(3);
        assert!(!labels.tick(Stage::at(1.)));
    }
}
