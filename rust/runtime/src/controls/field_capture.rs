use crate::display::Display;
use crate::layout::tree::Kind;
use crate::model::Value;
use crate::session::{EvaluatedProperty, Session};
use crate::values::{Result, Values};

pub fn empty_host_slot(kind: u8, property: &EvaluatedProperty) -> bool {
    property.action.is_none()
        && matches!(property.value, Value::String(_))
        && matches!(
            (Kind::from_code(kind), property.key),
            (Some(Kind::TextField | Kind::CodeField), 241) | (Some(Kind::Text), 244)
        )
}

pub fn protected_ancestor(session: &Session<'_>, instance: usize) -> bool {
    blocked_ancestor(session, instance, |at| protected_here(session, at))
}

pub fn is_protected_by_its_name_alone(session: &Session<'_>, instance: usize) -> bool {
    let Some(item) = session.instances().get(instance) else { return false };
    let Some(props) = item.properties.slice(session.properties()) else { return false };
    classification(item.kind, props, session.values(), false) == (true, false)
        && !session.is_protected(item.identity)
        && item.parent.is_none_or(|parent| !protected_ancestor(session, parent as usize))
}

fn blocked_ancestor(session: &Session<'_>, instance: usize, blocked: impl Fn(usize) -> bool) -> bool {
    let mut next = Some(instance);
    while let Some(i) = next {
        if blocked(i) { return true }
        next = session.instances()[i].parent.map(|at| at as usize);
    }
    false
}

pub fn classify_properties(entries: impl Iterator<Item = (u16, bool, bool)>) -> (bool, bool) {
    let (mut field, mut text, mut capture) = (false, false, false);
    for (key, active, empty) in entries {
        match key {
            164 => capture = active,
            241 => field = active && !empty,
            244 => text = active && !empty,
            _ => {}
        }
    }
    (field || text, capture)
}

#[inline]
pub fn classification(kind: u8, props: &[EvaluatedProperty], values: Values<'_>, empty_host: bool) -> (bool, bool) {
    classify_properties(props.iter().filter_map(|p| {
        if !matches!(p.key, 164 | 241 | 244) || p.action.is_some() { return None }
        let active = match (p.key, p.value) {
            (164, Value::Bool(enabled)) => enabled,
            (164, value) => values.truth(value).unwrap_or(true),
            (_, Value::Null) => false,
            (_, Value::String(id)) => !values.string(id).is_ok_and(str::is_empty),
            _ => true,
        };
        Some((p.key, active, empty_host && empty_host_slot(kind, p)))
    }))
}

fn protected_here(session: &Session<'_>, i: usize) -> bool {
    let Some(item) = session.instances().get(i) else { return true };
    if session.is_protected(item.identity) { return true }
    let Some(props) = item.properties.slice(session.properties()) else { return true };
    let (secret, capture) = classification(item.kind, props, session.values(), false);
    secret || capture
}

fn withheld_here(session: &Session<'_>, i: usize) -> bool {
    if protected_here(session, i) { return true }
    let Some(props) = session.instances()[i].properties.slice(session.properties()) else { return true };
    props.iter().any(|p| {
        matches!(p.key, 63 | 241 | 244)
            && p.action.is_none()
            && match p.value {
                Value::Bool(enabled) => enabled,
                Value::Null => false,
                Value::String(_) => true,
                value => session.values().truth(value).unwrap_or(true),
            }
    })
}

pub fn withheld(session: &Session<'_>, instance: usize) -> bool {
    blocked_ancestor(session, instance, |at| withheld_here(session, at))
}

pub struct Blanked {
    display: Display,
}

impl Blanked {
    pub fn of(s: &crate::page::Snapshot<'_, '_>) -> std::result::Result<Option<Self>, &'static str> {
        let places: Vec<bool> = (0..s.session.instances().len()).map(|at| withheld(s.session, at)).collect();
        if !places.contains(&true) { return Ok(None) }
        Display::picture(s)
            .and_then(|whole| whole.project(s.layout, None, |at| places.get(at as usize) != Some(&true)))
            .map(|display| Some(Self { display }))
            .ok_or("cannot draw the page without its protected places")
    }

    pub fn over<'s, 'd>(&'s self, s: &crate::page::Snapshot<'s, 'd>) -> crate::page::Snapshot<'s, 'd> {
        crate::page::Snapshot { display: &self.display, tooltip: None, edit_menus: [None, None], effects: &[], ..*s }
    }
}

pub fn protected_page(session: &Session<'_>) -> bool {
    (0..session.instances().len()).any(|i| protected_here(session, i))
}

pub fn secret_page(session: &Session<'_>) -> bool {
    session.instances().iter().any(|item| {
        item.properties.slice(session.properties()).is_some_and(|props| classification(item.kind, props, session.values(), false).0)
    })
}

pub fn protected_group(s: &crate::page::Snapshot<'_, '_>, instance: usize) -> bool {
    blocked_group(s, instance, |at| protected_here(s.session, at))
}

impl crate::page::Snapshot<'_, '_> {
    pub fn allows_picture(&self, instance: Option<usize>, subtree: bool) -> bool {
        let blocked = |at| protected_here(self.session, at)
            || self.layout.element(at).is_none_or(|e| self.layout.covered_for_picture(e, self.display.drawing()));
        match instance {
            None => !(0..self.session.instances().len()).any(blocked),
            Some(at) if subtree => !blocked_group(self, at, blocked),
            Some(at) => !blocked_ancestor(self.session, at, blocked),
        }
    }
}

fn blocked_group(s: &crate::page::Snapshot<'_, '_>, instance: usize, blocked: impl Fn(usize) -> bool) -> bool {
    let Some(root) = s.layout.element(instance) else { return true };
    if blocked_ancestor(s.session, instance, &blocked) { return true }
    let tree = &s.layout.layout.tree;
    let mut pending = Vec::new();
    let mut children = tree.children(root);
    loop {
        let Some((&element, siblings)) = children.split_first() else {
            let Some(rest) = pending.pop() else { return false };
            children = rest;
            continue;
        };
        let Some(at) = s.layout.instance(element) else { return true };
        if blocked(at as usize) { return true }
        children = tree.children(element);
        if children.is_empty() { children = siblings }
        else if !siblings.is_empty() { pending.push(siblings) }
    }
}

pub fn texture_source(s: &crate::page::Snapshot<'_, '_>, consumer: u32, id: &str) -> Option<u32> {
    let source = s.layout.texture_source(consumer, id)?;
    (!protected_group(s, s.layout.instance(source)? as usize)).then_some(source)
}

pub fn uses_host_text(kind: u8, props: &[EvaluatedProperty], values: Values<'_>) -> Result<bool> {
    let key = if Kind::from_code(kind) == Some(Kind::CodeField) {
        241
    } else {
        244
    };
    props
        .iter()
        .rev()
        .find(|p| p.key == key && p.action.is_none())
        .map_or(Ok(false), |p| values.truth(p.value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::StringId;

    fn property(key: u16, value: Value) -> EvaluatedProperty {
        EvaluatedProperty {
            key,
            value,
            action: None,
            binding: None,
        }
    }

    #[test]
    fn only_named_input_and_display_slots_can_use_an_empty_host() {
        for (kind, key) in [
            (Kind::TextField, 241),
            (Kind::CodeField, 241),
            (Kind::Text, 244),
        ] {
            assert!(empty_host_slot(
                kind as u8,
                &property(key, Value::String(StringId(1)))
            ));
            assert!(!empty_host_slot(
                Kind::Media as u8,
                &property(key, Value::String(StringId(1)))
            ));
            assert!(!empty_host_slot(kind as u8, &property(key, Value::Int(1))));
            assert!(!empty_host_slot(
                kind as u8,
                &property(164, Value::Bool(true))
            ));
            assert!(!empty_host_slot(
                kind as u8,
                &property(164, Value::String(StringId(1)))
            ));
        }
    }
}
