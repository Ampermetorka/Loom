#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    environment::Environment,
    layout::tree::Kind,
    model::{SlotId, Trust},
    session::{Event, Input, Session},
};
use std::sync::{Arc, Mutex};

fn compile_doc(source: &str) -> Vec<u8> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document.encoded().unwrap()
}

fn text_of(session: &Session<'_>, index: usize) -> String {
    let values = session.values();
    session.instances()[index]
        .properties
        .slice(session.properties())
        .unwrap_or_default()
        .iter()
        .rev()
        .find(|p| p.key == 0 && p.action.is_none())
        .map(|p| values.text(p.value).unwrap())
        .unwrap_or_default()
}

fn descendants_of(session: &Session<'_>, root: u32) -> Vec<usize> {
    let mut result = Vec::new();
    let mut stack = vec![root as usize];
    while let Some(current) = stack.pop() {
        let children: Vec<usize> = session
            .instances()
            .iter()
            .enumerate()
            .filter_map(|(i, item)| (item.parent == Some(current as u32)).then_some(i))
            .collect();
        for &child in children.iter().rev() {
            stack.push(child);
        }
        if current != root as usize {
            result.push(current);
        }
    }
    result
}

#[test]
fn initial_tree_evaluates_l10n_once_and_updates_state() {
    let bytes = compile_doc(
        r#"state name = "world"
VStack {
    Text(l10n("hello"))
    Text(name)
}"#,
    );
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = Arc::clone(&calls);
    let env = Environment::default().with_translation_lookup(move |key| {
        log.lock().unwrap().push(key.to_owned());
        Some("Hello".to_owned())
    });
    let mut session = Session::open_with_environment(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[],
        &[],
        env,
    )
    .unwrap();
    assert_eq!(session.instances().len(), 3);
    assert_eq!(calls.lock().unwrap().as_slice(), ["hello"]);
    let children: Vec<usize> = session
        .instances()
        .iter()
        .enumerate()
        .filter_map(|(i, item)| (item.parent == Some(0)).then_some(i))
        .collect();
    let initial_texts: Vec<String> = children.iter().map(|&i| text_of(&session, i)).collect();
    assert_eq!(initial_texts, ["Hello", "world"]);

    session.step(&[Event::Set(SlotId(0), Input::Text("Loom"))]).unwrap();
    let updated_texts: Vec<String> = children.iter().map(|&i| text_of(&session, i)).collect();
    assert_eq!(updated_texts, ["Hello", "Loom"]);
}

#[test]
fn realization_reports_nested_children_in_creation_order() {
    let bytes = compile_doc(
        r#"state rows = ["first"]
ScrollView {
    List {
        for row in rows {
            VStack {
                HStack {
                    Text(row)
                    let label = row + "!"
                    Text(label)
                }
                Text("Last")
            }
        }
    }
}"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let list_index = session
        .instances()
        .iter()
        .position(|item| item.kind == Kind::ForEach as u8)
        .unwrap() as u32;
    let list_id = session.instances()[list_index as usize].identity;
    assert_eq!(session.lazy_rows(list_id).unwrap().0, 1);
    assert!(session.instances().iter().all(|item| item.parent != Some(list_index)));

    session.step(&[Event::Rows(list_id, 0..1)]).unwrap();
    let row_index = session
        .instances()
        .iter()
        .position(|item| item.parent == Some(list_index))
        .unwrap() as u32;
    let descendants = descendants_of(&session, row_index);
    let text_values: Vec<String> = descendants
        .iter()
        .filter(|&&i| session.instances()[i].kind == Kind::Text as u8)
        .map(|&i| text_of(&session, i))
        .collect();
    assert_eq!(text_values, ["first", "first!", "Last"]);
    let kinds: Vec<u8> = descendants.iter().map(|&i| session.instances()[i].kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::VStack as u8,
            Kind::HStack as u8,
            Kind::Text as u8,
            Kind::Bind as u8,
            Kind::Text as u8,
            Kind::Text as u8,
        ]
    );
    let rearranged = session.rearranged().unwrap();
    let total = session.instances().len() as u32;
    assert_eq!(rearranged.lists, [list_id]);
    assert_eq!(rearranged.before, row_index);
    assert_eq!(rearranged.order, [0..row_index, row_index..total]);
    let mut expected = vec![row_index as usize];
    expected.extend_from_slice(&descendants);
    let created: Vec<usize> = (rearranged.before as usize..total as usize).collect();
    assert_eq!(created, expected);
}

#[test]
fn realization_bounds_and_idempotence_keep_created_children() {
    let bytes = compile_doc(
        r#"state rows = ["first"]
ScrollView {
    List {
        for row in rows {
            Text(row)
            Text(l10n("second"))
        }
    }
}"#,
    );
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = Arc::clone(&calls);
    let env = Environment::default().with_translation_lookup(move |key| {
        log.lock().unwrap().push(key.to_owned());
        Some("Second".to_owned())
    });
    let mut session = Session::open_with_environment(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[],
        &[],
        env,
    )
    .unwrap();
    let list_index = session
        .instances()
        .iter()
        .position(|item| item.kind == Kind::ForEach as u8)
        .unwrap() as u32;
    let list_id = session.instances()[list_index as usize].identity;
    assert_eq!(session.lazy_rows(list_id).unwrap().0, 1);
    assert!(session.step(&[Event::Rows(list_id, 1..2)]).is_err());

    session.step(&[Event::Rows(list_id, 0..1)]).unwrap();
    assert_eq!(calls.lock().unwrap().as_slice(), ["second"]);
    let row_index = session
        .instances()
        .iter()
        .position(|item| item.parent == Some(list_index))
        .unwrap() as u32;
    let row_id = session.instances()[row_index as usize].identity;
    let children: Vec<usize> = session
        .instances()
        .iter()
        .enumerate()
        .filter_map(|(i, item)| (item.parent == Some(row_index)).then_some(i))
        .collect();
    let child_ids: Vec<_> = children.iter().map(|&i| session.instances()[i].identity).collect();
    let child_texts: Vec<String> = children.iter().map(|&i| text_of(&session, i)).collect();
    assert_eq!(child_texts, ["first", "Second"]);

    session.step(&[Event::Rows(list_id, 0..1)]).unwrap();
    let same_row = session
        .instances()
        .iter()
        .position(|item| item.parent == Some(list_index))
        .unwrap() as u32;
    assert_eq!(session.instances()[same_row as usize].identity, row_id);
    let same_child_ids: Vec<_> = session
        .instances()
        .iter()
        .filter(|item| item.parent == Some(same_row))
        .map(|item| item.identity)
        .collect();
    assert_eq!(same_child_ids, child_ids);
}

#[test]
fn trusted_conditional_replaces_branch_with_nested_descendants_in_order() {
    let bytes = compile_doc(
        r#"state show = false
state name = "First"
VStack {
    if show {
        VStack {
            HStack {
                Text(name)
                let label = name + "!"
                Text(label)
            }
            Text(l10n("second"))
        }
    } else {
        Text("Before")
    }
}"#,
    );
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = Arc::clone(&calls);
    let env = Environment::default().with_translation_lookup(move |key| {
        log.lock().unwrap().push(key.to_owned());
        Some("Second".to_owned())
    });
    let mut session = Session::open_with_environment(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[],
        &[],
        env,
    )
    .unwrap();
    let conditional = session
        .instances()
        .iter()
        .position(|item| item.parent == Some(0))
        .unwrap() as u32;
    let previous = session
        .instances()
        .iter()
        .position(|item| item.parent == Some(conditional))
        .unwrap();
    let previous_id = session.instances()[previous].identity;
    assert_eq!(text_of(&session, previous), "Before");

    session.step(&[Event::Set(SlotId(0), Input::Bool(true))]).unwrap();
    assert_eq!(calls.lock().unwrap().as_slice(), ["second"]);
    let descendants = descendants_of(&session, conditional);
    let text_values: Vec<String> = descendants
        .iter()
        .filter(|&&i| session.instances()[i].kind == Kind::Text as u8)
        .map(|&i| text_of(&session, i))
        .collect();
    assert_eq!(text_values, ["First", "First!", "Second"]);
    let kinds: Vec<u8> = descendants.iter().map(|&i| session.instances()[i].kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::VStack as u8,
            Kind::HStack as u8,
            Kind::Text as u8,
            Kind::Bind as u8,
            Kind::Text as u8,
            Kind::Text as u8,
        ]
    );
    assert!(session.instances().iter().all(|item| item.identity != previous_id));
}
