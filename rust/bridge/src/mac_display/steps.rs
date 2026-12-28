use super::{Node, Snapshot, Style};
use crate::page::ControlLabels;
use loom_render::{
    list::{Command, Error},
    page_images::PageImages,
    step_fills::{Label, StepFills},
};
use loom_runtime::{
    controls::step_slider,
    model::{Frame, Value},
};

fn rgba(color: u32) -> [f64; 4] {
    color.to_be_bytes().map(|v| f64::from(v) / 255.)
}

pub(super) fn slider(
    page: &Snapshot<'_, '_>,
    cmd: &loom_runtime::display::Command,
    frame: Frame,
    identity: u64,
    labels: &mut ControlLabels<'_>,
    scale: f64,
) -> Option<Vec<Node>> {
    let session = page.session;
    let item = session.instances().get(cmd.instance as usize)?;
    let props = item.properties.slice(session.properties())?;
    let value = |key| {
        props
            .iter()
            .rev()
            .find(|p| p.key == key && p.action.is_none())
            .map_or(Value::Null, |p| p.value)
    };
    let values = session.values();
    let mut options = step_slider::options(values, value(65)).ok()?;
    if options.len() > (loom_render::list::MAX_COMMANDS - 5) / 4 || options.any(|v| !v.is_ok_and(|o| o.image == Value::Null)) {
        return None;
    }
    let index = props
        .iter()
        .rev()
        .find(|p| matches!(p.key, 30 | 37) && p.action.is_none())
        .and_then(|p| values.double(p.value))
        .unwrap_or(0.);
    let mut lines = Vec::new();
    let drawing = StepFills::steps(
        page,
        cmd.element,
        frame,
        value(65),
        value(66),
        value(154),
        index,
        page.display.thumb(item.identity),
        &PageImages::default(),
        &mut |title, size, _| {
            let bounds = labels.measure(title, size, None).ok_or(Error::Index)?;
            let block = lines.len() as u32;
            lines.push((title.to_owned(), size, bounds));
            Ok(Label {
                block,
                width: bounds.width,
                height: bounds.height,
                ascent: 0.,
            })
        },
    )
    .ok()?;
    let list = drawing.list();
    let mut parts = Vec::with_capacity(list.commands.len() + 1);
    for command in list.commands {
        let mut node = Node {
            identity,
            instance: cmd.instance,
            ..Node::default()
        };
        match *command {
            Command::Quad(i) => {
                let q = list.quads.get(i as usize)?;
                node.style = Style {
                    kind: 28,
                    color: rgba(q.color),
                    radii: q.shape.radii.map(f64::from),
                    flags: u32::from(q.border > 0.),
                    ..Style::default()
                };
                node.style.rect(q.shape.frame);
                if q.border > 0. {
                    parts.push(node.clone());
                    node.style.kind = 31;
                    node.style.color = rgba(q.border_color);
                    node.style.args[0] = f64::from(q.border);
                }
            }
            Command::Text(i) => {
                let line = list.text.get(i as usize)?;
                let (text, size, bounds) = lines.get(line.block as usize)?;
                let color = line.tint?;
                node.label = labels.store(text, *size, None, color)?;
                node.identity |= (u64::from(i) + 1) << 40;
                node.name = text.clone();
                node.resource = page.resources;
                node.style.kind = 9;
                node.style.frame = [f64::from(line.x), f64::from(line.baseline), bounds.width.ceil(), bounds.height];
                node.style.color = rgba(color);
                node.style.args = [f64::from(*size), 0., 1., 0., 0., scale];
            }
            _ => return None,
        }
        parts.push(node);
    }
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::super::Presenter;
    use crate::page::{host::tests::hosted_document, motion_tests::test_document};

    #[test]
    fn step_titles_and_markers_draw_as_native_text_and_the_thumb_has_a_border() {
        let id = hosted_document(
            &test_document(
                r#"VStack {
            StepSlider(value: 1, steps: ["One", "Two", "Three"]).frame(width: 260, height: 60)
            StepSlider(value: 0, steps: [["label":"a"], ["label":"b"]], markers: [10, 16]).frame(width: 260, height: 38)
        }"#,
            ),
            4,
        );
        let mut presenter = Presenter::default();
        let tree = crate::page::with_display(id, |s, labels| presenter.collect_frame(s, 2., &mut None, Some(labels)))
            .flatten()
            .unwrap();
        let nodes = || tree.nodes.iter().map(|(_, n)| n);
        assert!(!nodes().any(|n| n.style.kind == 13));
        assert_eq!(nodes().filter(|n| n.style.kind == 31 && n.style.args[0] == 0.5).count(), 2);
        let texts: Vec<_> = nodes().filter(|n| n.style.kind == 9).collect();
        assert_eq!(
            texts.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(),
            ["One", "Two", "Three", "A", "A"]
        );
        for text in texts {
            let mut bytes = [0; 128];
            assert!(nodes().any(|n| n.instance == text.instance && n.style.kind == 31));
            let row = crate::page::element_into(id, text.label, &mut bytes);
            assert_eq!((row.state, row.id, bytes[0]), (crate::DONE, 0, 3));
            assert!(
                bytes[..row.length]
                    .windows(text.name.len())
                    .any(|word| word == text.name.as_bytes())
            );
        }
        assert!(crate::free(id));
    }
}
