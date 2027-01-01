#![forbid(unsafe_code)]

use loom_compiler::{
    NodeKind, Options, PropKey, Trust, compile,
    documentation::catalog,
    language::entries::Entry,
    libraries::Libraries,
};

#[test]
fn kinds_and_properties_have_the_names_of_the_language() {
    assert_eq!(NodeKind::named("Physics"), Some(NodeKind::Zstack));
    assert_eq!(NodeKind::named("LazyVGrid"), Some(NodeKind::List));
    assert_eq!(NodeKind::named("Pager"), Some(NodeKind::Hscroll));
    assert_eq!(NodeKind::named("Media"), Some(NodeKind::Media));
    assert_eq!(NodeKind::named("Text\0x"), None);
    assert_eq!(PropKey::aliases().len(), 24);
    for &(alias, key) in PropKey::aliases() {
        assert_eq!(PropKey::named(alias), Some(key), "{alias}");
    }
    let hidden = [
        PropKey::MenuPoint,
        PropKey::TapPoint,
        PropKey::HoverPoint,
        PropKey::DragButton,
        PropKey::RowHeight,
        PropKey::ChangeOf,
        PropKey::OnChangeOf,
        PropKey::GreyTint,
        PropKey::SecretFormat,
        PropKey::ScrollBinding,
        PropKey::GeometryBinding,
    ];
    for key in PropKey::ALL.iter().copied().filter(|&key| (key as u16) < 1024) {
        assert_eq!(PropKey::named(key.name()), (!hidden.contains(&key)).then_some(key), "{key:?}");
    }
}

#[test]
fn smooth_fonts_modifier_resolves_and_compiles() {
    assert_eq!(PropKey::named("smoothFonts"), Some(PropKey::SmoothFonts));
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    for source in [r#"Text("a").smoothFonts()"#, r#"Text("a").smoothFonts(true)"#] {
        let document = compile(source, &options).unwrap().document;
        let keys: Vec<_> = document.nodes.iter().flat_map(|node| &node.props).map(|prop| prop.key).collect();
        assert!(keys.contains(&PropKey::SmoothFonts), "{source}: {keys:?}");
    }
}

#[test]
fn no_documented_modifier_label_sets_another_property() {
    let entries: Vec<_> = catalog::with(|raw| raw.iter().map(Entry::bundled).collect());
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let mut checked = 0usize;
    for entry in entries.iter().filter(|entry| entry.kind == "modifier" && !entry.name.starts_with("on")) {
        let Some(label) = entry.parameters.first().map(|parameter| parameter.name.as_str()) else {
            continue;
        };
        let Some(own) = PropKey::named(&entry.name) else {
            continue;
        };
        let source = format!(r#"Text("a").{}({label}: 3)"#, entry.name);
        let Ok(compiled) = compile(&source, &options) else {
            continue;
        };
        checked += 1;
        let keys: Vec<_> = compiled
            .document
            .nodes
            .iter()
            .flat_map(|node| &node.props)
            .map(|prop| prop.key)
            .filter(|&key| key != PropKey::Text)
            .collect();
        assert!(
            keys.contains(&own) || !keys.iter().any(|&key| Some(key) == PropKey::named(label)),
            ".{}({label}:) sets {keys:?}",
            entry.name
        );
    }
    assert!(checked > 0);
}
