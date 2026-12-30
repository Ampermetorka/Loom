use super::known_part::{Part, Parts};
use super::{Codegen, CompileError};
use crate::{Expr, Instr, Node, NodeKind as K, PropKey as P, PropValue, StateSlot, Value};
use std::collections::HashSet;

#[derive(Default)]
struct Dimensions {
    width: bool,
    height: bool,
    aspect: bool,
}

impl Dimensions {
    fn sized(&self) -> bool {
        (self.width && self.height) || (self.aspect && (self.width || self.height))
    }

    fn message(&self) -> &'static str {
        if self.width {
            WIDTH_ONLY
        } else if self.height {
            HEIGHT_ONLY
        } else {
            UNSIZED
        }
    }
}

fn positive(value: &PropValue) -> bool {
    match value {
        PropValue::Expr(_) => true,
        PropValue::Constant(v) => {
            v.as_finite_double().map_or_else(|| v.as_str().is_some_and(|s| !s.is_empty()), |n| n > 0.0)
        }
        _ => false,
    }
}

fn dimensions(node: &Node, parent: Option<K>) -> Dimensions {
    let mut dims = Dimensions::default();
    for prop in &node.props {
        match (&prop.key, &prop.value) {
            (P::Width, v) => dims.width |= positive(v),
            (P::Height, v) => dims.height |= positive(v),
            (P::Aspect, v) => dims.aspect |= positive(v),
            (P::MaxWidth, PropValue::Constant(v)) => dims.width |= v.as_str() == Some("infinity"),
            (P::MaxHeight, PropValue::Constant(v)) => dims.height |= v.as_str() == Some("infinity"),
            (P::Grow, v) => {
                let grows = match v {
                    PropValue::Constant(v) => v.as_finite_double().map_or_else(|| v.is_truthy(), |n| n > 0.0),
                    _ => true,
                };
                dims.width |= grows && parent == Some(K::Hstack);
                dims.height |= grows && parent == Some(K::Vstack);
            }
            _ => {}
        }
    }
    dims
}

fn invisible(node: &Node) -> bool {
    node.props.iter().any(|p| match (&p.key, &p.value) {
        (P::Hidden, PropValue::Constant(v)) => v.is_truthy(),
        (P::Opacity, PropValue::Constant(v)) => v.as_finite_double() == Some(0.0),
        _ => false,
    })
}

fn bundled(name: &str) -> bool {
    name.is_empty() || ["theme:", "icon.", "symbol:"].iter().any(|prefix| name.starts_with(prefix))
}

fn host_name(name: &str) -> bool {
    !bundled(name)
        && (name.contains([':', '/'])
            || name.rsplit_once('.').is_some_and(|(_, ext)| {
                ["png", "jpg", "jpeg", "webp", "gif", "heic", "avif", "bmp"].iter().any(|e| ext.eq_ignore_ascii_case(e))
            }))
}

fn hosted(value: &PropValue, expressions: &[Expr]) -> bool {
    let Some(parts) = Parts::read(value, expressions) else { return false };
    parts.choices(&parts.root).iter().all(|&i| {
        let Part::Record(fields) = parts.get(i) else { return false };
        fields
            .iter()
            .rfind(|(key, _)| *key == "hosted")
            .is_some_and(|&(_, v)| matches!(parts.get(v), Part::Value(Value::Bool(true))))
    })
}

fn host_picture(node: &Node, state: &[StateSlot], expressions: &[Expr]) -> bool {
    let mut source = None;
    let mut host = false;
    for prop in &node.props {
        match prop.key {
            P::HoldsFirst
            | P::Symbol
            | P::Foreground
            | P::Tint
            | P::GreyTint
            | P::Font
            | P::FontSize
            | P::FontWeight
            | P::Checkmark
            | P::FlipsForRightToLeft
            | P::HoverTint
            | P::PressTint
            | P::DisabledTint
            | P::HoverImage
            | P::PressImage => return false,
            P::Image => source = Some(&prop.value),
            P::ContentMode => {
                if let PropValue::Constant(Value::String(mode)) = &prop.value {
                    if mode.starts_with("slice") {
                        return false;
                    }
                    host |= matches!(mode.as_ref(), "fill" | "fit" | "aspect" | "aspectFill" | "stretch" | "center");
                }
            }
            P::Crossfade => host |= hosted(&prop.value, expressions),
            _ => {}
        }
    }
    match source {
        None => false,
        Some(PropValue::Constant(v)) => v.as_str().is_some_and(|s| !bundled(s) && (host || host_name(s))),
        Some(_) if host => true,
        Some(PropValue::Expr(i)) => {
            let mut found = false;
            for op in &expressions[*i as usize].code {
                match op {
                    Instr::Push(Value::String(s)) => {
                        if !s.is_empty() && bundled(s) {
                            return false;
                        }
                        found |= host_name(s);
                    }
                    Instr::Slot(i) => {
                        found |= state.get(*i as usize).and_then(|s| s.initial.as_str()).is_some_and(host_name)
                    }
                    _ => {}
                }
            }
            found
        }
        _ => false,
    }
}

fn backed(children: &[i32], nodes: &[Node]) -> bool {
    let mut stack = children.to_vec();
    while let Some(index) = stack.pop() {
        let child = &nodes[index as usize];
        if invisible(child) {
            continue;
        }
        if child.kind.is_transparent() {
            stack.extend_from_slice(&child.children);
        } else if matches!(
            child.kind,
            K::Rect | K::Circle | K::Spinner | K::RadialProgress | K::InfiniteProgress | K::Media | K::Image
        ) && dimensions(child, Some(K::Zstack)).sized()
        {
            return true;
        }
    }
    false
}

impl Codegen<'_> {
    pub(super) fn warn_at_node_sites(&mut self, found: Vec<(i32, String)>, lint: &'static str) {
        let Some(sites) = &self.view_sites else { return };
        let symbols = &sites.symbols;
        let mut seen = HashSet::new();
        for (index, message) in found {
            let mut site = symbols.node_sites.get(&index);
            let mut call = symbols.node_calls.get(&index).copied();
            let mut component = None;
            while site.is_none_or(|s| s.file.as_deref().is_some_and(|f| f == "prelude" || f.starts_with("prelude/"))) {
                let Some(symbol) = call.and_then(|i| symbols.calls.get(i as usize)) else { break };
                site = Some(&symbol.site);
                call = symbol.parent;
                component = Some(&symbol.name);
            }
            let Some(site) = site else { continue };
            let message = component.map_or_else(|| message.clone(), |name| format!("{name} has {message}"));
            if !seen.insert((site.file.clone(), site.line, site.column, message.clone())) {
                continue;
            }
            let mut warning = CompileError::new(message, site.line, site.column);
            if site.file.as_deref() != self.source_id {
                warning.file = site.file.as_ref().map(|s| s.to_string());
            }
            self.warnings.push(warning.linted(lint));
        }
    }

    pub(super) fn warn_about_unsized_pictures(&mut self, root: i32, state: &[StateSlot]) {
        let mut found = Vec::new();
        let mut pending = vec![(root, None, false, false)];
        while let Some((i, parent, fixed, placeholder)) = pending.pop() {
            let node = &self.nodes[i as usize];
            if invisible(node) {
                continue;
            }
            if node.kind == K::Image {
                if !placeholder && !fixed {
                    let dims = dimensions(node, parent);
                    if !dims.sized() && host_picture(node, state, &self.exprs) {
                        found.push((i, dims.message().to_owned()));
                    }
                }
                continue;
            }
            if node.children.is_empty() {
                continue;
            }
            let (kind, fixed, placeholder) = if node.kind.is_transparent() {
                (parent, fixed, placeholder)
            } else {
                let sized = dimensions(node, parent).sized();
                if node.kind == K::Zstack {
                    (Some(node.kind), sized, sized || backed(&node.children, &self.nodes))
                } else {
                    (Some(node.kind), sized && self.is_one_view(&node.children), false)
                }
            };
            pending.extend(node.children.iter().rev().map(|&child| (child, kind, fixed, placeholder)));
        }
        self.warn_at_node_sites(found, "unsized-picture");
    }
}

const WIDTH_ONLY: &str = "a picture without a height or a placeholder: its height starts at zero and shifts the layout when it arrives. Give it .frame(width: …, height: …), .aspect(…), or .fillHeight() inside a sized container";

const HEIGHT_ONLY: &str = "a picture without a width or a placeholder: its width starts at zero and shifts the layout when it arrives. Give it .frame(width: …, height: …), .aspect(…), or .fillWidth() inside a sized container";

const UNSIZED: &str = "a picture without a size or a placeholder: it starts at zero and flashes or shifts the layout when it arrives. Give it .frame(width: …, height: …), .fillWidth().aspect(…), or a sized ZStack placeholder behind it";
