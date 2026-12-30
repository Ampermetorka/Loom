use super::theme::{Ink, Rgba, Theme};
use crate::layout::page::PageLayout;

#[derive(Clone, Copy)]
pub(super) enum Named {
    Text,
    Separator,
    Clear,
    Black,
}

impl Named {
    const ALL: [Self; 4] = [Self::Text, Self::Separator, Self::Clear, Self::Black];

    fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Separator => "separator",
            Self::Clear => "clear",
            Self::Black => "black",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Defaults {
    colors: [Rgba; Named::ALL.len()],
    generation: u64,
}

impl Default for Defaults {
    fn default() -> Self {
        Self { colors: Default::default(), generation: u64::MAX }
    }
}

impl Defaults {
    pub fn of(theme: &Theme) -> Self {
        Self {
            colors: Named::ALL.map(|named| theme.token(named.name())),
            generation: theme.generation(),
        }
    }
}

impl PageLayout {
    #[inline(always)]
    pub(super) fn refresh_defaults(&mut self) {
        if self.defaults.generation != self.theme.generation() {
            self.defaults = Defaults::of(&self.theme);
        }
    }

    #[inline(always)]
    pub(super) fn color(&self, ink: Ink, named: Named) -> Rgba {
        let color = match ink.shown() {
            Some(ink) => self.theme.rgba(ink),
            None if self.defaults.generation != self.theme.generation() => self.theme.token(named.name()),
            None => self.defaults.colors[named as usize],
        };
        debug_assert_eq!(color, self.theme.color(ink, named.name()));
        color
    }
}
