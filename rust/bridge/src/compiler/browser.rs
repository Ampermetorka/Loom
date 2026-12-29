use super::documentation::Output;
use crate::{LoomBridgeAnswer, bytes, find, keep};
use Input::{Int, List, Text};
use loom_runtime::session::{Input, packet};
use std::collections::{BTreeMap, HashSet};

struct Entry {
    index: usize,
    access: i64,
    fields: Vec<String>,
}

fn folded(text: &str) -> String {
    loom_strings::canonical(text).to_lowercase()
}

impl Entry {
    fn read(index: usize, item: Input<'_>) -> Option<Self> {
        let List([Int(access), fields @ ..]) = item else {
            return None;
        };
        let fields = fields
            .iter()
            .map(|input| match input {
                Text(text) => Some(folded(text)),
                _ => None,
            })
            .collect::<Option<_>>()?;
        Some(Self {
            index,
            access: *access,
            fields,
        })
    }
    fn matches(&self, search: &str, trust: i64) -> bool {
        self.access <= trust
            && (search.is_empty() || self.fields.iter().any(|s| s.contains(search)))
    }
}

struct Group {
    category: &'static str,
    title: String,
    library: Option<String>,
    rank: i64,
    rows: Vec<Entry>,
}

impl Group {
    fn section(
        category: &'static str,
        title: &str,
        rows: &[Input<'_>],
        offset: usize,
    ) -> Option<Self> {
        let rows = rows
            .iter()
            .enumerate()
            .map(|(i, r)| Entry::read(i + offset, *r))
            .collect::<Option<_>>()?;
        Some(Self {
            category,
            title: title.to_owned(),
            library: None,
            rank: 0,
            rows,
        })
    }
}

struct Browser {
    groups: Vec<Group>,
    total: usize,
}

impl Browser {
    fn new(input: Input<'_>) -> Option<Self> {
        let List(
            [
                List(language),
                List(points),
                List(libraries),
                List(prelude),
                List(standard),
                List(timers),
                List(views),
                List(modifiers),
            ],
        ) = input
        else {
            return None;
        };
        let mut groups = vec![
            Group::section("all", "Language", language, 0)?,
            Group::section(
                "libraries",
                "Plugin Extension Points",
                points,
                language.len(),
            )?,
        ];
        let mut total = language.len() + points.len();
        for &lib in *libraries {
            let List([Text(name), Int(rank), List(entries)]) = lib else {
                return None;
            };
            let mut sections = BTreeMap::new();
            for &entry in *entries {
                let List([_, _, _, Text(category), ..]) = entry else {
                    return None;
                };
                let key = (*category == *name, *category);
                let group = sections.entry(key).or_insert_with(|| Group {
                    category: "libraries",
                    title: (*category).into(),
                    library: Some((*name).into()),
                    rank: *rank,
                    rows: Vec::new(),
                });
                group.rows.push(Entry::read(total, entry)?);
                total += 1;
            }
            groups.extend(sections.into_values());
        }
        for (filter, title, entries) in [
            ("prelude", "Prelude Components", prelude),
            ("stdlib", "Standard Library", standard),
            ("timers", "Timers", timers),
            ("views", "Views", views),
            ("modifiers", "Modifiers", modifiers),
        ] {
            groups.push(Group::section(filter, title, entries, total)?);
            total += entries.len();
        }
        Some(Self { groups, total })
    }

    fn sections(&self, input: Input<'_>) -> Option<Vec<u8>> {
        let List(
            [
                Int(trust),
                Text(filter),
                Text(query),
                List(imports),
                List(document),
                List(modules),
            ],
        ) = input
        else {
            return None;
        };
        let query = folded(query.trim());
        let imports: HashSet<_> = imports
            .iter()
            .filter_map(|value| match value {
                Text(name) => Some(loom_strings::canonical(name)),
                _ => None,
            })
            .collect();
        let imported = |g: &Group| {
            g.library
                .as_ref()
                .is_some_and(|name| imports.contains(&loom_strings::canonical(name)))
        };
        let mut selected = Vec::new();
        let mut collect = |g: &Group| {
            let access = if g.library.is_some() || g.category == "libraries" {
                *trust
            } else {
                i64::MAX
            };
            let items: Vec<_> = g
                .rows
                .iter()
                .filter(|entry| entry.matches(&query, access))
                .map(|entry| entry.index)
                .collect();
            if !items.is_empty() {
                selected.push((g.title.clone(), g.library.clone(), imported(g), items));
            }
        };
        if *filter == "all" {
            collect(&Group::section(
                "all",
                "This Document",
                document,
                self.total,
            )?);
            collect(&Group::section(
                "all",
                "Imported Modules",
                modules,
                self.total + document.len(),
            )?);
        }
        let mut libraries: Vec<_> = self
            .groups
            .iter()
            .filter(|group| group.library.is_some())
            .collect();
        libraries.sort_by_key(|group| (!imported(group), group.rank, group.library.as_deref()));
        let mut libs = libraries.into_iter();
        for group in &self.groups {
            if *filter != "all" && *filter != group.category {
                continue;
            }
            collect(if group.library.is_some() {
                libs.next()?
            } else {
                group
            });
        }
        let mut out = Output::default();
        out.list(selected, |out, (title, library, imported, items)| {
            out.text(&title);
            out.optional(library.as_deref());
            out.0.push(u8::from(imported));
            out.list(items, Output::count);
        });
        Some(out.0)
    }
}

pub(crate) fn browser(id: u64, input: &[u8]) -> LoomBridgeAnswer {
    if id == 0 {
        keep(|_| 0, || packet::page(input, Browser::new)?)
    } else {
        bytes(|| packet::page(input, |data| find::<Browser>(id)?.sections(data))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_sections(bytes: &[u8]) -> Vec<(String, Option<String>, bool, Vec<usize>)> {
        let mut at = 0;
        let count = |at: &mut usize| {
            let n = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap()) as usize;
            *at += 4;
            n
        };
        let text = |at: &mut usize| {
            let n = count(at);
            let s = std::str::from_utf8(&bytes[*at..*at + n]).unwrap().to_owned();
            *at += n;
            s
        };
        let total = count(&mut at);
        let mut sections = Vec::with_capacity(total);
        for _ in 0..total {
            let title = text(&mut at);
            let library = if bytes[at] == 1 {
                at += 1;
                Some(text(&mut at))
            } else {
                at += 1;
                None
            };
            let imported = bytes[at] != 0;
            at += 1;
            let n = count(&mut at);
            let mut items = Vec::with_capacity(n);
            for _ in 0..n {
                items.push(count(&mut at));
            }
            sections.push((title, library, imported, items));
        }
        sections
    }

    #[test]
    fn refining_library_search_matches_fresh_results() {
        let e0 = [Int(0), Text("group.paint"), Text("sample.group.paint"), Text("sample · group"), Text("Draw a shape")];
        let e1 = [Int(2), Text("privatePaint"), Text("sample.privatePaint"), Text("sample"), Text("Draw a line")];
        let e2 = [Int(0), Text("accent"), Text("sample.accent"), Text("sample"), Text("Café")];
        let e3 = [Int(0), Text("decomposed"), Text("sample.decomposed"), Text("sample"), Text("Cafe\u{301}")];
        let e4 = [Int(0), Text("paint"), Text("tools.paint"), Text("tools"), Text("Draw a circle")];
        let sample_entries = [List(&e0), List(&e1), List(&e2), List(&e3)];
        let tools_entries = [List(&e4)];
        let sample_lib = [Text("sample"), Int(0), List(&sample_entries)];
        let tools_lib = [Text("tools"), Int(1), List(&tools_entries)];
        let libs = [List(&sample_lib), List(&tools_lib)];
        let empty: [Input<'_>; 0] = [];
        let make = || {
            let init = [
                List(&empty),
                List(&empty),
                List(&libs),
                List(&empty),
                List(&empty),
                List(&empty),
                List(&empty),
                List(&empty),
            ];
            Browser::new(List(&init)).unwrap()
        };
        let browser = make();
        let searches = [
            ("d", 2, "tools"),
            (" DR ", 2, "sample"),
            ("dra", 1, "sample"),
            ("draw", 2, "tools"),
            ("draw a line", 2, "tools"),
            ("draw", 2, "tools"),
            ("pa", 2, "tools"),
            ("paint", 2, "sample"),
            ("painter", 2, "tools"),
            ("ca", 2, "tools"),
            ("caf", 2, "sample"),
            ("cafe", 2, "sample"),
            ("cafe\u{301}", 2, "tools"),
            ("", 1, "tools"),
        ];
        for (query, trust, imported) in searches {
            let imports = [Text(imported)];
            let req = [
                Int(trust),
                Text("libraries"),
                Text(query),
                List(&imports),
                List(&empty),
                List(&empty),
            ];
            let reused = browser.sections(List(&req)).unwrap();
            let fresh = make().sections(List(&req)).unwrap();
            assert_eq!(reused, fresh, "{query} {trust} {imported}");
        }
        let imports = [Text("tools")];
        let miss = [
            Int(2),
            Text("libraries"),
            Text("miss"),
            List(&imports),
            List(&empty),
            List(&empty),
        ];
        assert!(decode_sections(&browser.sections(List(&miss)).unwrap()).is_empty());

        let m0 = [Int(0), Text("missing"), Text("tools.missing"), Text("tools"), Text("New entry")];
        let updated_entries = [List(&m0)];
        let updated_lib = [Text("tools"), Int(0), List(&updated_entries)];
        let updated_libs = [List(&updated_lib)];
        let updated_init = [
            List(&empty),
            List(&empty),
            List(&updated_libs),
            List(&empty),
            List(&empty),
            List(&empty),
            List(&empty),
            List(&empty),
        ];
        let updated = Browser::new(List(&updated_init)).unwrap();
        let found_req = [
            Int(2),
            Text("libraries"),
            Text("missing"),
            List(&empty),
            List(&empty),
            List(&empty),
        ];
        let found = decode_sections(&updated.sections(List(&found_req)).unwrap());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "tools");
        assert_eq!(found[0].3, [0]);
    }

    #[test]
    fn library_entries_follow_trust_and_current_library_metadata() {
        let visible = [Int(0), Text("group.publicCall"), Text("sample.group.publicCall"), Text("sample · group"), Text("Public entry")];
        let hidden = [Int(2), Text("group.appCall"), Text("sample.group.appCall"), Text("sample · group"), Text("Application entry")];
        let original_entries = [List(&visible), List(&hidden)];
        let original_lib = [Text("sample"), Int(0), List(&original_entries)];
        let libs = [List(&original_lib)];
        let empty: [Input<'_>; 0] = [];
        let init = [
            List(&empty),
            List(&empty),
            List(&libs),
            List(&empty),
            List(&empty),
            List(&empty),
            List(&empty),
            List(&empty),
        ];
        let browser = Browser::new(List(&init)).unwrap();
        let imports = [Text("sample")];

        let app_req = [Int(2), Text("libraries"), Text(""), List(&imports), List(&empty), List(&empty)];
        let app_sections = decode_sections(&browser.sections(List(&app_req)).unwrap());
        assert_eq!(app_sections.len(), 1);
        assert_eq!(app_sections[0].0, "sample · group");
        assert!(app_sections[0].2);
        assert_eq!(app_sections[0].3, [0, 1]);

        let user_req = [Int(1), Text("libraries"), Text(" PUBLIC ENTRY "), List(&imports), List(&empty), List(&empty)];
        let user_sections = decode_sections(&browser.sections(List(&user_req)).unwrap());
        assert_eq!(user_sections.len(), 1);
        assert_eq!(user_sections[0].3, [0]);

        let denied_req = [Int(1), Text("libraries"), Text("application entry"), List(&imports), List(&empty), List(&empty)];
        assert!(decode_sections(&browser.sections(List(&denied_req)).unwrap()).is_empty());

        let direct = [Int(0), Text("next"), Text("sample.next"), Text("sample"), Text("New direct entry")];
        let replacement_entries = [List(&direct)];
        let replacement_lib = [Text("sample"), Int(0), List(&replacement_entries)];
        let replacement_libs = [List(&replacement_lib)];
        let replacement_init = [
            List(&empty),
            List(&empty),
            List(&replacement_libs),
            List(&empty),
            List(&empty),
            List(&empty),
            List(&empty),
            List(&empty),
        ];
        let updated = Browser::new(List(&replacement_init)).unwrap();
        let updated_sections = decode_sections(&updated.sections(List(&app_req)).unwrap());
        assert_eq!(updated_sections.len(), 1);
        assert_eq!(updated_sections[0].0, "sample");
        assert_eq!(updated_sections[0].3, [0]);
    }
}
