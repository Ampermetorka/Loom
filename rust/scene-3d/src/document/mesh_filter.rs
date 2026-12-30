use super::{Record, Value};

const MOST_PATTERNS: usize = 64;
const MOST_CHARACTERS: usize = 200;

pub(crate) struct MeshFilter {
    hide: Vec<String>,
    show: Vec<String>,
}

pub(super) fn matches(pattern: &str, name: &str) -> bool {
    pattern == "*" || pattern == name
        || pattern.strip_suffix(".*").is_some_and(|stem| name.strip_prefix(stem).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')))
}

fn key(name: &str) -> String {
    let lowercase = name.to_lowercase();
    match loom_model_payload::clip_key(&lowercase) {
        std::borrow::Cow::Borrowed(_) => lowercase,
        std::borrow::Cow::Owned(normalized) => normalized,
    }
}

fn kept<'a>(patterns: impl Iterator<Item = &'a str>) -> Vec<String> {
    patterns.filter(|pattern| !pattern.is_empty()).take(MOST_PATTERNS).map(|pattern| loom_runtime::letters::characters(&key(pattern)).take(MOST_CHARACTERS).collect()).collect()
}

impl MeshFilter {
    pub(super) fn read(spec: Record<'_>) -> Option<Self> {
        let patterns = |name| match spec.list(name) {
            Some(list) => kept(list.iter().filter_map(|v| if let Value::String(id) = *v { spec.values.string(id).ok() } else { None })),
            None => kept(spec.text(name).into_iter()),
        };
        let filter = Self { hide: patterns("hide"), show: patterns("show") };
        (!filter.hide.is_empty() || !filter.show.is_empty()).then_some(filter)
    }

    pub(crate) fn hides(&self, name: &str) -> bool {
        let name = key(name);
        let is_in = |patterns: &[String]| patterns.iter().any(|pattern| matches(pattern, &name));
        is_in(&self.hide) && !is_in(&self.show)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_pattern_is_dropped_and_hides_no_mesh_without_a_name() {
        for (hide, show, mesh, hidden) in [
            (&[""][..], &[][..], "", false),
            (&["", "Hood"], &[], "", false),
            (&["", "Hood"], &[], "hood", true),
            (&["*"], &[""], "", true),
            (&["*"], &["", "Hood"], "Hood", false),
            (&["*"], &[], "", true),
            (&[".*"], &[], "", true),
            (&["Hood"], &[], "", false),
        ] {
            let filter = MeshFilter { hide: kept(hide.iter().copied()), show: kept(show.iter().copied()) };
            assert_eq!(filter.hides(mesh), hidden, "hide {hide:?} show {show:?} mesh {mesh:?}");
        }
        assert_eq!(kept(["", "Hood", ""].into_iter()), ["hood"]);
        let many = std::iter::repeat_n("", 64).chain(["Hood"]);
        assert_eq!(kept(many), ["hood"]);
    }

    #[test]
    fn a_mesh_is_hidden_by_its_name_in_either_spelling_of_an_accent() {
        let filter = |hide: &[&str], show: &[&str]| MeshFilter {
            hide: hide.iter().copied().map(key).collect(),
            show: show.iter().copied().map(key).collect(),
        };
        for (hide, show, mesh, hidden) in [
            (&["Capô"][..], &[][..], "Capo\u{302}", true),
            (&["Capo\u{302}"], &[], "Capô", true),
            (&["carrocería.*"], &[], "Carroceri\u{301}a.Puerta", true),
            (&["carroceri\u{301}a.*"], &[], "Carrocería", true),
            (&["*"], &["Capô"], "Capo\u{302}", false),
            (&["한글"], &[], "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}", true),
            (&["Capô"], &[], "Capo", false),
            (&["Capo"], &[], "Capo\u{302}", false),
            (&["capo.*"], &[], "Capo\u{302}.Left", false),
            (&["Hood"], &[], "hood", true),
            (&["hood.*"], &[], "Hood.Left", true),
            (&["hood.*"], &[], "Hoodie", false),
        ] {
            assert_eq!(filter(hide, show).hides(mesh), hidden, "hide {hide:?} show {show:?} mesh {mesh:?}");
        }
    }

    #[test]
    fn a_pattern_keeps_its_first_200_characters() {
        let x = |count: usize| "x".repeat(count);
        let stem = format!("{}.*", "a".repeat(199));
        let whole = format!("{}.*", "a".repeat(198));
        let marks = "e\u{301}".repeat(201);
        for (hide, show, mesh, hidden) in [
            (&[x(201)][..], &[][..], x(200), true),
            (&[x(201)], &[], x(201), false),
            (&[x(200)], &[], x(200), true),
            (&[x(200)], &[], x(201), false),
            (&[stem.clone()], &[], format!("{}.left", "a".repeat(199)), false),
            (&[stem.clone()], &[], format!("{}.", "a".repeat(199)), true),
            (&[whole.clone()], &[], format!("{}.left", "a".repeat(198)), true),
            (&[marks.clone()], &[], "\u{e9}".repeat(200), true),
            (&[marks.clone()], &[], "\u{e9}".repeat(201), false),
            (&["e\u{301}".repeat(200)], &[], "\u{c9}".repeat(200), true),
            (&["*".to_owned()], &[x(201)], x(200), false),
            (&["*".to_owned()], &[x(201)], x(201), true),
            (&["X".repeat(201)], &[], x(200), true),
        ] {
            let filter = MeshFilter { hide: kept(hide.iter().map(String::as_str)), show: kept(show.iter().map(String::as_str)) };
            assert_eq!(filter.hides(&mesh), hidden, "hide {} show {} mesh {}", hide.len(), show.len(), mesh.len());
        }
        assert_eq!(kept([marks.as_str()].into_iter()), ["\u{e9}".repeat(200)]);
    }
}
