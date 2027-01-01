#![forbid(unsafe_code)]

use crate::{LoomBridgeAnswer, bytes};
use loom_shader_program::{Program, Value};
use std::borrow::Cow;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomGlyphMeasure {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    advance: f64,
    ascent: f64,
    descent: f64,
    has_ink: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomGlyphCell {
    source: usize,
    x: usize,
    y: usize,
    rect: [f64; 4],
    uv: [f32; 4],
    size: [f32; 2],
    offset: [f32; 2],
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct LoomGlyphGrid {
    count: usize,
    columns: usize,
    cell_width: usize,
    cell_height: usize,
    width: usize,
    height: usize,
    scale: f64,
}

pub(crate) fn glyph_plan(
    input: &[LoomGlyphMeasure],
    outlines: bool,
    scale: f64,
    output: &mut [LoomGlyphCell],
) -> Option<LoomGlyphGrid> {
    use loom_render::glyph_atlas::{Measurement, Plan};
    let items = input.iter().map(|m| Measurement {
        ink: (m.has_ink != 0).then_some([m.x, m.y, m.width, m.height]),
        advance: m.advance,
        ascent: m.ascent,
        descent: m.descent,
    });
    let plan = Plan::new(scale, outlines, items.enumerate())?;
    for (i, dst) in output.get_mut(..plan.entries.len())?.iter_mut().enumerate() {
        let entry = &plan.entries[i];
        let [x, y] = plan.position(i);
        let cell = plan.atlas_cell(i);
        *dst = LoomGlyphCell {
            source: entry.value,
            x: x + plan.origin[0],
            y: y + plan.origin[1],
            rect: entry.outline.unwrap_or_default(),
            uv: cell.uv,
            size: cell.size,
            offset: cell.offset,
        };
    }
    Some(LoomGlyphGrid {
        count: plan.entries.len(),
        columns: plan.columns,
        cell_width: plan.cell[0],
        cell_height: plan.cell[1],
        width: plan.width(),
        height: plan.height(),
        scale: plan.scale,
    })
}

fn shader_value<'a>(input: loom_runtime::session::Input<'a>) -> Value<'a> {
    use loom_runtime::session::Input;
    match input {
        Input::Null | Input::Rows(_) => Value::Null,
        Input::Bool(b) => Value::Bool(b),
        Input::Int(i) => Value::Int(i),
        Input::Double(d) => Value::Double(d),
        Input::Text(s) => Value::String(s),
        Input::List(items) => Value::List(items.iter().copied().map(shader_value).collect()),
        Input::Record(fields) => {
            Value::Record(fields.iter().map(|&(k, v)| (k, shader_value(v))).collect())
        }
    }
}

fn lower_portable(name: &str, kind: &str, value: loom_runtime::session::Input<'_>) -> Option<String> {
    if !Program::valid_name(name) {
        return None;
    }
    let program = Program::from_value(&shader_value(value)).ok()?;
    (program.kind.name() == kind).then(|| program.metal_source(name).ok())?
}

pub(crate) fn metal_source(build: u64, input: &[u8]) -> LoomBridgeAnswer {
    use loom_compiler::shader;
    use loom_runtime::session::{Input, packet};
    bytes(|| {
        packet::unpacked(input, 2_000_000, |request| {
            let Input::List([Input::Text(file), Input::List(items)]) = request else {
                return None;
            };
            let blocks = items
                .iter()
                .map(|item| match item {
                    Input::List([Input::Int(line), Input::Text(source)]) => {
                        Some(Some((*line, Cow::Borrowed(*source))))
                    }
                    Input::List([Input::Int(line), Input::Text(name), Input::Text(kind), value]) => {
                        Some(lower_portable(name, kind, *value).map(|source| (*line, Cow::Owned(source))))
                    }
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            let blocks = blocks.iter().flatten().map(|(line, source)| (*line, source.as_ref()));
            let text = shader::metal_source(file, blocks)?;
            match build {
                0 => Some(text.into_bytes()),
                1 => {
                    let (tag, mut data) = match shader::build_metal(&text, file) {
                        Ok(bytes) => (1, bytes),
                        Err(reason) => (0, reason.into_bytes()),
                    };
                    data.push(tag);
                    Some(data)
                }
                _ => None,
            }
        })?
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{find, free};

    #[test]
    fn glyph_plan_returns_original_indices_after_skipping_empty_paths() {
        use crate::border::loom_shader_glyph_plan;
        let mut output = [LoomGlyphCell::default(); 2];
        let input = [
            LoomGlyphMeasure::default(),
            LoomGlyphMeasure {
                x: -1.25,
                y: -3.25,
                width: 2.25,
                height: 3.75,
                has_ink: 1,
                ..Default::default()
            },
        ];
        let grid = loom_shader_glyph_plan(input.as_ptr(), 2, true, 2., output.as_mut_ptr(), 2);
        assert_eq!([grid.count, grid.columns], [1, 1]);
        assert_eq!([grid.width, grid.height], [12, 15]);
        let cell = &output[0];
        assert_eq!([cell.source, cell.x, cell.y], [1, 1, 1]);
        assert_eq!(cell.rect, [-2.5, -4.5, 5., 6.5]);
        assert_eq!(cell.uv, [1. / 12., 1. / 15., 10. / 12., 13. / 15.]);
        assert_eq!(cell.size, [5., 6.5]);
        assert_eq!(cell.offset, [0., -1.25]);

        let grid = loom_shader_glyph_plan(input.as_ptr(), 2, false, 1., output.as_mut_ptr(), 2);
        assert_eq!(grid.count, 2);
        assert_eq!([grid.cell_width, grid.cell_height], [5, 7]);
        assert_eq!([output[1].source, output[1].x, output[1].y], [1, 8, 2]);
        let out = output.as_mut_ptr();
        assert_eq!(
            loom_shader_glyph_plan(input.as_ptr(), 2, true, 2., out, 1).count,
            0
        );
        assert_eq!(
            loom_shader_glyph_plan(std::ptr::null(), 2, true, 2., out, 2).count,
            0
        );
        assert_eq!(
            loom_shader_glyph_plan(out.cast(), 2, true, 2., out, 2).count,
            0
        );
    }

    #[test]
    fn metal_source_validates_and_lowers_portable_programs() {
        let text = |s: &str| [&[5], &(s.len() as u32).to_le_bytes()[..], s.as_bytes()].concat();
        let key = |s: &str| [&(s.len() as u32).to_le_bytes()[..], s.as_bytes()].concat();
        let int = |n: i64| [&[3], &n.to_le_bytes()[..]].concat();
        let double = |n: f64| [&[4], &n.to_bits().to_le_bytes()[..]].concat();
        let list = |items: &[Vec<u8>]| {
            [&[6], &(items.len() as u32).to_le_bytes()[..], &items.concat()].concat()
        };
        let record = |fields: &[(&str, Vec<u8>)]| {
            let mut body = Vec::new();
            for (k, v) in fields {
                body.extend(key(k));
                body.extend(v);
            }
            [&[7], &(fields.len() as u32).to_le_bytes()[..], &body].concat()
        };
        let body = list(&[list(&[
            int(3),
            list(&[int(13), int(48), list(&[int(0), double(1.0)])]),
        ])]);
        let func = record(&[("p", int(0)), ("l", list(&[])), ("r", int(48)), ("b", body)]);
        let fill_program = record(&[
            ("v", int(1)),
            ("kind", text("fill")),
            ("g", list(&[])),
            ("gv", list(&[])),
            ("f", list(&[func])),
        ]);
        let library = |blocks: &[Vec<u8>]| {
            let input = [b"LPI1".to_vec(), list(&[text("a.loom"), list(blocks)])].concat();
            let answer = metal_source(0, &input);
            let data = find::<Vec<u8>>(answer.id).unwrap().to_vec();
            assert!(free(answer.id));
            data
        };
        let block = |name: &str, kind: &str, prog: Vec<u8>| {
            list(&[int(3), text(name), text(kind), prog])
        };
        let empty = library(&[]);
        let made = library(&[block("s", "fill", fill_program.clone())]);
        let line = b"#line 3 \"a.loom\"\n";
        assert!(made[empty.len()..].starts_with(line));
        let emitted = str::from_utf8(&made[empty.len() + line.len()..]).unwrap();
        assert!(emitted.starts_with("LOOM_FILL(s)"));
        assert_eq!(library(&[block("a b", "fill", fill_program.clone())]), empty);
        assert_eq!(library(&[block("s", "color", fill_program)]), empty);
        assert_eq!(library(&[block("s", "fill", vec![0])]), empty);
    }

    #[test]
    fn shader_metadata_with_unrepresentable_numbers_falls_back_to_defaults() {
        use loom_compiler::{Options, Trust, compile, libraries::Libraries};
        use loom_runtime::{
            binary::DecodeProfile,
            document::decode,
            model::{Trust as RuntimeTrust, Value as RuntimeValue},
            session::Session,
        };
        let libs = Libraries::standard();
        let options = Options {
            trust: Trust::Untrusted,
            prelude: None,
            libraries: &libs,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        for number in ["99999999999999999999.0", "\"-1e300\"", "\"inf\"", "\"nan\""] {
            let source = format!(
                "meta shaders = [\"tint\": [\"source\": \"s\", \"kind\": \"fill\", \"args\": {number}, \"colors\": [{number}, 2], \"line\": {number}]]\nText(\"a\")"
            );
            let bytes = compile(&source, &options).unwrap().document.encoded().unwrap();
            let doc = decode(&bytes, DecodeProfile::Standard).unwrap();
            let session = Session::open(doc, RuntimeTrust::App).unwrap();
            let values = session.values();
            let field = |record: RuntimeValue, target: &str| {
                let RuntimeValue::Record(id) = record else { return None };
                let (keys, vals) = values.record(id).ok()?;
                keys.iter()
                    .zip(vals)
                    .find_map(|(&k, &v)| (values.string(k).ok()? == target).then_some(v))
            };
            let shaders = field(session.document().meta.unwrap(), "shaders").unwrap();
            let tint = field(shaders, "tint").unwrap();
            assert_eq!(values.text(field(tint, "source").unwrap()).unwrap(), "s", "{number}");
            assert_eq!(values.text(field(tint, "kind").unwrap()).unwrap(), "fill", "{number}");
            assert_eq!(values.integer(field(tint, "args").unwrap()).unwrap_or(0), 0, "{number}");
            let RuntimeValue::List(range) = field(tint, "colors").unwrap() else { panic!() };
            let colors: Vec<i64> = values.list(range).unwrap().iter().map(|&v| values.integer(v).unwrap_or(0)).collect();
            assert_eq!(colors, [0, 2], "{number}");
            assert_eq!(values.integer(field(tint, "line").unwrap()).unwrap_or(1), 1, "{number}");
        }
    }
}
