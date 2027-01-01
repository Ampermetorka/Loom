use loom_render::planes::{ABOVE, BELOW, COUNT, Planes, Raised};
use loom_runtime::{controls::Point, identity::InstanceId, layout::page::PageLayout, page::Page};

#[derive(Default)]
pub(super) struct Targets {
    pub bar: Option<InstanceId>,
    pub planes: u32,
    pub children: Vec<Child>,
}

pub(super) struct Child {
    pub id: InstanceId,
    pub(super) hit: loom_runtime::controls::hit::Hit,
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

pub fn window_finger(id: u64, point: Point, in_scroll: bool) -> Option<loom_runtime::controls::gesture::Reach> {
    let handle = crate::find::<super::PageHandle>(id)?;
    let mut guard = handle.try_lock().ok()?;
    let live = guard.as_mut()?;
    if !point.x.is_finite() || !point.y.is_finite() { return None; }
    live.page.finger_reach(point, in_scroll).ok()
}

pub fn window_scroll(id: u64, point: Point, dy: f64) -> Option<(f64, loom_runtime::model::Frame)> {
    let handle = crate::find::<super::PageHandle>(id)?;
    let mut guard = handle.try_lock().ok()?;
    let live = guard.as_mut()?;
    let page = &mut live.page;
    let targets = page.wheel_targets(point, 0., dy, None).ok()?;
    let [Some(instance), None, None] = targets.targets else { return None };
    if targets.tokens || page.wheel_hit(Some(point), false, false, None).ok()? != Some(instance) { return None; }
    let snapshot = page.snapshot().ok()?;
    if live.presented? != snapshot.revision { return None; }
    let e = snapshot.layout.element(instance as usize)?;
    let tree = &snapshot.layout.layout.tree;
    if tree.n(e).kind != loom_render::Kind::Scroll { return None; }
    let offset = tree.offset(e).y;
    Some((offset, page.scroll_frame(instance, None).ok()??))
}

pub fn window_pointer(
    id: u64, point: Point, scrolls: bool, child: impl Fn(&str) -> Option<(u64, u32)>,
) -> Option<(u32, bool, Option<(u64, Point)>)> {
    let handle = crate::find::<super::PageHandle>(id)?;
    let mut guard = handle.try_lock().ok()?;
    let live = guard.as_mut()?;
    let page = &mut live.page;
    if live.presented? != page.snapshot().ok()?.revision { return None; }
    let hits = targets(page, point, None, &[])?;
    let nested = match hits.bar {
        None => inner_at(page, hits.children, |source, slot, p| {
            let Some((next, part)) = child(source) else { return (!slot.blocks).then_some(None) };
            Some((part == 0 || takes_pointer(next, p.x, p.y, part)?).then_some(next))
        })?.map(|(next, _, p)| (next, p)),
        Some(_) => None,
    };
    let (look, tip) = page.pointer_look(point).ok()?;
    let changed = look.held || look.changed || !tip.is_empty() || page.hovered_text_action().is_some()
        || page.needs_platform_pointer(point, false).ok()? || page.hears_pointer(point)
        || !scrolls && nested.is_none() && live.surface.app_pointer;
    let cursor = page.cursor_kind_at(point, false).ok()?.unwrap_or(0);
    Some((cursor, changed, nested))
}

pub(super) fn inner_at(
    page: &mut Page<'_>, children: Vec<Child>, mut ask: impl FnMut(&str, &Child, Point) -> Option<Option<u64>>,
) -> Option<Option<(u64, Child, Point)>> {
    if children.is_empty() { return Some(None); }
    let snapshot = page.snapshot().ok()?;
    let paint = loom_render::page_paint::PagePaint::new(snapshot.session);
    for slot in children {
        if slot.busy { return None; }
        let (layer, media) = paint.presented_media(snapshot.layout, snapshot.display)
            .filter_map(Result::ok).find(|(layer, _)| layer.instance == slot.hit.instance)?;
        let local = inside(snapshot.layout, layer.element, slot.hit.point);
        if let Some(next) = ask(&media.source, &slot, local)? { return Some(Some((next, slot, local))); }
    }
    Some(None)
}

pub(super) fn inside(layout: &PageLayout, element: u32, at: Point) -> Point {
    let inset = layout.insets(element);
    Point { x: at.x - inset.leading, y: at.y - inset.top }
}

pub(super) fn takes_pointer(id: u64, x: f64, y: f64, part: u32) -> Option<bool> {
    let handle = crate::find::<super::PageHandle>(id)?;
    let mut guard = handle.try_lock().ok()?;
    let hits = targets(&mut guard.as_mut()?.page, Point { x, y }, None, &[])?;
    Some(hits.planes & (1 << part) != 0)
}
