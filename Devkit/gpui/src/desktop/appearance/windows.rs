use super::LoomAppearance;
use std::sync::{Mutex, PoisonError};
use windows::{
    Foundation::TypedEventHandler,
    UI::{
        Color,
        ViewManagement::{UIColorType, UISettings},
    },
    core::Result,
};

static WATCHED: Mutex<Option<UISettings>> = Mutex::new(None);

fn is_light(color: Color) -> bool {
    5 * u32::from(color.G) + 2 * u32::from(color.R) + u32::from(color.B) > 8 * 128
}

fn appearance(accent: Color, text: Color, has_motion: bool, has_transparency: bool) -> LoomAppearance {
    let [red, green, blue, alpha] = [accent.R, accent.G, accent.B, accent.A].map(|part| f64::from(part) / 255.);
    LoomAppearance { red, green, blue, alpha, dark: is_light(text), reduced_motion: !has_motion, reduced_transparency: !has_transparency }
}

fn describe() -> Result<LoomAppearance> {
    let settings = UISettings::new()?;
    let (accent, text) = (settings.GetColorValue(UIColorType::Accent)?, settings.GetColorValue(UIColorType::Foreground)?);
    Ok(appearance(accent, text, settings.AnimationsEnabled()?, settings.AdvancedEffectsEnabled()?))
}

fn follow(changed: fn()) -> Result<UISettings> {
    let settings = UISettings::new()?;
    settings.ColorValuesChanged(&TypedEventHandler::new(move |_, _| {
        changed();
        Ok(())
    }))?;
    settings.AdvancedEffectsEnabledChanged(&TypedEventHandler::new(move |_, _| {
        changed();
        Ok(())
    }))?;
    let _ = settings.AnimationsEnabledChanged(&TypedEventHandler::new(move |_, _| {
        changed();
        Ok(())
    }));
    Ok(settings)
}

pub fn current() -> LoomAppearance {
    describe().unwrap_or_default()
}

pub fn watch(changed: fn()) {
    let mut watched = WATCHED.lock().unwrap_or_else(PoisonError::into_inner);
    if watched.is_none() {
        *watched = follow(changed).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::appearance::loom_appearance_observe;

    #[test]
    fn colors_are_sorted_and_divided() {
        let (white, black) = (Color { A: 255, R: 255, G: 255, B: 255 }, Color { A: 255, R: 0, G: 0, B: 0 });
        let light = LoomAppearance { red: 0.2, green: 0.4, blue: 0.8, alpha: 1., dark: false, reduced_motion: false, reduced_transparency: false };
        assert_eq!(appearance(Color { A: 0xff, R: 0x33, G: 0x66, B: 0xcc }, black, true, true), light);
        let dark = LoomAppearance { alpha: 0., dark: true, reduced_motion: true, reduced_transparency: true, ..light };
        assert_eq!(appearance(Color { A: 0, R: 0x33, G: 0x66, B: 0xcc }, white, false, false), dark);
    }

    #[test]
    fn windows_answers_and_accepts_an_observer() {
        extern "C" fn changed(_: LoomAppearance, _: bool, _: bool) {}
        let state = loom_appearance_observe(changed);
        println!("{state:?}");
        assert!(WATCHED.lock().unwrap().is_some());
        assert_eq!(describe().unwrap(), state);
        assert_eq!(state.alpha, 1.);
    }
}
