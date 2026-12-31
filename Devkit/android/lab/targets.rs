pub fn lab_targets(id: u64, child: impl Fn(&str) -> Option<u64>) -> Option<Vec<(String, [f32; 4], Option<u64>)>> {
    let handle = find::<PageHandle>(id)?;
    let mut guard = handle.try_lock().ok()?;
    let page = &mut guard.as_mut()?.page;
    let snap = page.snapshot().ok()?;
    let mut names = Vec::new();
    for index in 0..snap.session.instances().len() {
        let Some(element) = snap.layout.element(index) else { continue };
        if !snap.layout.layout.tree.is_live(element) || snap.layout.is_hidden(element) {
            continue;
        }
        let name = snap.layout.id(snap.session, element);
        if name.starts_with("tabs.item.")
            && let Some(props) = snap.session.instances()[index].properties.slice(snap.session.properties())
            && let Some(prop) = props.iter().rev().find(|p| p.key == loom_compiler::PropKey::Tooltip as u16)
            && let Ok(title) = snap.session.values().text(prop.value)
            && !title.is_empty()
        {
            names.push((index as u32, format!("tabs.title.{title}"), None));
        }
        if !name.is_empty() {
            names.push((index as u32, name, None));
        }
    }
    let paint = loom_render::page_paint::PagePaint::new(snap.session);
    for (layer, slot) in paint.presented_media(snap.layout, snap.display).flatten() {
        if layer.opacity > 0.
            && let Some(handle) = child(slot.source.as_ref())
        {
            names.push((layer.instance, String::new(), Some(handle)));
        }
    }
    Some(
        names
            .into_iter()
            .filter_map(|(index, name, nested)| {
                let r = page.visible_frame(index, None, Some(0.)).ok()??;
                Some((name, [r.x as f32, r.y as f32, r.width as f32, r.height as f32], nested))
            })
            .collect(),
    )
}

pub fn lab_page_storage() -> std::collections::BTreeMap<&'static str, usize> {
    use std::mem::{size_of, size_of_val};
    let handles: Vec<_> = crate::KEPT.read().unwrap_or_else(|e| e.into_inner()).values()
        .filter_map(|value| value.clone().downcast::<PageHandle>().ok()).collect();
    let guards: Vec<_> = handles.iter().filter_map(|handle| handle.try_lock().ok()).collect();
    let mut documents = std::collections::HashSet::new();
    let (mut pages, mut nodes, mut instances, mut layout, mut display, mut compiled) = (0, 0, 0, 0, 0, 0);
    for live in guards.iter().filter_map(|g| g.as_ref()) {
        let Ok(s) = live.page.snapshot() else { continue };
        pages += 1;
        nodes += s.layout.layout.tree.nodes.len();
        instances += size_of_val(s.session.instances()) + size_of_val(s.session.properties());
        let tree = &s.layout.layout.tree;
        layout += size_of_val(tree.nodes.as_slice()) + size_of_val(tree.boundaries.as_slice())
            + size_of_val(tree.held.as_slice()) + size_of_val(s.access) + size_of::<LivePage>();
        display += size_of_val(s.display.layers.as_slice()) + size_of_val(s.display.ops.as_slice())
            + size_of_val(s.display.picture_labels.as_slice());
        let d = s.session.document();
        if !documents.insert(std::ptr::from_ref(d)) { continue; }
        let program = &d.program;
        compiled += size_of_val(d) + size_of_val(d.slots.as_slice()) + size_of_val(d.functions.as_slice())
            + size_of_val(d.tree.nodes.as_slice()) + size_of_val(d.tree.children.as_slice()) + size_of_val(d.tree.properties.as_slice())
            + size_of_val(d.handlers.as_slice()) + size_of_val(d.sources.as_slice()) + size_of_val(program.expressions.as_slice())
            + size_of_val(program.instructions.as_slice()) + size_of_val(program.literal_keys.as_slice()) + size_of_val(program.actions.as_slice())
            + size_of_val(program.operations.as_slice()) + size_of_val(program.arguments.as_slice()) + size_of_val(program.branches.as_slice());
    }
    std::collections::BTreeMap::from([
        ("handles", handles.len()), ("pages", pages), ("documents", documents.len()), ("nodes", nodes),
        ("instances_bytes", instances), ("layout_bytes", layout), ("display_bytes", display), ("document_bytes", compiled),
    ])
}
