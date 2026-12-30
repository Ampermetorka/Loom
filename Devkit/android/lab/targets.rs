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
                let r = page.visible_frame(index, None, 0.).ok()??;
                Some((name, [r.x as f32, r.y as f32, r.width as f32, r.height as f32], nested))
            })
            .collect(),
    )
}
