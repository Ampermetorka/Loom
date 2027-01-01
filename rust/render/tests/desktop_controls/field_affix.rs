use crate::desktop_input::{compiled, square};
use loom_runtime::model::Trust;
use loom_runtime::{
    access::AccessHost,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    page::Page,
    session::{EvaluatedProperty, Session},
};

struct Wrapping;

impl AccessHost for Wrapping {}
impl TextHost for Wrapping {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        let wide = item.text.chars().count() as f64 * 8.;
        let lines = if width.is_finite() {
            (wide / width.max(8.)).ceil().max(1.)
        } else {
            1.
        };
        TextAnswer {
            size: Size {
                width: wide.min(width),
                height: 16. * lines.min(item.line_limit.max(1) as f64),
            },
            reusable: true,
        }
    }

    fn field_prompt(
        &mut self,
        item: TextItem<'_>,
        width: f64,
        _: &Session<'_>,
        _: &[EvaluatedProperty],
    ) -> Option<TextAnswer> {
        Some(self.text(item, width))
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

#[test]
fn a_field_of_several_lines_grows_with_its_prefix() {
    let height = |text: &str, prefix: &str| {
        let source = format!(
            "state name = \"{text}\"\nVStack {{ TextField(\"Name of the bot\", text: $name){prefix}.lineLimit(4).id(\"name\").frame(width: 120) }}"
        );
        let mut page = Page::open_owned(
            &compiled(&source),
            Trust::App,
            &[],
            &[],
            square(300.),
            &mut Wrapping,
        )
        .unwrap();
        let shown = page.snapshot().unwrap();
        let at = shown
            .layout
            .unique_instance(shown.session, "name", None)
            .unwrap()[0]
            .unwrap();
        shown
            .layout
            .shifted_frame(shown.layout.element(at as usize).unwrap())
            .height
    };
    let prefix = ".prefix(\"https://example.com/\")";
    for (text, lines) in [("one two three", 3.), ("one two three four five six", 4.)] {
        let plain = height(text, "");
        let prefixed = height(text, prefix);
        assert!(prefixed > plain, "{text}: {prefixed} {plain}");
        assert_eq!(prefixed, lines * 16. + 12., "{text}");
    }
}

#[test]
fn a_field_is_measured_in_the_area_its_text_is_drawn_in() {
    use loom_runtime::{controls::field_style::FieldHost, page::Surface};
    let label = "x".repeat(24);
    for (content, text_field_inset, hosts_text_fields, height) in [
        (".lineLimit(4)", 8., false, 44.),
        (".lineLimit(4)", 0., false, 44.),
        (".lineLimit(4)", 8., true, 28.),
        (".placeholderLines(4)", 8., false, 44.),
        (".placeholderLines(4)", 0., false, 28.),
        (".placeholderLines(4)", 8., true, 28.),
        (".padding(leading: 9).lineLimit(4)", 8., true, 44.),
    ] {
        let source = format!("state name = \"\"\nVStack {{ TextField(\"{label}\", text: $name){content}.id(\"name\").frame(width: 200) }}");
        let fields = FieldHost { text_field_inset, hosts_text_fields, ..FieldHost::PLAIN };
        let surface = Surface { fields, ..square(300.) };
        let page = Page::open_owned(&compiled(&source), Trust::App, &[], &[], surface, &mut Wrapping).unwrap();
        let shown = page.snapshot().unwrap();
        let at = shown.layout.unique_instance(shown.session, "name", None).unwrap()[0].unwrap();
        let element = shown.layout.element(at as usize).unwrap();
        assert_eq!(shown.layout.shifted_frame(element).height, height, "{content} {text_field_inset} {hosts_text_fields}");
    }
}

#[test]
fn an_empty_field_has_the_room_of_the_hint_it_shows() {
    let hint = "x".repeat(60);
    for (content, height) in [
        (".lineLimit(4)", 60.),
        (".lineLimit(4).placeholderLines(2)", 44.),
        (".lineLimit(2).placeholderLines(3)", 60.),
        (".lineLimit(4).placeholderLines(3).prefix(\"@\")", 28.),
        (".placeholderLines(3).prefix(\"@\")", 28.),
        (".placeholderLines(3).prefix(\"@\").secure()", 60.),
    ] {
        let source = format!("state name = \"\"\nVStack {{ TextField(\"{hint}\", text: $name){content}.id(\"name\").frame(width: 200) }}");
        let page = Page::open_owned(&compiled(&source), Trust::App, &[], &[], square(300.), &mut Wrapping).unwrap();
        let shown = page.snapshot().unwrap();
        let at = shown.layout.unique_instance(shown.session, "name", None).unwrap()[0].unwrap();
        assert_eq!(shown.layout.shifted_frame(shown.layout.element(at as usize).unwrap()).height, height, "{content}");
    }
}
