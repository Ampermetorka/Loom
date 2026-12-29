use loom_compiler::{CompileError, Options, Trust, compile, libraries::Libraries};
use loom_runtime::{
    identity::InstanceId,
    session::{Event, Session},
};
use std::sync::LazyLock;

pub(crate) fn try_page(source: &str) -> Result<Vec<u8>, CompileError> {
    static LIBRARIES: LazyLock<Libraries> = LazyLock::new(Libraries::standard);
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &LIBRARIES,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    Ok(compile(source, &options)?.document.encoded().unwrap())
}

pub(crate) fn compile_page(source: &str) -> Vec<u8> {
    try_page(source).unwrap()
}

pub(crate) fn visible_indices(session: &Session<'_>, parent: usize) -> Vec<u32> {
    let mut rows: Vec<_> = session
        .instances()
        .iter()
        .filter(|i| i.parent == Some(parent as u32))
        .filter_map(|i| i.row_index)
        .collect();
    rows.sort_unstable();
    rows
}

pub(crate) fn realize_all(session: &mut Session<'_>, id: InstanceId, count: u32) {
    let parent = session
        .instances()
        .iter()
        .position(|row| row.identity == id)
        .unwrap();
    let mut built = visible_indices(session, parent);
    for index in 0..count {
        if let Err(at) = built.binary_search(&index) {
            built.insert(at, index);
            session.step(&[Event::RowsWith(id, 0..0, &built)]).unwrap();
        }
    }
    assert_eq!(visible_indices(session, parent), built);
}
