use loom_runtime::{
    access::{Reading, Role},
    layout::tree::Kind,
};

#[repr(C)]
pub struct Traits {
    adjust: bool,
    tap: bool,
    press: bool,
    labelled: bool,
    checkmark: bool,
}

pub fn role(kind: u8, t: Traits) -> u8 {
    match Role::infer(
        Kind::from_code(kind).unwrap_or(Kind::Group),
        t.adjust,
        t.tap,
        t.press,
        t.labelled,
        t.checkmark,
    ) {
        Reading::Role(role) => role as u8,
        Reading::Text => 253,
        Reading::Label => 254,
        Reading::Silent => 255,
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Actions {
    press: bool,
    adjust: bool,
    pub edit: bool,
}
pub fn actions(
    kind: u8,
    disabled: bool,
    interactive: bool,
    slider: bool,
    press: bool,
    link: bool,
    adjust: bool,
) -> Actions {
    let edit = match Kind::from_code(kind) {
        Some(Kind::Slider) => !disabled && slider,
        Some(Kind::StepSlider) => interactive,
        _ => false,
    };
    Actions {
        press: if press || link {
            !disabled
        } else {
            interactive
        },
        adjust: edit || adjust && !disabled,
        edit,
    }
}

pub fn distance(start: f64, end: f64, low: f64, high: f64) -> f64 {
    if start < low {
        start - low
    } else if end > high {
        (end - high).min(start - low)
    } else {
        f64::NAN
    }
}

pub fn press(
    disabled: bool,
    text: bool,
    link: bool,
    handler: bool,
    single: bool,
    field: bool,
    toggle: bool,
) -> u8 {
    match () {
        _ if disabled && (link || single) => 0,
        _ if text => 1,
        _ if link => 2,
        _ if handler => 3,
        _ if single => 4,
        _ if field => 5,
        _ if toggle => 6,
        _ => 7,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reveal_uses_the_nearer_edge_and_keeps_an_oversize_item_at_its_start() {
        assert!(distance(10., 90., 10., 90.).is_nan());
        assert_eq!(distance(5., 20., 10., 90.), -5.);
        assert_eq!(distance(80., 95., 10., 90.), 5.);
        assert_eq!(distance(20., 150., 10., 90.), 10.);
        assert_eq!(distance(10., 150., 10., 90.), 0.);
        assert_eq!(distance(5., 150., 10., 90.), -5.);
    }
}
