use crate::{
    language::{list, record},
    view::*,
};
use loom_compiler::{PropKey, Value};
use loom_runtime::layout::tree::Kind;

fn texts(view: &View) -> Vec<String> {
    (0..view.session().instances().len()).filter_map(|at| view.property(at, PropKey::Text)).map(|text| text.text()).collect()
}

fn values(view: &View, key: PropKey, kind: Kind) -> Vec<Option<Value>> {
    let instances = view.session().instances();
    (0..instances.len()).filter(|&at| instances[at].kind == kind as u8).map(|at| view.property(at, key)).collect()
}

#[test]
fn a_chosen_item_changes_only_its_own_row_and_rows_built_later_know_it() {
    let source = "component Tile(it, selected = false) {
    ZStack {
        Text(it.name)
        if selected { Rect().id(\"sel\") }
    }
}
state picked = []
state items = []
ScrollView {
    LazyGrid(columns: 4, spacing: 2) {
        for it in items key it.id { Tile(it: it, selected: contains(picked, it.id)) }
    }
}";
    let items = list((0..60).map(|id| record([("id", id.into()), ("name", format!("n{id}").as_str().into())])));
    let mut view = View::new(source, &[("items", items)], CHAT);
    view.build(0..40);
    view.build(10..40);
    let before = view.session().evaluations();
    view.set("picked", list([15]));
    let after = view.session().evaluations();
    assert!(after - before < 15, "{}", after - before);
    view.layout();
    assert_eq!(view.all(Kind::Rect).len(), 1);
    view.build((10..40).chain([45]));
    assert_eq!((texts(&view).len(), texts(&view).last().map(String::as_str)), (31, Some("n45")));
    view.change("picked", list([15, 45]));
    assert_eq!(view.all(Kind::Rect).len(), 2);
    view.change("picked", "15");
    view.change("picked", list::<Value>([]));
    assert_eq!(view.all(Kind::Rect).len(), 0);
}

#[test]
fn a_row_built_after_a_choice_shows_it_in_its_inner_list() {
    let source = "state picked = []
state pressed = nil
state items = []
ScrollView {
    List {
        for it in items key it.id {
            VStack {
                for tag in it.tags {
                    let on = contains(picked, tag)
                    Text(on ? \"on\" : \"off\").opacity(pressed == tag ? 0.5 : 1)
                }
            }
        }
    }
}";
    let items = list((0..4).map(|id| record([("id", id.into()), ("tags", list(["a", "b"]))])));
    let mut view = View::new(source, &[("items", items)], CHAT);
    let shown = |view: &View| -> Vec<_> {
        let opacity = values(view, PropKey::Opacity, Kind::Text).into_iter().map(|value| value.and_then(|value| value.as_double()).unwrap_or(1.));
        texts(view).into_iter().zip(opacity).collect()
    };
    let row = |first: (&str, f64), second: (&str, f64)| vec![(first.0.to_owned(), first.1), (second.0.to_owned(), second.1)];
    view.build([0]);
    assert_eq!(shown(&view), row(("off", 1.), ("off", 1.)));
    view.build([3]);
    view.set("picked", list(["b"]));
    view.change("pressed", "a");
    view.build([1]);
    assert_eq!(shown(&view), row(("off", 0.5), ("on", 1.)));
    view.change("picked", list(["a"]));
    assert_eq!(shown(&view), row(("on", 0.5), ("off", 1.)));
}

#[test]
fn a_row_whose_group_was_no_number_follows_its_new_group() {
    let source = "state selected = \"\"
state rows = []
List { for row in rows key row.id { Rect().hidden(selected == row.group) } }";
    let rows = |group: f64| list([record([("id", 1.into()), ("group", Value::Double(group))])]);
    let mut view = View::new(source, &[], CHAT);
    let hidden = |view: &View| values(view, PropKey::Hidden, Kind::Rect);
    view.change("rows", rows(f64::NAN));
    view.build([0]);
    assert_eq!(hidden(&view), [Some(false.into())]);
    view.build([]);
    assert!(hidden(&view).is_empty());
    view.build([0]);
    assert_eq!(hidden(&view), [Some(false.into())]);
    view.change("rows", rows(7.));
    view.change("selected", Value::Double(7.));
    assert_eq!(hidden(&view), [Some(true.into())]);
}

#[test]
fn details_of_eighty_rows_open_follow_the_state_and_close() {
    let source = "state expanded = false
state unit = \"kg\"
VStack { for i in range(80) { if expanded { Text(str(i) + unit) } } }";
    let mut view = View::new(source, &[], CHAT);
    assert!(texts(&view).is_empty());
    view.change("expanded", true);
    view.change("unit", "g");
    assert_eq!(texts(&view), (0..80).map(|at| format!("{at}g")).collect::<Vec<_>>());
    view.change("expanded", false);
    assert!(texts(&view).is_empty());
}
