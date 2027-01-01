use super::actions::{acts, holds, last, properties, waits};
use super::fields::is_secret;
use super::{AccessNode, key};
use crate::layout::tree::Kind;
use crate::model::Trust;
use crate::session::Session;
use crate::values::Result;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allowed(pub u32);

impl Allowed {
    pub const PRESS: Self = Self(1 << 5);
    pub const MENU: Self = Self(1 << 6);
    pub const ADJUST: Self = Self(1 << 7);
    pub const FOCUS: Self = Self(1 << 9);
    pub const EDIT: Self = Self(1 << 11);
    pub const REVEAL: Self = Self(1 << 12);

    pub fn has(self, action: Self) -> bool {
        self.0 & action.0 == action.0
    }

    pub(super) fn only(self, actions: &[Self]) -> Self {
        Self(self.0 & actions.iter().fold(0, |all, action| all | action.0))
    }

    fn with(self, action: Self, offered: bool) -> Self {
        if offered { Self(self.0 | action.0) } else { self }
    }
}

fn opens_menu(session: &Session<'_>, instance: u32) -> Result<bool> {
    Ok(acts(session, instance, key::ON_MENU)? && !holds(session, instance, key::DISABLED)?)
}

fn menu_owner(session: &Session<'_>, instance: u32) -> Result<Option<u32>> {
    let mut at = Some(instance);
    while let Some(instance) = at {
        if opens_menu(session, instance)? {
            break;
        }
        at = session.instances()[instance as usize].parent;
    }
    Ok(match at {
        Some(owner) if is_empty_action(session, owner, key::ON_MENU)? => None,
        found => found,
    })
}

fn is_empty_action(session: &Session<'_>, instance: u32, key: u16) -> Result<bool> {
    let action = last(properties(session, instance)?, key).and_then(|property| property.action);
    let actions = &session.document().program.actions;
    Ok(action.and_then(|id| actions.get(id.0 as usize)).is_some_and(|action| action.ops.count == 0))
}

fn takes_press(session: &Session<'_>, instance: u32, kind: Kind, disabled: bool) -> Result<bool> {
    let acts = |key| acts(session, instance, key);
    let bound = last(properties(session, instance)?, key::BINDING).is_some();
    if matches!(kind, Kind::ColorPicker | Kind::TimePicker) {
        return Ok(true);
    }
    if disabled && !acts(key::ON_TAP)? {
        return Ok(false);
    }
    Ok(match kind {
        Kind::Toggle => bound || acts(key::ON_TAP)? || acts(key::ON_CHANGE)?,
        Kind::Slider => bound || acts(key::ON_CHANGE)?,
        Kind::StepSlider => !disabled && (bound || acts(key::ON_CHANGE)?),
        Kind::PieChart => true,
        Kind::Segments | Kind::Button => !disabled,
        Kind::Chart | Kind::ChartPreview | Kind::ChartLegend => !disabled && acts(key::ON_TAP)?,
        Kind::HStack | Kind::VStack | Kind::ZStack => {
            acts(key::ON_TAP)? && !is_empty_action(session, instance, key::ON_TAP)? || acts(key::ON_LONG_PRESS)?
        }
        _ => acts(key::ON_TAP)? || acts(key::ON_LONG_PRESS)?,
    })
}

pub fn allowed(session: &Session<'_>, node: &AccessNode) -> Result<Allowed> {
    let found = control(session, node)?;
    let kind = Kind::from_code(session.instances()[node.instance as usize].kind);
    let is_split = kind == Some(Kind::Segments) || matches!(node.role, super::Role::CodeField | super::Role::TimePicker | super::Role::Tokens);
    Ok(if is_split { found.only(&[Allowed::REVEAL]) } else { found })
}

pub(super) fn takes_text(kind: Kind) -> bool {
    matches!(kind, Kind::TextField | Kind::SearchField | Kind::TokenField | Kind::CodeField | Kind::KeyEntry)
}

pub(super) fn control(session: &Session<'_>, node: &AccessNode) -> Result<Allowed> {
    if node.role == super::Role::ScrollBar && !waits(session, node.instance)? {
        return Ok(Allowed(Allowed::REVEAL.0 | Allowed::ADJUST.0 | Allowed::EDIT.0));
    }
    Allowed::for_item(session, node.instance, node.focused, node.link.is_some())
}

impl Allowed {
    pub fn for_item(session: &Session<'_>, instance: u32, focused: bool, linked: bool) -> Result<Self> {
        let disabled = holds(session, instance, key::DISABLED)?;
        let kind = Kind::from_code(session.instances()[instance as usize].kind).unwrap_or(Kind::Group);
        let is_field = takes_text(kind);
        let menu = if is_field { None } else { menu_owner(session, instance)? };
        if waits(session, instance)? {
            let opens = match menu {
                Some(owner) => !disabled && !waits(session, owner)?,
                None => false,
            };
            return Ok(Allowed::default().with(Allowed::MENU, opens));
        }
        let found = Allowed::REVEAL;
        if is_field {
            if disabled {
                return Ok(found);
            }
            return Ok(found
                .with(Allowed::MENU, opens_menu(session, instance)?)
                .with(Allowed::PRESS, kind == Kind::SearchField && !focused)
                .with(Allowed::FOCUS, true)
                .with(Allowed::EDIT, !is_secret(session, instance)?));
        }
        let interactive = takes_press(session, instance, kind, disabled)?;
        let pressed = session.trust() == Trust::App && acts(session, instance, key::ON_PRESS)?;
        let slider = matches!(kind, Kind::Slider | Kind::StepSlider);
        let press = if pressed || linked {
            !disabled
        } else {
            interactive && (!slider || acts(session, instance, key::ON_TAP)?)
        };
        let steps = interactive && !disabled && slider;
        let adjusts = !disabled && acts(session, instance, key::ON_ADJUST)?;
        Ok(found
            .with(Allowed::MENU, !disabled && menu.is_some())
            .with(Allowed::PRESS, press)
            .with(Allowed::ADJUST, steps || adjusts)
            .with(Allowed::EDIT, steps))
    }
}
