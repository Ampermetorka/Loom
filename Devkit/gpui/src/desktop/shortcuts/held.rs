use super::Event;

const SHIFT: u32 = 1 << 17;
const CONTROL: u32 = 1 << 18;
const OPTION: u32 = 1 << 19;
const COMMAND: u32 = 1 << 20;
const CAPS_LOCK: u32 = 1 << 16;
const EXTENDED: u32 = 0xE000;
const ALT_GR_CONTROL: u32 = 0x21D;
const TYPED_TEXT: u32 = 0xE7;

const MODIFIERS: [(u32, u32, u32); 12] = [
    (0x10, 56, SHIFT),
    (0xA0, 56, SHIFT),
    (0xA1, 60, SHIFT),
    (0x11, 59, CONTROL),
    (0xA2, 59, CONTROL),
    (0xA3, 62, CONTROL),
    (0x12, 58, OPTION),
    (0xA4, 58, OPTION),
    (0xA5, 61, OPTION),
    (0x5B, 55, COMMAND),
    (0x5C, 54, COMMAND),
    (0x14, 57, CAPS_LOCK),
];

const KEYS: &[(u32, &[u32])] = &[
    (0x01, &[53, 18, 19, 20, 21, 23, 22, 26, 28, 25, 29, 27, 24, 51, 48, 12, 13, 14, 15, 17, 16, 32, 34, 31, 35, 33, 30, 36]),
    (0x1E, &[0, 1, 2, 3, 5, 4, 38, 40, 37, 41, 39, 50]),
    (0x2B, &[42, 6, 7, 8, 9, 11, 45, 46, 43, 47, 44]),
    (0x3B, &[122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 113, 107, 89, 91, 92, 78, 86, 87, 88, 69, 83, 84, 85, 82, 65, 105]),
    (0x56, &[10, 103, 111, 81]),
    (0x64, &[105, 107, 113, 106, 64, 79, 80, 90]),
    (0xE045, &[71, 113, 115, 126, 116]),
    (0xE04F, &[119, 125, 121, 114, 117]),
];

const SINGLE_KEYS: &[(u32, u32)] = &[
    (0x37, 67), (0x39, 49), (0x73, 94), (0x7D, 93), (0x7E, 95), (0xE01C, 76), (0xE035, 75), (0xE037, 105), (0xE04B, 123), (0xE04D, 124),
    (0xE05D, 110),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Interrupted = 0,
    KeyDown = 1,
    KeyRepeat = 2,
    KeyUp = 3,
    ButtonDown = 4,
    ButtonUp = 5,
    ModifierDown = 6,
    ModifierUp = 7,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub kind: Kind,
    pub code: u32,
    pub flags: u32,
}

impl Change {
    pub const INTERRUPTED: Self = Self { kind: Kind::Interrupted, code: 0, flags: 0 };
}

#[derive(Clone, Copy, PartialEq)]
enum Input {
    Key(u32),
    Modifier(u32, u32),
    Button(u32),
}

struct Press {
    input: Input,
    key: u32,
    is_settled: bool,
}

#[derive(Default)]
pub struct Held(Vec<Press>);

fn key_code(scan_code: u32, is_extended: bool) -> Option<u32> {
    let place = if is_extended { scan_code | EXTENDED } else { scan_code };
    let row = KEYS.iter().find_map(|(first, codes)| codes.get(place.checked_sub(*first)? as usize));
    row.copied().or_else(|| SINGLE_KEYS.iter().find(|(single, _)| *single == place).map(|(_, code)| *code))
}

fn translate(event: &Event, scan_code_of: impl Fn(u32) -> u32) -> Option<(Input, u32, bool)> {
    match *event {
        Event::Key { scan_code: ALT_GR_CONTROL, .. } | Event::Key { key: TYPED_TEXT, .. } => None,
        Event::Key { key, scan_code, flags } => {
            let is_down = flags & 0x80 == 0;
            if let Some((_, code, flag)) = MODIFIERS.iter().find(|(modifier, ..)| *modifier == key) {
                return Some((Input::Modifier(*code, *flag), key, is_down));
            }
            let (known, is_extended) = match scan_code {
                0 => {
                    let known = scan_code_of(key);
                    (known, known & 0xFF00 == EXTENDED)
                }
                _ => (scan_code, flags & 1 != 0),
            };
            Some((Input::Key(key_code(known & 0xFF, is_extended)?), key, is_down))
        }
        Event::Button { message, data } => {
            let (number, key) = match (message, data >> 16) {
                (0x207 | 0x208, _) => (2, 0x04),
                (0x20B | 0x20C, 1) => (3, 0x05),
                (0x20B | 0x20C, 2) => (4, 0x06),
                _ => return None,
            };
            Some((Input::Button(number), key, matches!(message, 0x207 | 0x20B)))
        }
    }
}

impl Held {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn hear(&mut self, event: &Event, scan_code_of: impl Fn(u32) -> u32) -> Option<Change> {
        let (input, key, is_down) = translate(event, scan_code_of)?;
        let was_held = self.0.iter().any(|press| press.input == input);
        match (is_down, was_held) {
            (true, false) => self.0.push(Press { input, key, is_settled: false }),
            (false, true) => self.0.retain(|press| press.input != input),
            _ => {}
        }
        let (kind, code) = match (input, is_down, was_held) {
            (Input::Key(code), true, false) => (Kind::KeyDown, code),
            (Input::Key(code), true, true) => (Kind::KeyRepeat, code),
            (Input::Key(code), false, true) => (Kind::KeyUp, code),
            (Input::Button(number), true, false) => (Kind::ButtonDown, number),
            (Input::Button(number), false, true) => (Kind::ButtonUp, number),
            (Input::Modifier(code, _), true, false) => (Kind::ModifierDown, code),
            (Input::Modifier(code, _), false, true) => (Kind::ModifierUp, code),
            _ => return None,
        };
        let flags = self.0.iter().map(|press| if let Input::Modifier(_, flag) = press.input { flag } else { 0 });
        Some(Change { kind, code, flags: flags.fold(0, |all, flag| all | flag) })
    }

    pub fn loses(&mut self, is_down: impl Fn(u32) -> bool) -> bool {
        let before = self.0.len();
        self.0.retain(|press| !press.is_settled || is_down(press.key));
        self.0.iter_mut().for_each(|press| press.is_settled = true);
        self.0.len() < before
    }
}
