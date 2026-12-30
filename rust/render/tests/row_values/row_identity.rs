//! `RowIdentityTests` of the Mac, on the Rust page. The documents and the numbers are theirs.
use crate::page::{Data, NodeKind, Rows};

const DERIVED: &str = r#"
state rows = []
state tapped = nil
ScrollView {
    let shown = filter(rows, r => !r.hidden)
    List(spacing: 0) {
        for row, i in shown key row.key {
            let label = "\(i):\(row.title)"
            VStack(spacing: 0) {
                Text(label).id("label_\(row.key)")
                Text(row.subtitle).id("sub_\(row.key)")
            }.frame(height: 40).fillWidth().id("row_\(row.key)").onTap { tapped = [row.key, i, count(shown)] }
        }
    }
}.fillHeight()
"#;

const TINTED: &str = r#"
state rows = []
state accent = "a"
ScrollView {
    let tint = accent + "!"
    List(spacing: 0) {
        for row in rows key row.key {
            HStack(spacing: 4) {
                Text(row.title).id("title_\(row.key)")
                Text(tint).id("tint_\(row.key)")
            }.frame(height: 40).fillWidth().id("row_\(row.key)")
        }
    }
}.fillHeight()
"#;

const NESTED: &str = r#"
enum Badge { none, label(string) }
func applyTo(value, format: fn) = format(value)
state rows = []
state accent = "a"
ScrollView {
    let suffix = accent + "!"
    let decorate = text => text + suffix
    List(spacing: 0) {
        for row in rows key row.key {
            VStack(spacing: 0) {
                Text(EXPR).id("text_\(row.key)")
            }.fillWidth().id("row_\(row.key)")
        }
    }
}.fillHeight()
"#;

fn record(key: i64, title: &str, hidden: bool) -> Data {
    let tags: Vec<Data> = vec!["a".into(), "b".into()];
    let subtitle = format!("Subtitle {key}");
    Data::record([
        ("key", key.into()),
        ("title", title.into()),
        ("subtitle", subtitle.as_str().into()),
        ("hidden", hidden.into()),
        ("views", (key * 10).into()),
        ("tags", tags.into()),
    ])
}

fn number(row: &Data) -> i64 {
    let Data::Record(fields) = row else { panic!("{row:?}") };
    let Some((_, Data::Int(key))) = fields.iter().find(|(name, _)| name == "key") else { panic!("{row:?}") };
    *key
}

fn titled(key: i64) -> Data {
    record(key, &format!("Title {key}"), false)
}

fn titles(count: i64) -> Vec<Data> {
    (0..count).map(titled).collect()
}

fn page(source: &str, rows: &[Data]) -> Rows {
    let mut page = Rows::new(source);
    page.change([("rows", rows.to_vec().into())]);
    page.lay_out(400., 600.);
    page
}

/// The built rows: the row's number in the list and its texts.
fn shown(page: &Rows) -> Vec<(u32, Vec<String>)> {
    let list = page.list();
    page.built(list).into_iter().map(|index| (index, page.texts(page.row(list, index)))).collect()
}

#[test]
fn unchanged_records_of_a_republished_list_are_not_evaluated_or_marked() {
    let mut rows = titles(200);
    let mut page = page(DERIVED, &rows);
    let list = page.list();
    let built = page.built(list);
    assert!(built.len() > 10);
    let held: Vec<u64> = built.iter().map(|&index| page.name(page.row(list, index))).collect();
    rows[3] = record(3, "Changed", false);
    let evaluations = page.session.evaluations();
    page.change([("rows", rows.into())]);
    assert!(page.session.evaluations() - evaluations <= 12);
    let list = page.list();
    assert_eq!(page.texts(page.row(list, 3))[0], "3:Changed");
    assert_eq!(page.texts(page.row(list, 4))[0], "4:Title 4");
    for (&index, name) in built.iter().zip(held) {
        assert_eq!(page.name(page.row(list, index)), name, "row {index} kept its element");
    }
}

#[test]
fn only_the_changed_row_is_rendered_again() {
    for source in [DERIVED.to_string(), DERIVED.replace("for row, i in shown", "for row, i in rows")] {
        let mut rows = titles(200);
        let mut page = page(&source, &rows);
        assert!(page.built(page.list()).len() > 10);
        rows[150] = record(150, "Offscreen", false);
        page.change([("rows", rows.clone().into())]);
        rows[4] = record(4, "Visible", false);
        page.change([("rows", rows.into())]);
        assert_eq!(page.texts(page.row(page.list(), 4))[0], "4:Visible");
    }
}

#[test]
fn a_changed_outer_local_reevaluates_only_the_expressions_that_read_it() {
    let mut page = page(TINTED, &titles(200));
    let built = page.built(page.list()).len() as u64;
    assert!(built > 10);
    let evaluations = page.session.evaluations();
    page.change([("accent", "b".into())]);
    assert!(page.session.evaluations() - evaluations <= built + 2);
    for (index, texts) in shown(&page) {
        assert_eq!(texts, [format!("Title {index}"), "b!".into()]);
    }
}

#[test]
fn outer_locals_read_only_inside_nested_bodies_update_the_row() {
    type Expected = fn(u32, &str) -> String;
    let cases: [(&str, Expected); 5] = [
        (r#"join(map(row.tags, t => t + suffix), ",")"#, |_, s| format!("a{s},b{s}")),
        ("decorate(row.title)", |key, s| format!("Title {key}{s}")),
        (r#"applyTo(row.title, t => "<" + t + suffix)"#, |key, s| format!("<Title {key}{s}")),
        (r#"match(Badge.label(row.title), Badge.label, name => name + suffix, "none")"#, |key, s| format!("Title {key}{s}")),
        (r#"row.key % 2 == 0 ? "\(row.title)\(suffix)" : "odd\(suffix)""#, |key, s| {
            if key % 2 == 0 { format!("Title {key}{s}") } else { format!("odd{s}") }
        }),
    ];
    for (expression, expected) in cases {
        let mut rows = titles(60);
        let mut page = page(&NESTED.replace("EXPR", expression), &rows);
        assert!(page.built(page.list()).len() > 3, "{expression}");
        let check = |page: &Rows, suffix: &str, fiftieth: &str| {
            for (index, texts) in shown(page) {
                let wanted = expected(index, suffix).replace("Title 50", fiftieth);
                assert_eq!(texts, [wanted], "{expression}, row {index}");
            }
        };
        check(&page, "a!", "Title 50");
        page.change([("accent", "b".into())]);
        check(&page, "b!", "Title 50");
        rows[50] = record(50, "Offscreen", false);
        page.change([("rows", rows.into())]);
        page.change([("accent", "c".into())]);
        check(&page, "c!", "Offscreen");
    }
}

#[test]
fn inserts_deletes_and_moves_keep_keyed_rows_and_update_their_indexes() {
    let mut rows = titles(40);
    let mut kept_page = page(DERIVED, &rows);
    let list = kept_page.list();
    let kept: Vec<(Data, u64)> = kept_page
        .built(list)
        .into_iter()
        .map(|index| (kept_page.key(kept_page.row(list, index)), kept_page.name(kept_page.row(list, index))))
        .collect();

    let moved = rows.remove(10);
    rows.insert(2, moved);
    rows.remove(5);
    rows.insert(0, record(1000, "Title 1000", false));
    let edited = number(&rows[12]);
    rows[12] = record(edited, "Edited", false);
    let hidden = number(&rows[30]);
    rows[30] = record(hidden, &format!("Title {hidden}"), true);
    kept_page.change([("rows", rows.clone().into())]);
    kept_page.lay_out(400., 600.);

    let visible: Vec<Data> = rows.iter().filter(|row| number(row) != hidden).cloned().collect();
    let reference = page(DERIVED, &visible);
    let list = kept_page.list();
    let built = kept_page.built(list);
    assert!(built.len() > 10);
    for index in built {
        let row = kept_page.row(list, index);
        assert_eq!(kept_page.texts(row), reference.texts(reference.row(reference.list(), index)), "row {index}");
        let key = kept_page.key(row);
        if let Some((_, name)) = kept.iter().find(|(held, _)| *held == key) {
            assert_eq!(kept_page.name(row), *name, "row {index} kept its element");
        }
        let at = kept_page.within(row).into_iter().chain([row]).find(|&at| kept_page.has_tap(at)).unwrap();
        kept_page.tap(at);
        assert_eq!(kept_page.read("tapped").items(), [key, i64::from(index).into(), (visible.len() as i64).into()]);
        kept_page.flush();
    }
    assert!(kept_page.all(NodeKind::Text).into_iter().all(|at| !kept_page.text(at).ends_with(&format!(":Title {hidden}"))));
    assert_eq!(kept_page.texts(kept_page.row(kept_page.list(), 0))[0], "0:Title 1000");
}
