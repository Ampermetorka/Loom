use super::{Record, Value};

const MOST_PATTERNS: usize = 64;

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

impl MeshFilter {
    pub(super) fn read(spec: Record<'_>) -> Option<Self> {
        let patterns = |name| match spec.list(name) {
            Some(list) => list.iter()
                .filter_map(|v| if let Value::String(id) = *v { spec.values.string(id).ok() } else { None })
                .take(MOST_PATTERNS)
                .map(key)
                .collect(),
            None => spec.text(name).map(key).into_iter().collect::<Vec<_>>(),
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
}
