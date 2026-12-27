use crate::scroll::ControlRect;
use loom_runtime::controls::{
    Point,
    menu::{self, MenuEntry},
    menu_events::{self, MenuContext, MenuEvent, MenuRoute},
    popover,
    submenu::{self, Activation, Arm, Entry, Focus, Rows},
};

#[repr(C)]
pub struct Context {
    hover: bool,
    consume_outside: bool,
    blocks_parent: bool,
    window_keyboard: bool,
    in_menu: bool,
    side_panel: bool,
    parent_event: bool,
    routed: bool,
    expanded: bool,
    in_expanded: bool,
    top: bool,
}

#[repr(C)]
#[derive(Default)]
pub struct Route {
    pub action: u32,
    pub swallow: bool,
    pub interacted: bool,
    pub consume_token: bool,
}

pub fn event(code: u32) -> MenuEvent {
    use MenuEvent::*;
    match code {
        0 => LeftDown,
        1 => RightDown,
        2 => OtherDown,
        3 => LeftUp,
        4 => RightUp,
        5 => Moved,
        6 => Entered,
        7 => Exited,
        8 => Wheel,
        65536..=131071 => Key(code as u16),
        _ => Other,
    }
}

pub fn route(code: u32, c: Context, mut interacted: bool) -> Route {
    let mut consume_token = false;
    let decision = menu_events::route(
        event(code),
        MenuContext {
            hover: c.hover,
            consume_outside: c.consume_outside,
            blocks_parent: c.blocks_parent,
            window_keyboard: c.window_keyboard,
            in_menu: c.in_menu,
            side_panel: c.side_panel,
            parent_event: c.parent_event,
            routed: c.routed,
            expanded: c.expanded,
            in_expanded: c.in_expanded,
            top: c.top,
        },
        &mut interacted,
        || {
            consume_token = true;
            false
        },
    );
    let (action, swallow) = match decision {
        MenuRoute::Pass => (0, false),
        MenuRoute::Swallow => (1, true),
        MenuRoute::Key {
            swallow_if_unhandled,
        } => (2, swallow_if_unhandled),
        MenuRoute::OutsideDrag => (3, false),
        MenuRoute::Close { swallow } => (4, swallow),
        MenuRoute::CloseAsync => (5, false),
        MenuRoute::CloseUnanimated { swallow } => (6, swallow),
        MenuRoute::CheckHover { swallow } => (7, swallow),
    };
    Route {
        action,
        swallow,
        interacted,
        consume_token,
    }
}

pub fn monitor(same: bool, drag: bool, up: bool) -> u32 {
    let (swallow, remove) = menu_events::outside_monitor(same, drag, up);
    u32::from(swallow) + 2 * u32::from(remove)
}

fn entry(bits: u8) -> Entry {
    Entry {
        selectable: bits & 3 == 0,
        enabled: bits & 4 != 0,
        submenu: bits & 8 != 0,
        picks_with_submenu: bits & 16 != 0,
        hovers: bits & 32 != 0,
        ..Default::default()
    }
}

pub fn activate(bits: u8, mouse: bool) -> u32 {
    match submenu::activate(entry(bits), mouse) {
        Activation::Ignore => 0,
        Activation::Pick => 1,
        Activation::Submenu(Focus::Pointer) => 2,
        Activation::Submenu(Focus::Keyboard) => 3,
    }
}

fn index(row: isize) -> Option<usize> {
    row.try_into().ok()
}
fn output(row: Option<usize>) -> isize {
    row.map_or(-1, |i| i as isize)
}
pub fn arm(bits: u8, row: isize, current: isize, handles: bool) -> isize {
    match submenu::arm_entry(index(row), index(current), Some(entry(bits)), handles) {
        None => -2,
        Some(Arm::Cancel) => -1,
        Some(Arm::Schedule(i)) => i as isize,
    }
}

#[repr(C)]
pub struct Move {
    pub highlighted: isize,
    pub opening: isize,
    pub clear: bool,
    pub leave: bool,
}
impl Move {
    pub const NONE: Self = Self {
        highlighted: -1,
        opening: -1,
        clear: false,
        leave: false,
    };
}

pub fn pointer(
    hover_bits: u8,
    highlight_bits: u8,
    hovered: isize,
    highlighted: isize,
    selected: isize,
    child: isize,
) -> Move {
    let m = submenu::pointer_entries(
        Rows {
            hovered: index(hovered),
            highlighted: index(highlighted),
        },
        |i| {
            Some(entry(if i as isize == hovered {
                hover_bits
            } else {
                highlight_bits
            }))
        },
        index(selected),
        index(child),
    );
    Move {
        highlighted: output(m.highlighted),
        opening: output(m.opening),
        clear: m.clears_selection,
        leave: m.leaves_submenu,
    }
}

fn item(bits: u8) -> MenuEntry<'static> {
    MenuEntry {
        searchable: "",
        equivalent: "",
        enabled: bits & 4 != 0,
        separator: bits & 1 != 0,
        inert: bits & 2 != 0,
        submenu: bits & 8 != 0,
    }
}

pub fn step(rows: &[u8], selected: isize, forward: bool, wrap: bool) -> isize {
    let entries = rows.iter().copied().map(item).collect::<Vec<_>>();
    output(menu::step(&entries, index(selected), forward, wrap))
}

#[repr(C)]
#[derive(Default)]
pub struct Dimensions {
    width: f64,
    height: f64,
    scrolls: bool,
}

pub fn size(
    width: f64,
    height: f64,
    min: f64,
    max: f64,
    screen_width: f64,
    screen_height: f64,
    limits: &[f64],
) -> Dimensions {
    let (p, scrolls) = submenu::size(
        Point {
            x: width,
            y: height,
        },
        min,
        max,
        screen_height,
        limits.iter().copied(),
    );
    let width = if screen_width.is_finite() && screen_width > 0. {
        p.x.min(min.max(screen_width - 200.))
    } else {
        p.x
    };
    Dimensions {
        width,
        height: p.y,
        scrolls,
    }
}

pub fn clip(rect: ControlRect, bounds: ControlRect) -> ControlRect {
    popover::clipped_anchor(rect.into(), bounds.into()).map_or_else(ControlRect::default, |f| {
        ControlRect {
            x: f.x,
            y: f.y,
            width: f.width,
            height: f.height,
        }
    })
}
