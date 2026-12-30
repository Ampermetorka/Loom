use loom_compiler::{NodeKind, PropKey};
use loom_runtime::model::PropertyValue;

use crate::page::{Page, Place, Refusal, Verdict};

pub(crate) struct Blocked {
    name: &'static str,
    kinds: &'static [NodeKind],
    props: &'static [PropKey],
    reason: &'static str,
}

impl Blocked {
    pub(crate) const fn new(
        name: &'static str,
        kinds: &'static [NodeKind],
        props: &'static [PropKey],
        reason: &'static str,
    ) -> Self {
        Self { name, kinds, props, reason }
    }
}

pub(crate) struct Views {
    pub(crate) audience: &'static str,
    pub(crate) allowed: &'static [&'static str],
    pub(crate) blocked: &'static [Blocked],
}

const MATERIALS: &str = "window, light, dark, ultraDark, hudWindow, titlebar, menu";
const SURFACES: usize = 16;

impl Views {
    pub(crate) fn check(&self, page: &Page) -> Verdict {
        self.views(page)?;
        self.surfaces(page)
    }

    fn views(&self, page: &Page) -> Verdict {
        let always = [NodeKind::Conditional, NodeKind::ForEach, NodeKind::Bind];
        let allowed: Vec<_> = self.allowed.iter().filter_map(|name| NodeKind::named(name)).chain(always).collect();
        for (index, node) in page.nodes() {
            if !allowed.iter().any(|&kind| Page::is(node, kind)) {
                return Err(Refusal::at(Place::Node(index), self.kind_message(node.kind)));
            }
            for (key, _) in page.props(node) {
                if let Some(entry) =
                    self.blocked.iter().find(|entry| entry.props.iter().any(|&prop| prop as u16 == key))
                {
                    return Err(Refusal::at(Place::Node(index), self.blocked_message(entry)));
                }
            }
        }
        Ok(())
    }

    fn blocked_message(&self, entry: &Blocked) -> String {
        format!("{} is one of the unsupported views in {}: {}", entry.name, self.audience, entry.reason)
    }

    fn kind_message(&self, code: u8) -> String {
        if let Some(entry) =
            self.blocked.iter().find(|entry| entry.kinds.iter().any(|&kind| kind as u16 == u16::from(code)))
        {
            return self.blocked_message(entry);
        }
        let kind = NodeKind::ALL.iter().copied().find(|&kind| kind as u16 == u16::from(code));
        let name = self
            .allowed
            .iter()
            .copied()
            .chain(self.blocked.iter().map(|entry| entry.name))
            .find(|name| NodeKind::named(name) == kind && kind.is_some())
            .or(kind.map(NodeKind::name))
            .unwrap_or("unknown");
        format!("{name} is one of the unsupported views in {}; use {}", self.audience, self.allowed.join(", "))
    }

    fn surfaces(&self, page: &Page) -> Verdict {
        let carries = |node| page.prop(node, PropKey::Backdrop).is_some();
        let mut count = 0;
        for (index, node) in page.nodes() {
            if !carries(node) {
                continue;
            }
            for (key, value) in page.props(node) {
                if key != PropKey::Backdrop as u16 {
                    continue;
                }
                let names_material = match value {
                    PropertyValue::Constant(value) => page.record(value).is_some_and(|fields| fields.has("material")),
                    PropertyValue::Expression(expr) => page.builds(expr, "material"),
                    _ => false,
                };
                if !names_material {
                    let reason = format!(
                        "Raw backdrop filters are one of the unsupported views in {}; use .glass(…) or .backdrop(material:) with {MATERIALS}",
                        self.audience
                    );
                    return Err(Refusal::at(Place::Node(index), reason));
                }
            }
            count += 1;
        }
        if count == 0 {
            return Ok(());
        }
        if count > SURFACES {
            return Err(Refusal::page(format!(
                "Glass and material backgrounds are limited to {SURFACES} views per document"
            )));
        }
        let repeated = page.below(&[NodeKind::ForEach, NodeKind::List, NodeKind::Hlist]);
        match page.nodes().find(|&(index, node)| repeated[index] && carries(node)) {
            Some((index, _)) => Err(Refusal::at(
                Place::Node(index),
                "Glass and material backgrounds can't repeat inside for loops or lists; put one behind the whole list",
            )),
            None => Ok(()),
        }
    }
}
