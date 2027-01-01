//! Which views the page paints above the host's native views on Linux and Windows,
//! and whether a press at a point is theirs.

use loom_runtime::{hashing::Set, layout::tree::Kind, page::{Page, Snapshot}, values::Values};

const ABOVE_NATIVES: u16 = 201;
/// The host raises content inside its vertical scroll views.
pub(super) const IN_SCROLLS: u64 = 1;
/// The host keeps later content over media that scrolls.
pub(super) const LIFTS: u64 = 2;

#[derive(Clone, Copy, PartialEq)]
enum Plane {
    Root,
    Scroll(u32),
}

#[derive(Default)]
struct Above {
    raised: bool,
    in_scroll: bool,
}

fn above(page: &Snapshot<'_, '_>, values: &Values<'_>, at: u32) -> Option<Above> {
    let item = page.session.instances().get(at as usize)?;
    let props = item.properties.slice(page.session.properties())?;
    let Some(value) = props.iter().rev().find(|p| p.key == ABOVE_NATIVES).map(|p| p.value) else { return Some(Above::default()) };
    let field = |name| values.lookup(value, name).ok().and_then(|field| values.truth(field).ok());
    Some(match value {
        loom_runtime::model::Value::Record(_) => Above { raised: field("value").unwrap_or(true), in_scroll: field("inScroll").unwrap_or(false) },
        _ => Above { raised: values.truth(value).ok()?, in_scroll: false },
    })
}

fn kind(page: &Snapshot<'_, '_>, at: u32) -> Option<Kind> {
    Kind::from_code(page.session.instances().get(at as usize)?.kind)
}

fn parent(page: &Snapshot<'_, '_>, at: u32) -> Option<u32> {
    page.session.instances().get(at as usize)?.parent
}

/// The plane the ancestors of a view leave it: the root, one vertical scroll view, or none.
fn plane(page: &Snapshot<'_, '_>, at: u32, in_scroll: bool, in_lists: bool) -> Option<Plane> {
    let (mut scroll, mut list, mut horizontal) = (None, false, false);
    let mut next = parent(page, at);
    while let Some(x) = next {
        let kind = kind(page, x)?;
        let pager = || page.layout.element(x as usize).is_some_and(|e| page.layout.layout.tree.is_pager(e));
        if kind == Kind::List {
            if list || scroll.is_some() || !in_lists { return None }
            list = true;
        } else if in_scroll && (kind == Kind::HList || kind == Kind::HScroll && !pager()) {
            if scroll.is_some() || list { return None }
            horizontal = true;
        } else if matches!(kind, Kind::Scroll | Kind::HScroll | Kind::HList) {
            if scroll.is_some() || horizontal || kind != Kind::Scroll { return None }
            scroll = Some(x);
        }
        next = parent(page, x);
    }
    match scroll {
        Some(scroll) => Some(Plane::Scroll(scroll)),
        None => (!list).then_some(Plane::Root),
    }
}

/// The scroll view that content the host marked as lying over media moves with.
fn over_media(page: &Snapshot<'_, '_>, values: &Values<'_>, at: u32) -> Option<Plane> {
    let mut found = None;
    let mut next = parent(page, at);
    while let Some(x) = next {
        let raised = above(page, values, x)?.raised;
        if found.is_none() {
            match kind(page, x)? {
                Kind::HScroll | Kind::HList => return None,
                Kind::Scroll if raised => return None,
                Kind::Scroll => found = Some(x),
                _ => {}
            }
        } else if raised {
            return None;
        }
        next = parent(page, x);
    }
    found.map(Plane::Scroll)
}

fn wanted(page: &Snapshot<'_, '_>, values: &Values<'_>, at: u32, host: u64, marked: &Set<u32>) -> Option<Plane> {
    let own = above(page, values, at)?;
    if !own.raised {
        return if marked.contains(&at) { over_media(page, values, at) } else { None };
    }
    let in_scrolls = host & IN_SCROLLS != 0;
    match plane(page, at, own.in_scroll, in_scrolls && host & LIFTS != 0)? {
        Plane::Root => Some(Plane::Root),
        scroll => in_scrolls.then_some(scroll),
    }
}

pub(super) fn drawn(page: &mut Page<'_>, host: u64) -> Option<Set<u32>> {
    let page = page.snapshot().ok()?;
    let (values, marked) = (page.session.values(), Set::default());
    Some((0..page.session.instances().len() as u32).filter(|&at| wanted(&page, &values, at, host, &marked).is_some()).collect())
}

/// The views a press may belong to: those of the plane of `scroll`, or of the root.
/// With `part`, only views drawn over it and outside it: a native view inside that part
/// already lies under everything else of the part.
pub(super) fn views(page: &mut Page<'_>, scroll: Option<u32>, part: Option<u32>, host: u64, marked: &Set<u32>) -> Option<Set<u32>> {
    let page = page.snapshot().ok()?;
    let values = page.session.values();
    let target = scroll.map_or(Plane::Root, Plane::Scroll);
    let mut found = Set::default();
    for at in 0..page.session.instances().len() as u32 {
        if (above(&page, &values, at)?.raised || marked.contains(&at)) && wanted(&page, &values, at, host, marked) == Some(target) {
            found.insert(at);
        }
    }
    if let Some(part) = part {
        let (mut order, mut own) = (0_u32, None);
        let mut ranks = loom_runtime::hashing::Map::default();
        page.layout.visit_paint_order(|_, at| {
            if at == part { own = Some(order) }
            if found.contains(&at) { ranks.insert(at, order); }
            order += 1;
        });
        found.retain(|&at| {
            !std::iter::successors(Some(at), |&x| parent(&page, x)).any(|x| x == part)
                && ranks.get(&at).copied().unwrap_or(0) > own.unwrap_or(0)
        });
    }
    Some(found)
}
