use crate::{scroll::ControlRect, vectors::LoomVectorPoint};
use loom_runtime::controls::{Point, pickers::TimeLayout};

#[derive(Default)]
#[repr(C)]
pub struct Metrics {
    font_size: f64,
    weight: f64,
    padding_x: f64,
    padding_y: f64,
    radius: f64,
}

pub fn metrics() -> Metrics {
    Metrics {
        font_size: TimeLayout::FONT_SIZE.into(),
        weight: TimeLayout::FONT_WEIGHT.into(),
        padding_x: TimeLayout::FIELD_PADDING.x,
        padding_y: TimeLayout::FIELD_PADDING.y,
        radius: TimeLayout::FOCUS_RADIUS,
    }
}

#[derive(Default)]
#[repr(C)]
pub struct Separators {
    first: ControlRect,
    second: ControlRect,
}

pub fn layout(width: f64, height: f64, colon_width: f64, colon_height: f64, fields: &mut [ControlRect]) -> Separators {
    let Some(minutes) = fields.get(1) else { return Separators::default() };
    let (place, [first, second]) = TimeLayout::arrange(
        Point { x: width, y: height },
        minutes.width,
        fields.len() > 2,
        Point { x: colon_width, y: colon_height },
    );
    for (index, field) in fields.iter_mut().enumerate() {
        *field = place(index, Point { x: field.width, y: field.height }).into();
    }
    Separators { first: first.into(), second: second.into() }
}

#[derive(Default)]
#[repr(C)]
pub struct Frames {
    hours: ControlRect,
    minutes: ControlRect,
    seconds: ControlRect,
    separators: Separators,
}

pub fn frames(size: LoomVectorPoint, colon: LoomVectorPoint, sizes: [LoomVectorPoint; 3], has_seconds: bool) -> Frames {
    let mut fields = sizes.map(|p| ControlRect { width: p.x, height: p.y, ..ControlRect::default() });
    let count = if has_seconds { 3 } else { 2 };
    let separators = layout(size.x, size.y, colon.x, colon.y, &mut fields[..count]);
    let [hours, minutes, seconds] = fields;
    Frames { hours, minutes, seconds, separators }
}

#[test]
fn time_picker_key_edits_commit_once_and_keep_pending_digits_when_blocked() {
    use loom_runtime::controls::pickers::{TimeKey, TimePicker, time_key, time_key_name};

    let mut picker = TimePicker::default();
    let key = |code| time_key(code, false, false, true);
    assert_eq!(picker.press(key(18)), TimeKey::Ignore);
    picker.begin(Some(0));
    assert_eq!(picker.press(key(18)), TimeKey::Digit(1));
    assert_eq!((picker.time.hours, picker.focused, picker.replaces), (1, Some(0), false));

    let first = picker;
    for (busy, enabled) in [(true, true), (false, false)] {
        for blocked in [time_key(25, false, busy, enabled), time_key_name("right", false, busy, enabled)] {
            assert_eq!(picker.press(blocked), TimeKey::Ignore);
            assert_eq!(picker, first);
        }
    }

    assert_eq!(picker.press(key(26)), TimeKey::Digit(7));
    assert_eq!((picker.time.hours, picker.focused, picker.replaces), (17, Some(1), true));
    assert_eq!(picker.press(key(82)), TimeKey::Digit(0));
    assert_eq!(picker.press(key(87)), TimeKey::Digit(5));
    assert_eq!((picker.time.minutes, picker.focused), (5, Some(0)));
    assert_eq!(picker.press(time_key_name("tab", true, true, true)), TimeKey::Move(false));
    assert_eq!(picker.focused, Some(1));
    assert_eq!(picker.press(key(53)), TimeKey::Leave);
}

#[test]
fn time_picker_field_frames_and_pointer_edges_match_measured_layout() {
    use loom_runtime::{controls::pickers::TimeValue, layout::box_model::Size, model::Frame};

    let style = metrics();
    assert_eq!((style.font_size, style.weight, style.radius), (13., 400., 4.));
    for scale in [1., 1.5, 2.] {
        for seconds in [None, Some(7)] {
            let time = TimeValue { hours: 9, minutes: 41, seconds };
            let size = Point { x: 119.5 * scale, y: 29.5 * scale };
            let measure = |text: &str| {
                let (width, height) = match text {
                    "09" => (16.25, 16.),
                    "41" => (15., 17.),
                    "07" => (17., 16.5),
                    ":" => (3.25, 15.5),
                    _ => unreachable!(),
                };
                Size { width: width * scale, height: height * scale }
            };
            let reference = TimeLayout::measured(time, size, |s| Ok::<_, ()>(measure(s))).unwrap();
            let mut fields: Vec<_> = time.digits().map(|digits| {
                let line = measure(&digits);
                ControlRect {
                    width: line.width.ceil() + style.padding_x,
                    height: line.height + style.padding_y,
                    ..ControlRect::default()
                }
            }).collect();
            let colon = measure(":");
            let pair = layout(size.x, size.y, colon.width.ceil(), colon.height, &mut fields);
            assert_eq!(reference.separators, [Frame::from(pair.first), Frame::from(pair.second)]);
            for (index, field) in fields.into_iter().enumerate() {
                assert_eq!(reference.fields[index], Frame::from(field));
                assert_eq!(reference.field(Point { x: field.x, y: field.y }), Some(index));
                assert_eq!(reference.field(Point { x: field.x + field.width, y: field.y }), None);
                assert_eq!(reference.field(Point { x: field.x, y: field.y + field.height }), None);
                assert_eq!(reference.field(Point { x: pair.first.x, y: pair.first.y }), None);
            }
        }
    }
}
