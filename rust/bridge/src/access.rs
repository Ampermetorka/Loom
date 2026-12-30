use loom_runtime::layout::tree::Kind;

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
