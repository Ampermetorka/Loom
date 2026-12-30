use super::known_part::{Part, Parts};
use super::{Codegen, PRELUDE_BASE, Scope, error};
use crate::syntax::{Location, Modifier};
use crate::{Edit, Fix, Node, NodeKind as K, PropKey as P, PropValue, Value};
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
pub(super) struct TimelinePlace {
    pub(super) node: i32,
    source: Option<(Location, Option<String>)>,
    own: bool,
}

struct Track {
    name: &'static str,
    key: P,
    rest: f64,
    tolerance: f64,
}

const TRACKS: [Track; 6] = [
    Track { name: "opacity", key: P::Opacity, rest: 1., tolerance: 0.02 },
    Track { name: "scale", key: P::Scale, rest: 1., tolerance: 0.02 },
    Track { name: "x", key: P::OffsetX, rest: 0., tolerance: 1. },
    Track { name: "y", key: P::OffsetY, rest: 0., tolerance: 1. },
    Track { name: "rotation", key: P::Rotation, rest: 0., tolerance: 1. },
    Track { name: "blur", key: P::Blur, rest: 0., tolerance: 1. },
];

fn text(n: f64) -> String {
    Value::Double((n * 1000.).round() / 1000.).text()
}

impl Track {
    fn differs(&self, end: f64, own: f64) -> bool {
        let delta = match self.key {
            P::Opacity => end.clamp(0., 1.) - own.clamp(0., 1.),
            P::Rotation => ((end - own + 180.).rem_euclid(360.) - 180.).abs(),
            _ => end - own,
        };
        delta.abs() > self.tolerance
    }

    fn modifier(&self, value: &str) -> String {
        match self.key {
            P::OffsetX | P::OffsetY => format!(".offset({}: {value})", self.name),
            _ => format!(".{}({value})", self.name),
        }
    }

    fn affects(&self, key: P) -> bool {
        match self.key {
            P::OffsetX | P::OffsetY => matches!(key, P::OffsetX | P::OffsetY),
            P::Scale => matches!(key, P::Scale | P::ScaleX | P::ScaleY),
            _ => key == self.key,
        }
    }

    fn message(&self, end: f64, own: f64, conditional: bool) -> String {
        let vanished = self.key == P::Opacity && end <= self.tolerance;
        let seen = if vanished {
            "the view is visible again as soon as they end"
        } else {
            "the view jumps as soon as they end"
        };
        let (name, last, rest) = (self.name, text(end), text(own));
        let fix = if conditional {
            let example = self.modifier(&format!("condition ? {last} : {rest}"));
            format!("Give the view the last value while the keyframes are set, such as {example}")
        } else {
            format!("Add {} to the view (the keyframes play as before)", self.modifier(&last))
        };
        let other = if vanished { String::new() } else { format!(" or end them at {rest}") };
        format!(
            "these keyframes end at {name} {last}, but the view itself has {name} {rest}, so {seen}. {fix}{other} (loom docs specialised)"
        )
    }
}

fn number(part: &Part<'_>) -> Option<f64> {
    match part {
        Part::Value(Value::Bool(_)) => None,
        Part::Value(v) => v.as_finite_double(),
        _ => None,
    }
}

fn last(node: &Node, key: P) -> Option<&PropValue> {
    node.props.iter().rfind(|p| p.key == key).map(|p| &p.value)
}

fn own(node: &Node, key: P, rest: f64) -> Option<f64> {
    match last(node, key) {
        None => Some(rest),
        Some(PropValue::Constant(v)) => v.as_finite_double(),
        _ => None,
    }
}

fn hidden(node: &Node) -> bool {
    match last(node, P::Hidden) {
        None => false,
        Some(PropValue::Constant(v)) => v.is_truthy(),
        Some(_) => true,
    }
}

fn draws_nothing(node: &Node) -> bool {
    matches!(node.kind, K::Spacer | K::Vstack | K::Hstack | K::Zstack | K::Group)
        && node.children.is_empty()
        && !node.props.iter().any(|p| {
            matches!(
                p.key,
                P::Background
                    | P::Gradient
                    | P::Backdrop
                    | P::BorderColor
                    | P::BorderWidth
                    | P::Shader
                    | P::Shadow
                    | P::ShadowStyle
                    | P::Particles
                    | P::Mask
            )
        })
}

impl Codegen<'_> {
    pub(super) fn note_timeline(&mut self, modifiers: &[Modifier], node: i32, scope: &Scope) {
        if !self.performance_checks {
            return;
        }
        let Some(m) = modifiers.iter().rfind(|m| m.name == "keyframes") else { return };
        let file = self.imported_file(scope);
        let own = file.is_none() && scope.component_call().is_none();
        let source = (m.loc.offset < PRELUDE_BASE || file.is_some()).then_some((m.loc, file));
        self.timelines.push(TimelinePlace { node, source, own });
    }

    fn steadily_shown(&self, node: &Node) -> bool {
        if hidden(node) || !own(node, P::Opacity, 1.).is_some_and(|n| n > 0.) {
            return false;
        }
        let Some(track) = last(node, P::Keyframes) else { return true };
        Parts::read(track, &self.exprs).is_some_and(
            |p| matches!(p.get(p.root), Part::Record(fields) if !fields.iter().any(|(name, _)| *name == "opacity")),
        )
    }

    fn timeline_problem(&self, node: &Node) -> Option<(String, Option<String>)> {
        if draws_nothing(node) || hidden(node) || node.props.iter().any(|p| matches!(p.key, P::Scrub | P::Transform)) {
            return None;
        }
        let opacity = own(node, P::Opacity, 1.)?;
        let parts = Parts::read(last(node, P::Keyframes)?, &self.exprs)?;
        let Part::Record(fields) = parts.get(parts.root) else { return None };
        let mut backwards = false;
        for &(name, i) in fields {
            let value = parts.get(i);
            match name {
                "repeat"
                    if !matches!(value, Part::Value(v) if !v.is_truthy())
                        && !number(value).is_some_and(|n| n.round() == n) =>
                {
                    return None;
                }
                "autoreverse" => {
                    let Part::Value(v) = value else { return None };
                    backwards = v.is_truthy();
                }
                "sampled" | "timeline" | "phase" | "offset" | "settle" | "matrix" | "fall" | "copies" | "scaleX"
                | "scaleY" => return None,
                _ => {}
            }
        }
        let mut message = None;
        let mut modifiers = Some(String::new());
        for track in &TRACKS {
            if (opacity <= 0. && track.key != P::Opacity)
                || (track.key == P::Scale && node.props.iter().any(|p| matches!(p.key, P::ScaleX | P::ScaleY)))
            {
                continue;
            }
            let Some((_, frames)) = fields.iter().rfind(|(name, _)| *name == track.name) else { continue };
            let Some(rest) = own(node, track.key, track.rest) else { continue };
            let choices = parts.choices(frames);
            for &choice in choices {
                let Part::List(values) = parts.get(choice) else { continue };
                if values.len() < 2 {
                    continue;
                }
                let value = if backwards { values[0] } else { values[values.len() - 1] };
                let Some(end) = number(parts.get(value)).filter(|end| track.differs(*end, rest)) else { continue };
                message.get_or_insert_with(|| track.message(end, rest, choices.len() > 1));
                if choices.len() == 1 && !node.props.iter().any(|p| track.affects(p.key)) {
                    if let Some(modifiers) = &mut modifiers {
                        modifiers.push_str(&track.modifier(&text(if track.key == P::Opacity {
                            end.clamp(0., 1.)
                        } else {
                            end
                        })));
                    }
                } else {
                    modifiers = None;
                }
                break;
            }
        }
        message.map(|msg| (msg, modifiers))
    }

    pub(super) fn warn_about_timeline_ends(&mut self, root: i32) {
        if self.timelines.is_empty() {
            return;
        }
        let mut found = Vec::new();
        let latest: HashMap<_, _> = self.timelines.iter().enumerate().map(|(i, t)| (t.node, i)).collect();
        for (i, t) in self.timelines.iter().enumerate() {
            if latest[&t.node] != i {
                continue;
            }
            let Some((loc, file)) = &t.source else { continue };
            let Some((message, fix)) = self.timeline_problem(&self.nodes[t.node as usize]) else { continue };
            let mut warning = error(message, Some(*loc));
            warning.file.clone_from(file);
            if t.own
                && let Some(modifiers) = fix
            {
                warning.fix = Some(Box::new(Fix(vec![Edit {
                    offset: loc.offset as usize,
                    old: "keyframes".into(),
                    new: format!("{}.keyframes", &modifiers[1..]),
                }])));
            }
            found.push((t.node, warning));
        }
        if found.is_empty() {
            return;
        }
        let mut shown = HashSet::new();
        let mut pending = vec![root];
        while let Some(i) = pending.pop() {
            let node = &self.nodes[i as usize];
            if shown.insert(i) && self.steadily_shown(node) {
                pending.extend_from_slice(&node.children);
            }
        }
        let mut places = HashMap::new();
        for (node, warning) in found {
            if !shown.contains(&node) {
                continue;
            }
            let key = (warning.file.clone(), warning.line, warning.column);
            if let Some(&first) = places.get(&key) {
                let existing: &mut crate::CompileError = &mut self.warnings[first];
                if existing.fix != warning.fix {
                    existing.fix = None
                }
            } else {
                places.insert(key, self.warnings.len());
                self.warnings.push(warning.linted("timeline-end"));
            }
        }
    }
}
