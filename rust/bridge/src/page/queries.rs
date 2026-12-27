use super::{PageHandle, find, frame::Writer, host, number};
use loom_runtime::{controls::Point, session::Input};

pub(super) fn query(id: u64, request: &[Input<'_>]) -> Option<Vec<u8>> {
    let handle = find::<PageHandle>(id)?;
    let mut guard = handle.try_lock().ok()?;
    let live = guard.as_mut()?;
    let page = &mut live.page;
    let mut w = Writer(Vec::new());
    match *request {
        [Input::Text("native"), Input::List(kinds), ..] => {
            let mut wanted = [false; 256];
            for &kind in kinds {
                let Input::Int(k) = kind else { return None };
                *wanted.get_mut(usize::try_from(k).ok()?)? = true;
            }
            let snapshot = page.snapshot().ok()?;
            let protected = match &request[2..] {
                [] => &[][..],
                [Input::List(nodes)] => *nodes,
                _ => return None,
            };
            let instances = snapshot.session.instances();
            let field = !protected.is_empty() && instances.iter().any(|i| {
                i.kind == loom_runtime::layout::tree::Kind::TextField as u8 &&
                    protected.iter().any(|n| matches!(n, Input::Int(node) if *node == i64::from(i.node.0)))
            });
            let other = instances.iter().any(|i| wanted[usize::from(i.kind)]);
            w.byte(if field { 2 } else { other.into() })?;
        }
        [Input::Text("fieldOrder")] => {
            for item in page.snapshot().ok()?.session.instances() {
                if item.kind == loom_runtime::layout::tree::Kind::TextField as u8 {
                    w.put(&item.identity.0.to_le_bytes())?;
                }
            }
        }
        [Input::Text("field"), Input::Int(instance)] => {
            let at = u32::try_from(instance).ok()?;
            let session = page.snapshot().ok()?.session;
            let item = session.instances().get(at as usize)?;
            if item.kind != loom_runtime::layout::tree::Kind::TextField as u8 {
                return None;
            }
            let locals = session.instance_locals(at)?;
            w.u32(item.node.0)?;
            w.count(locals.len())?;
            for &value in locals {
                w.value(session.values(), value, 0)?;
            }
        }
        [Input::Text("foreground"), x, y] => {
            w.byte(page.foreground_hit(Point { x: number(x)?, y: number(y)? }).ok()?.into())?;
        }
        [Input::Text("dropShield"), x, y, width, height] => {
            let area = loom_runtime::model::Frame { x: number(x)?, y: number(y)?, width: number(width)?, height: number(height)? };
            if let Some(shield) = page.drop_shield(area).ok()? {
                w.byte(shield.kinds.bits())?;
                w.floats(&[shield.area.x, shield.area.y, shield.area.width, shield.area.height])?;
            }
        }
        [Input::Text("namedPin"), Input::Text(name)] => {
            let at = page.named_instance(name)?;
            w.put(&page.snapshot().ok()?.session.instances().get(at as usize)?.identity.0.to_le_bytes())?;
        }
        [Input::Text("pinEntries")] => {
            let session = page.snapshot().ok()?.session;
            let pins = session.instances().iter().enumerate().filter_map(|(at, instance)| {
                let props = instance.properties.slice(session.properties())?;
                let spec = props.iter().rev().find(|p| p.key == 292 && p.action.is_none())?.value;
                (spec != loom_runtime::model::Value::Null).then_some((at as u32, spec))
            }).collect::<Vec<_>>();
            w.count(pins.len())?;
            for (at, spec) in pins {
                let f = page.original_pin_frame(at).ok()?;
                let session = page.snapshot().ok()?.session;
                let instance = session.instances().get(at as usize)?;
                instance.parent?;
                w.put(&instance.identity.0.to_le_bytes())?;
                w.u32(instance.node.0)?;
                w.u32(crate::mac_display::name(session.instances(), at as usize))?;
                w.floats(&[f.x, f.y, f.width, f.height])?;
                w.value(session.values(), spec, 0)?;
            }
        }
        [Input::Text("positionPins"), Input::List(entries)] => {
            let pins = entries.iter().map(|&entry| {
                let Input::List(&[Input::Int(id), shift]) = entry else { return None };
                Some((loom_runtime::identity::InstanceId(id as u64), number(shift)?))
            }).collect::<Option<std::collections::HashMap<_,_>>>()?;
            page.position_pins(pins).ok()?;
            w.byte(1)?;
        }
        [Input::Text("captureMoves"), slot, field, Input::List(keys)] => {
            live.moves.capture(page, slot, field, keys, &mut w)?;
        }
        [Input::Text("presentMoves"), Input::Bool(throughout)] => {
            live.moves.present(page, throughout, &mut w)?;
        }
        [Input::Text("control"), x, y] => {
            let point = Point { x: number(x)?, y: number(y)? };
            w.byte(page.control_hit(point).ok()?.is_some().into())?;
        }
        [Input::Text(kind @ ("tap" | "menu" | "menuText")), x, y] => {
            let point = Point { x: number(x)?, y: number(y)? };
            let hit = match kind {
                "tap" => page.control_hit(point),
                _ => page.context_hit(point, kind == "menuText"),
            }.ok()??;
            let at = hit.instance;
            let frame = page.control_frame(at).ok()?;
            let session = page.snapshot().ok()?.session;
            let item = session.instances().get(at as usize)?;
            let locals = session.instance_locals(at)?;
            w.put(&item.identity.0.to_le_bytes())?;
            w.u32(item.node.0)?;
            w.floats(&[hit.point.x, hit.point.y, frame.x, frame.y, frame.width, frame.height])?;
            w.count(locals.len())?;
            for &value in locals {
                w.value(session.values(), value, 0)?;
            }
            host::append_element(session, at, &mut w.0)?;
        }
        [Input::Text("text"), x, y] => {
            let point = Point { x: number(x)?, y: number(y)? };
            let hit = page.text_hit(point).ok()??;
            let snapshot = page.snapshot().ok()?;
            let item = snapshot.session.instances().get(hit.instance as usize)?;
            w.u32(item.node.0)?;
            w.floats(&[hit.point.x, hit.point.y])?;
        }
        [Input::Text("read")] => {
            use loom_runtime::access::Role;
            for node in page.read_accessibility().ok()? {
                if node.parent.is_some() || node.number.is_some() || node.value.is_some() || node.on.is_some() {
                    return None;
                }
                let role = match node.role {
                    Role::Button => 1,
                    Role::StaticText => 2,
                    _ => return None,
                };
                let item = page.snapshot().ok()?.session.instances().get(node.instance as usize)?;
                w.put(&item.identity.0.to_le_bytes())?;
                w.byte(role)?;
                w.byte(node.enabled.into())?;
                w.string(&node.label)?;
                w.string(&node.help)?;
                let f = page.control_frame(node.instance).ok()?;
                w.floats(&[f.x, f.y, f.width, f.height])?;
            }
        }
        [Input::Text("tooltips"), x, y, width, height, scroll, distance] => {
            let clip = loom_runtime::model::Frame { x: number(x)?, y: number(y)?, width: number(width)?, height: number(height)? };
            let slide = match scroll {
                Input::Null => None,
                Input::Int(index) => Some((u32::try_from(index).ok()?, number(distance)?)),
                _ => return None,
            };
            let regions = page.slid_tooltip_regions(clip, slide).ok()?;
            w.count(regions.len())?;
            for region in regions {
                let f = region.rect;
                w.floats(&[f.x, f.y, f.width, f.height])?;
                w.string(&region.text)?;
            }
        }
        [Input::Text("pinRows"), Input::Int(instance)] => {
            let snapshot = page.snapshot().ok()?;
            let scroll = snapshot.layout.element(usize::try_from(instance).ok()?)?;
            let (list, origin, rows) = snapshot.layout.pin_rows(scroll)?;
            w.floats(&[origin])?;
            w.count(rows.offsets.len())?;
            let end = rows.offsets.len().try_into().ok()?;
            let estimate = rows.resolved_estimate();
            for (&offset, &height) in rows.offsets.iter().zip(&rows.heights) {
                w.floats(&[offset, loom_runtime::layout::rows::known(height, estimate)])?;
            }
            page.with_session(|session| session.with_row_keys(list, 0..end, |values, keys| {
                keys.iter().try_for_each(|&key| w.value(values, key, 0))
            })).ok()??;
        }
        [Input::Text("rows"), Input::Int(instance), slide] => {
            let snapshot = page.snapshot().ok()?;
            let scroll = snapshot.layout.element(usize::try_from(instance).ok()?)?;
            let (node, range) = snapshot.layout.visible_rows(scroll, number(slide)?)?;
            w.u32(node)?;
            w.count(range.start)?;
            w.count(range.end)?;
        }
        [Input::Text("contains"), Input::Text(name), Input::Bool(pending)] => {
            w.byte(page.snapshot().ok()?.session.may_have_element(name, pending).ok()?.into())?;
        }
        [Input::Text("frame"), Input::Text(name)] => {
            let at = page.named_instance(name)?;
            let f = page.control_frame(at).ok()?;
            w.floats(&[f.x, f.y, f.width, f.height])?;
        }
        [Input::Text("style"), Input::Text(name)] => {
            let at = page.named_instance(name)?;
            let snapshot = page.snapshot().ok()?;
            host::append_element(snapshot.session, at, &mut w.0)?;
        }
        [Input::Text("keyframes"), Input::Text(name)] => {
            let at = page.named_instance(name)?;
            let session = page.snapshot().ok()?.session;
            let item = session.instances().get(at as usize)?;
            let props = item.properties.slice(session.properties())?;
            let frames = props.iter().rev().find(|p| p.key == host::KEYFRAMES_KEY)?;
            w.value(session.values(), frames.value, 0)?;
        }
        _ => return None,
    }
    Some(w.0)
}

#[test]
fn context_hits_keep_the_local_point_and_skip_disabled_rows() {
    let id = super::motion_tests::test_page(r#"state hits = 0
VStack(spacing: 0) {
    Rect().frame(width: 80, height: 40).onMenu { hits += 1 }
    Rect().frame(width: 80, height: 40).onMenu { hits += 1 }.disabled(true)
}"#);
    let hit = |y| query(id, &[Input::Text("menu"), Input::Int(202), Input::Int(y)]);
    let bytes = hit(649).unwrap();
    assert_eq!(f64::from_le_bytes(bytes[12..20].try_into().unwrap()), 32.);
    assert_eq!(f64::from_le_bytes(bytes[20..28].try_into().unwrap()), 9.);
    assert!(hit(692).is_none());
    assert!(crate::free(id));
}
