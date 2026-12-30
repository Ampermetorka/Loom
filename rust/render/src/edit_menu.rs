use crate::{
    Frame,
    geometry::Affine,
    list::{BoxShape, Command, DisplayList, Quad, Shadow, TextLine},
};
pub use loom_motion::menu_bubble::Pose;
pub use loom_runtime::controls::edit_menu::{Correction, EditChoice, EditCommand, EditMenu, EditOffer, SIDE, ShownEditMenu, WIDEST};

const CHOSEN_RADIUS: f32 = 5.;

#[derive(Clone, Copy, PartialEq)]
pub struct EditMenuColors {
    pub text: u32,
    pub disabled: u32,
    pub card: u32,
    pub separator: u32,
    pub accent: u32,
}

pub fn menu_pose(frame: Frame, opened: f64, closed: f64, time: f64, still: bool) -> Option<Pose> {
    loom_motion::menu_bubble::pose(opened.is_finite().then_some(opened), closed.is_finite().then_some(closed),
        time, still, loom_runtime::controls::edit_menu::CORNER, loom_motion::Size { width: frame.width, height: frame.height })
}

pub struct MenuRow<'a> {
    pub title: &'a str,
    pub frame: Frame,
    pub enabled: bool,
    pub selected: bool,
    pub opens_group: bool,
}

pub struct MenuLayout<'a> {
    pub frame: Frame,
    pub anchor: [f64; 2],
    pub right_to_left: bool,
    pub rows: Vec<MenuRow<'a>>,
}

impl<'a> From<&'a EditMenu> for MenuLayout<'a> {
    fn from(menu: &'a EditMenu) -> Self {
        Self {
            frame: menu.frame, anchor: [menu.anchor.x, menu.anchor.y], right_to_left: menu.right_to_left,
            rows: menu.rows.iter().enumerate().map(|(index, row)| MenuRow {
                title: &row.title, frame: row.frame, enabled: row.enabled,
                selected: menu.selected == Some(index), opens_group: row.command.opens_group(),
            }).collect(),
        }
    }
}

impl EditMenuColors {
    pub fn title(&self, row: &MenuRow<'_>) -> u32 {
        if row.selected { 0xffff_ffff } else if row.enabled { self.text } else { self.disabled }
    }
}

pub struct EditMenuDrawing {
    commands: Vec<Command>,
    shadow: [Shadow; 1],
    quads: Vec<Quad>,
    lines: Vec<TextLine>,
    pub transform: Affine,
    pub opacity: f64,
}

impl EditMenuDrawing {
    pub fn new(menu: &MenuLayout<'_>, colors: &EditMenuColors, lines: Vec<TextLine>, pose: Pose) -> Self {
        let panel = Quad { border: 0.5, border_color: colors.separator, ..plain(menu.frame, 0., colors.card | 0xff) };
        let chosen = menu.rows.iter().find(|row| row.selected).map(|row| plain(row.frame, CHOSEN_RADIUS, colors.accent));
        let separators = menu.rows.iter().skip(1).filter(|row| row.opens_group)
            .map(|row| plain(loom_runtime::controls::edit_menu::separator(row.frame), 0., colors.separator));
        let quads: Vec<_> = std::iter::once(panel).chain(separators).chain(chosen).collect();
        let commands = std::iter::once(Command::Shadow(0))
            .chain((0..quads.len() as u32).map(Command::Quad))
            .chain((0..lines.len() as u32).map(Command::Text))
            .collect();
        let shadow = Shadow {
            shape: quads[0].shape,
            offset: [0., 4.],
            blur: 14.,
            spread: 0.,
            inset: false,
            color: 0x3d,
        };
        let mut drawing = Self { commands, shadow: [shadow], quads, lines, transform: Affine::IDENTITY, opacity: 1. };
        drawing.pose(menu.anchor, pose);
        drawing
    }

    pub fn pose(&mut self, anchor: [f64; 2], pose: Pose) {
        let radii = [pose.radius as f32; 4];
        self.shadow[0].shape.radii = radii;
        self.quads[0].shape.radii = radii;
        self.opacity = pose.opacity;
        let [x, y] = anchor;
        let about = |x, y| Affine { tx: x, ty: y, ..Affine::IDENTITY };
        self.transform = about(-x, -y).then(Affine { a: pose.scale, d: pose.scale, ..Affine::IDENTITY }).then(about(x, y));
    }

    pub fn list(&self) -> DisplayList<'_> {
        DisplayList {
            commands: &self.commands,
            shadows: &self.shadow,
            quads: &self.quads,
            text: &self.lines,
            ..Default::default()
        }
    }
}

fn plain(frame: Frame, radius: f32, color: u32) -> Quad {
    Quad {
        shape: BoxShape { frame, radii: [radius; 4], smooth: false },
        color,
        border: 0.,
        border_color: 0,
        gradient: None,
    }
}
