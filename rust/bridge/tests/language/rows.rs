use crate::page::*;
use loom_compiler::{Document, PropKey, Value};
use loom_runtime::{environment::Environment, model::Trust, session::Event};
use std::ops::Range;

type Shown = (Option<u32>, u32, u8, Option<Value>, Option<u32>, Vec<(u16, Option<Value>, Option<u32>, Option<u32>)>, Vec<Value>);

fn shown(page: &Page) -> Vec<Shown> {
    let (session, values) = (&page.session, page.session.values());
    let instances = session.instances().iter().enumerate();
    instances
        .map(|(at, row)| {
            let properties = row.properties.slice(session.properties()).unwrap().iter();
            let properties = properties.map(|p| (p.key, p.action.is_none().then(|| read(values, p.value)), p.action.map(|id| id.0), p.binding.map(|slot| slot.0)));
            let locals = session.instance_locals(at as u32).unwrap().iter().map(|&value| read(values, value));
            (row.parent, row.node.0, row.kind, row.row_key.map(|key| read(values, key)), row.row_index, properties.collect(), locals.collect())
        })
        .collect()
}

fn open(document: &Document, state: &[(&str, Value)]) -> Page {
    Page::open(document, Trust::App, state, &[], Environment::default())
}

fn build(page: &mut Page, rows: Range<u32>) {
    let list = page.session.instances().iter().find(|row| page.session.lazy_rows(row.identity).is_some()).unwrap().identity;
    page.session.step(&[Event::Rows(list, rows)]).unwrap();
}

fn named(prefix: &str, count: i64) -> Value {
    list((0..count).map(|id| record([("id", id.into()), ("name", format!("{prefix}{id}").as_str().into())])))
}

#[test]
fn rows_built_after_others_left_are_the_same_as_in_a_new_page() {
    let chat = "state items = []
ScrollView { List { for it in items key it.id { HStack { Text(it.name).id(str(it.id)); Text(\"\\(it.id)\") } } } }";
    let branches = "state items = []
ScrollView {
    LazyGrid(columns: 2, spacing: 2) {
        for it in items key it.id {
            if it.header { Text(it.title).id(\"h\") }
            else {
                VStack {
                    Text(it.name)
                    if it.video { Text(it.duration).id(\"v\") }
                    if it.picked { Rect().id(\"p\") }
                }
            }
        }
    }
}";
    let kinds = "state items = []
ScrollView {
    List {
        for it in items key it.id {
            if it.kind == \"a\" { Text(it.name).id(\"a\") }
            else { HStack { Text(it.name); Text(\"b\").id(\"b\") } }
        }
    }
}";
    let nested = "state items = []
ScrollView {
    List {
        for it in items key it.id {
            VStack {
                let label = \"\\(it.name)-\\(it.id)\"
                Text(label)
                HStack { for n in range(3) key n { Text(\"\\(it.id)-\\(n)\") } }
            }
        }
    }
}";
    let pages = "state items = []
state page = 1
ScrollView {
    List {
        for it in items key it.id {
            VStack {
                ScrollView(.horizontal) { Rect().frame(width: 900, height: 20) }
                Pager(selection: $page) { Text(\"a\"); Text(\"b\"); Text(\"c\") }.frame(height: 20)
                ViewThatFits { Text(it.name); Text(\"fallback\") }
                ScrollView(.horizontal) {
                    List(.horizontal, spacing: 0) { for n in range(8) key n { Text(\"\\(it.id)-\\(n)\").frame(width: 40, height: 16) } }
                }.frame(height: 16)
            }
        }
    }
}";
    let entry = |id: i64, is_header: bool, i: i64| {
        let text = |shows: bool, text: String| Value::from(if shows { text.as_str() } else { "" });
        record([
            ("id", id.into()),
            ("header", is_header.into()),
            ("title", text(is_header, format!("H{i}"))),
            ("name", text(!is_header, format!("t{i}"))),
            ("video", (!is_header && i % 2 == 0).into()),
            ("duration", text(!is_header, format!("0:{}", 10 + i))),
            ("picked", (!is_header && i % 3 == 0).into()),
        ])
    };
    let mixed = list((0..30).flat_map(|i| [(i % 7 == 0).then(|| entry(1000 + i, true, i)), Some(entry(i, false, i))]).flatten());
    let kind = |id: i64| if id < 6 { "a" } else { "b" };
    let two = list((0..12).map(|id| record([("id", id.into()), ("kind", kind(id).into()), ("name", format!("n{id}").as_str().into())])));
    for (source, items, windows) in [
        (chat, named("n", 40), [0..8, 8..16, 4..12]),
        (branches, mixed, [0..10, 10..20, 5..15]),
        (kinds, two, [0..4, 6..10, 3..8]),
        (nested, named("r", 16), [0..5, 5..10, 2..7]),
        (pages, named("p", 16), [0..4, 4..8, 2..6]),
    ] {
        let document = compile(source);
        let state = [("items", items)];
        let mut moved = open(&document, &state);
        for window in windows {
            build(&mut moved, 0..0);
            build(&mut moved, window.clone());
            let mut new = open(&document, &state);
            build(&mut new, window.clone());
            assert!(shown(&moved) == shown(&new), "{window:?} {source}");
            let rows: Vec<_> = shown(&moved).iter().filter_map(|row| row.4).collect();
            assert_eq!(rows[0], window.start);
        }
    }
}

#[test]
fn a_row_built_later_follows_the_state_and_its_own_item() {
    let document = compile(
        "state items = []
state selected = -1
state name = \"old\"
state ink = \"accent\"
ScrollView {
    List {
        for it in items key it.id {
            VStack {
                Text(it.name).hidden(selected == it.id).id(str(it.id))
                Text(name)
                TextField($name)
            }.background(ink)
        }
    }
}",
    );
    let state = |selected: i64, name: &str| [("items", named("n", 10)), ("selected", selected.into()), ("name", name.into())];
    let mut page = open(&document, &state(1, "old"));
    let hidden = |page: &Page, id: &str| page.property(page.find(id).unwrap(), PropKey::Hidden).unwrap();
    build(&mut page, 0..4);
    assert_eq!(["0", "1"].map(|id| hidden(&page, id)), [false.into(), true.into()]);
    build(&mut page, 4..8);
    assert!(page.find("1").is_none());
    assert_eq!(["4", "5"].map(|id| hidden(&page, id)), [false.into(), false.into()]);
    page.set("selected", 5);
    page.set("name", "new");
    assert_eq!(["4", "5"].map(|id| hidden(&page, id)), [false.into(), true.into()]);
    assert_eq!(page.texts()[..4], ["n4", "new", "n5", "new"]);
    let mut new = open(&document, &state(5, "new"));
    build(&mut new, 4..8);
    assert!(shown(&page) == shown(&new));
}
