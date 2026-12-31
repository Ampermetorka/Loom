use super::*;
use loom_runtime::controls::focus::field_id;
use loom_runtime::layout::{request::{Aim, ScrollRequest}, tree::Kind as Node};

enum RowKey {
    Text(String),
    Int(i64),
}

#[derive(Default)]
pub(super) struct Carried {
    row: Option<(RowKey, f64)>,
    offset: f64,
    scrolls: Vec<(String, Node, f64)>,
    field: Option<(String, Option<[usize; 2]>)>,
}

impl Carried {
    pub(super) fn of(live: &mut LivePage) -> Option<Self> {
        let page = &mut live.page;
        let mut found = Self::default();
        let first = page.scroll_instance(None);
        let held = first.and_then(|at| {
            let layout = page.snapshot().ok()?.layout;
            layout.held_row_in_view(layout.element(at as usize)?, 0.)
        });
        if let Some((list, index, y)) = held && let Ok(index) = u32::try_from(index) {
            let key = page.with_session(|session| session.with_row_keys(list, index..index + 1, |values, keys| match *keys.first()? {
                Value::String(text) => Some(RowKey::Text(values.string(text).ok()?.to_owned())),
                Value::Int(n) => Some(RowKey::Int(n)),
                _ => None,
            })).ok().flatten();
            found.row = key.map(|key| (key, y));
        }
        let secret = page.types_secret();
        let field = page.focused_identity();
        let loom_runtime::page::Snapshot { session, layout, .. } = page.snapshot().ok()?;
        let tree = &layout.layout.tree;
        for at in 0..session.instances().len() {
            let Some(e) = layout.element(at).filter(|&e| tree.is_live(e)) else { continue };
            let kind = tree.n(e).kind;
            if !matches!(kind, Node::Scroll | Node::HScroll) || tree.is_pager(e) || layout.is_hidden(e) { continue }
            let offset = tree.offset(e);
            if Some(at as u32) == first { found.offset = offset.y; continue }
            let Some(name) = field_id(session, at as u32).ok()?.filter(|name| page.named_instance(name) == Some(at as u32)) else { continue };
            let from_start = if kind == Node::Scroll { offset.y } else { layout.from_leading(e, offset.x) };
            if from_start != 0. { found.scrolls.push((name.to_owned(), kind, from_start)); }
        }
        if let Some(at) = field.and_then(|field| layout.mounted_instance(field)) && let Some(name) = field_id(session, at).ok()? {
            let edit = page.field_edit().filter(|_| !secret).map(|edit| edit.selection());
            found.field = Some((name.to_owned(), edit.map(|range| [range.start, range.end])));
        }
        Some(found)
    }

    pub(super) fn place(self, live: &mut LivePage, surface: Surface) {
        if let Some((name, selection)) = self.field {
            interaction::reopen(live, &name, selection, surface);
        }
        let page = &mut live.page;
        for (name, kind, offset) in self.scrolls {
            let fits = page.named_instance(&name).is_some_and(|at| page.snapshot().is_ok_and(|shown| {
                shown.layout.element(at as usize).is_some_and(|e| shown.layout.layout.tree.n(e).kind == kind)
            }));
            if fits { page.request_scroll(ScrollRequest { id: name, aim: Aim::Offset(offset), animated: false, duration: None }); }
        }
        let Some(first) = page.scroll_instance(None) else { return };
        if let Some((key, y)) = &self.row {
            let key = match key { RowKey::Text(text) => Input::Text(text), RowKey::Int(n) => Input::Int(*n) };
            let _ = page.hold_row(Some(first), Some(key), *y, true);
            return;
        }
        let target = page.snapshot().ok().and_then(|shown| {
            let e = shown.layout.element(first as usize)?;
            Some((shown.layout.identity(e), self.offset - shown.layout.layout.tree.offset(e).y))
        });
        if let Some((id, step)) = target.filter(|&(_, step)| step != 0.) { page.scroll_by_key(id, step, false); }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::{motion_tests::{packet, test_document}, open}, *};

    fn page(live: u64) -> impl FnOnce(&mut dyn FnMut(&mut LivePage)) {
        move |work| {
            let handle = find::<PageHandle>(live).unwrap();
            work(handle.lock().unwrap().as_mut().unwrap());
        }
    }

    #[test]
    fn a_page_opened_in_place_of_another_shows_the_same_place_and_field_at_once() {
        let source = |extra: &str| test_document(&format!(r#"
            state draft = "hello there"
            VStack {{
                {extra}
                TextField("", text: $draft).id("draft").frame(width: 200, height: 24)
                ScrollView(.horizontal) {{ Rect().frame(width: 2000, height: 20) }}.id("strip").frame(width: 200, height: 20)
                ScrollView {{ VStack {{ for n in range(0, 100) key n {{ Rect().frame(width: 200, height: 40) }} }} }}.id("feed").frame(width: 200, height: 200)
            }}"#));
        let shown = |live: &mut LivePage| {
            let selection = live.page.field_edit().map(|edit| edit.selection());
            let place = |name: &str| {
                let at = live.page.named_instance(name).unwrap() as usize;
                let layout = live.page.snapshot().unwrap().layout;
                let offset = layout.layout.tree.offset(layout.element(at).unwrap());
                [offset.x, offset.y]
            };
            (selection, place("strip"), place("feed"))
        };
        let old = open(Some(&source("")), 2, Some(&packet(None, None))).id;
        let mut before = None;
        page(old)(&mut |live| {
            interaction::reopen(live, "draft", Some([2, 7]), live.surface);
            for (id, to) in [("strip", 300.), ("feed", 810.)] {
                live.page.request_scroll(ScrollRequest { id: id.into(), aim: Aim::Offset(to), animated: false, duration: None });
            }
            perform(live, live.surface, &[], &[], Output::Advance).unwrap();
            before = Some(shown(live));
        });
        assert_eq!(before, Some((Some(2..7), [300., 0.], [0., 810.])));
        let next = open(Some(&source("Rect().frame(width: 200, height: 10)")), 2, Some(&packet(None, None))).id;
        page(next)(&mut |live| {
            let mut carried = None;
            page(old)(&mut |old| carried = Carried::of(old));
            carried.unwrap().place(live, live.surface);
            perform(live, live.surface, &[], &[], Output::Advance).unwrap();
            assert_eq!(Some(shown(live)), before);
        });
        assert!(crate::free(old) && crate::free(next));
    }
}
