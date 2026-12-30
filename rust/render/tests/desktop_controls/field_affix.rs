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
    let height = |prefix: &str| {
        let source = format!(
            "state name = \"one two three\"\nVStack {{ TextField(\"Name\", text: $name){prefix}.lineLimit(4).id(\"name\").frame(width: 120) }}"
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
    let (plain, prefixed) = (height(""), height(".prefix(\"https://example.com/\")"));
    assert!(prefixed > plain, "{prefixed} {plain}");
    assert_eq!((prefixed - 12.) % 16., 0.);
}
