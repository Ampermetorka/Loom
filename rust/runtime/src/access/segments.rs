use super::allowed::{Allowed, control};
use super::AccessNode;
use crate::display::Scene;
use crate::layout::page::PageLayout;
use crate::model::Frame;
use crate::session::Session;
use crate::values::Result;

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub title: String,
    pub is_selected: bool,
    pub frame: Option<Frame>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Segments {
    pub allowed: Allowed,
    pub items: Vec<Segment>,
}

pub fn segments(session: &Session<'_>, page: &PageLayout, scene: Option<&Scene>, node: &AccessNode) -> Result<Segments> {
    let Some((titles, _)) = page.segment_titles(node.element) else {
        return Ok(Segments::default());
    };
    let offset = scene.map_or(0., |scene| scene.segment_offset(page, node.element));
    let slots: Vec<_> = page.segment_layout(node.element).map(|layout| layout.slots(offset).collect()).unwrap_or_default();
    let picked = titles.picked();
    let items = titles.labels.iter().enumerate().map(|(index, title)| Segment {
        title: title.clone(),
        is_selected: picked == Some(index),
        frame: slots.get(index).copied(),
    });
    Ok(Segments {
        allowed: control(session, node)?.only(&[Allowed::PRESS, Allowed::MENU, Allowed::REVEAL]),
        items: items.collect(),
    })
}
