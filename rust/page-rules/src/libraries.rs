use std::sync::OnceLock;

use loom_compiler::{Trust, libraries::Libraries};

use crate::page::{Page, Place, Refusal, Verdict};

const WIDGET: [&str; 6] = ["format", "text", "time", "motion", "p2d", "g3d"];

fn widget_functions() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let standard = Libraries::standard();
        standard
            .all()
            .filter(|library| WIDGET.contains(&library.name.as_str()))
            .flat_map(|library| &library.functions)
            .filter(|function| function.access == Trust::Untrusted)
            .map(|function| function.name.clone())
            .collect()
    })
}

pub(crate) fn widget(page: &Page) -> Verdict {
    let allowed = widget_functions();
    let document = &page.document;
    let order: Vec<usize> = if loom_runtime::document::has_async_actions(document) {
        let uses = loom_runtime::document::function_uses(document)
            .ok_or_else(|| Refusal::page("invalid document function references"))?;
        uses.into_iter().map(|(function, _)| function as usize).collect()
    } else {
        (0..document.functions.len()).collect()
    };
    for index in order {
        let Some(&id) = document.functions.get(index) else {
            return Err(Refusal::page("invalid document function references"));
        };
        let name = page.string(id);
        if !allowed.iter().any(|known| loom_strings::equal(known, name)) {
            return Err(Refusal::at(Place::Function(index), format!("unknown function {name}")));
        }
    }
    Ok(())
}
