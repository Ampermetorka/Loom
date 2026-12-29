use loom_render::planes::{ABOVE, BELOW, COUNT, Planes, Raised};
use loom_runtime::{controls::Point, identity::InstanceId, page::Page};

#[derive(Default)]
pub(super) struct Targets {
    pub bar: Option<InstanceId>,
    pub planes: u32,
    pub children: Vec<Child>,
}

pub(super) struct Child {
    pub id: InstanceId,
    hit: loom_runtime::controls::hit::Hit,
    pub wheel: bool,
    pub blocks: bool,
    pub busy: bool,
}

pub(super) fn targets(page: &mut Page<'_>, point: Point, handler: Option<InstanceId>, missed: &[InstanceId]) -> Option<Targets> {
    let mut result = Targets::default();
    let mut planes = None;
    let mut path = Vec::new();
    let mut seen = 0;
    let mut wheel = true;
    let mut blocked = false;
    result.bar = page.visit_host_targets(point, missed, |session, layout, hit, target, interactive| {
        let blocks = interactive || !target.control.disabled && target.on_drag.is_some();
        if blocks {
            let scrolls = layout.raised_in_scrolls();
            let planes = planes.get_or_insert_with(|| Planes::new(scrolls.iter().map(|(id, _)| id.0).collect(), Raised::default()));
            let plane = planes.of(session, hit.instance, &mut path);
            let mut mask = u32::from(interactive);
            if plane != BELOW { mask |= 1 << BELOW }
            if plane == ABOVE { mask |= 1 << ABOVE }
            if plane >= COUNT && let Some(&(_, index)) = scrolls.get((plane - COUNT) / 2) && index < 32 - COUNT {
                mask |= 1 << (index + COUNT);
            }
            if !target.control.busy { result.planes |= mask & !seen }
            seen |= mask;
        }
        if blocked { return }
        if target.is_media {
            result.children.push(Child { hit, id: target.identity, wheel, blocks, busy: target.control.busy });
            return;
        }
        blocked = blocks;
        if handler == Some(target.identity) {
            wheel = false;
        } else if wheel && target.scroll.is_some() && let Some(e) = layout.element(hit.instance as usize) {
            let tree = &layout.layout.tree;
            let node = tree.n(e);
            let content = tree.content(e);
            wheel = !super::style::scrolls(node.kind as u8, tree.is_pager(e), target.control.disabled,
                node.frame.width, node.frame.height, content.width, content.height);
        }
    }).ok()?;
    Some(result)
}

pub fn window_pointer(
    id: u64, point: Point, child: impl FnOnce(&str) -> Option<u64>,
) -> Option<(u32, bool, Option<(u64, Point)>)> {
    let handle = crate::find::<super::PageHandle>(id)?;
    let mut guard = handle.try_lock().ok()?;
    let live = guard.as_mut()?;
    let page = &mut live.page;
    if live.presented? != page.snapshot().ok()?.revision { return None; }
    let hits = targets(page, point, None, &[])?;
    let nested = if let Some(slot) = hits.children.first().filter(|_| hits.bar.is_none()) {
        if slot.busy { return None; }
        let snapshot = page.snapshot().ok()?;
        let paint = loom_render::page_paint::PagePaint::new(snapshot.session);
        let (_, media) = paint.presented_media(snapshot.layout, snapshot.display)
            .filter_map(Result::ok).find(|(layer, _)| layer.instance == slot.hit.instance)?;
        Some((child(&media.source)?, slot.hit.point))
    } else { None };
    let (look, tip) = page.pointer_look(point).ok()?;
    let changed = look.held || look.changed || !tip.is_empty() || page.hovered_text_action().is_some()
        || page.needs_platform_pointer(point, false).ok()?;
    let cursor = page.cursor_kind_at(point, false).ok()?.unwrap_or(0);
    Some((cursor, changed, nested))
}

#[cfg(test)]
pub(super) fn takes_pointer(id: u64, x: f64, y: f64, part: u32) -> Option<bool> {
    let handle = crate::find::<super::PageHandle>(id)?;
    let mut guard = handle.try_lock().ok()?;
    let hits = targets(&mut guard.as_mut()?.page, Point { x, y }, None, &[])?;
    Some(hits.planes & (1 << part) != 0)
}
