use loom_compiler::{Options, Trust, compile_with_source_map, libraries::Libraries};

pub const NAMES: [&str; 10] = [
    "ChromeLayout",
    "DrawerLayout",
    "FloatingLayout",
    "MagnifyLayout",
    "ModalLayout",
    "MorphLayout",
    "NavigationLayout",
    "SearchLayout",
    "SectionsLayout",
    "SplitLayout",
];

pub fn compile(name: &str, source: &str) -> Result<Vec<u8>, String> {
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: Some(name),
        lints: false,
        pixels: false,
    };
    let compiled = compile_with_source_map(source, &options, None, false);
    let (plan, _) = compiled.map_err(|error| error.to_string())?;
    plan.document.encoded().map_err(|error| error.to_string())
}
