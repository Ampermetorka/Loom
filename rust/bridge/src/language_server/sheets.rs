use super::scenario;
use loom_compiler::{Record, Value, json, language::Fields};
#[cfg(feature = "language-server")]
use loom_tools::preview as expansion;
#[cfg(not(feature = "language-server"))]
#[path = "../../../tools/src/preview/expansion.rs"]
#[allow(dead_code)]
mod expansion;
#[cfg(not(feature = "language-server"))]
use crate::code_editor::swift;

fn candidates(request: &Value) -> Result<Value, String> {
    let variants = request
        .field("variants")
        .as_list()
        .ok_or("missing variants")?;
    let skins = request
        .field("skins")
        .as_list()
        .ok_or("missing skins")?
        .iter()
        .map(|skin| skin.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()
        .ok_or("invalid skin")?;
    let scenarios = request
        .contains("scenarios")
        .then(|| {
            let mut record = Record::empty();
            record.set("scenarios", request.field("scenarios").clone());
            scenario::Scenarios::from_value(Value::Record(record))
        })
        .transpose()?;
    let tiles = expansion::expanded(variants, "", scenarios.as_ref(), &skins, |_, _| {
        Ok(String::new())
    })?;
    Ok(Value::list(
        tiles
            .into_iter()
            .map(|(index, tile)| {
                let mut result = Record::empty();
                result.set("row", Value::Int(index as i64));
                result.set("label", Value::string(&tile.label));
                result.set("skin", Value::string(&tile.skin));
                result.set(
                    "theme",
                    Value::string(tile.scenario.theme.as_deref().unwrap_or_default()),
                );
                result.set("scale", Value::Double(tile.scale));
                if let Some(width) = tile.scenario.width {
                    result.set("width", Value::Double(width));
                }
                if let Some(height) = tile.scenario.height {
                    result.set("height", Value::Double(height));
                }
                Value::Record(result)
            })
            .collect(),
    ))
}

fn rect_value(rect: loom_code_editor::preview::Rect) -> Value {
    Value::list(vec![
        Value::Double(rect.x),
        Value::Double(rect.y),
        Value::Double(rect.width),
        Value::Double(rect.height),
    ])
}

fn tile_pairs(request: &Value) -> Result<Vec<(i64, i64)>, String> {
    request
        .field("tiles")
        .as_list()
        .ok_or("missing tiles")?
        .iter()
        .map(|entry| {
            let pair = entry.as_list().ok_or("invalid tile")?;
            if pair.len() != 2 {
                return Err("invalid tile".into());
            }
            let w = pair[0].as_int().ok_or("invalid tile width")?;
            let h = pair[1].as_int().ok_or("invalid tile height")?;
            Ok((w, h))
        })
        .collect()
}

fn layout(request: &Value) -> Result<Value, String> {
    use loom_code_editor::sheet::{SheetCell, SheetGrid};
    let mut cells: Vec<SheetCell> = tile_pairs(request)?
        .into_iter()
        .map(|(width, height)| SheetCell {
            width,
            height,
            ..SheetCell::default()
        })
        .collect();
    let grid = SheetGrid::layout(&mut cells).ok_or("Empty sheet")?;
    let mut result = Record::empty();
    result.set("width", Value::Int(grid.width));
    result.set("height", Value::Int(grid.height));
    result.set(
        "cells",
        Value::list(
            cells
                .into_iter()
                .map(|cell| {
                    let mut entry = Record::empty();
                    entry.set("label", rect_value(cell.label));
                    entry.set("picture", rect_value(cell.picture));
                    Value::Record(entry)
                })
                .collect(),
        ),
    );
    Ok(Value::Record(result))
}

fn fits(request: &Value) -> Result<Value, String> {
    use loom_code_editor::{preview::Size, sheet::SheetGrid};
    let width = request
        .field("width")
        .as_finite_double()
        .ok_or("invalid width")?;
    let height = request
        .field("height")
        .as_finite_double()
        .ok_or("invalid height")?;
    let scale = request
        .field("scale")
        .as_finite_double()
        .ok_or("invalid scale")?;
    let used = tile_pairs(request)?
        .into_iter()
        .fold(0i64, |acc, (w, h)| acc.saturating_add(w.saturating_mul(h)));
    Ok(Value::Bool(SheetGrid::fits(
        Size::new(width, height),
        scale,
        used,
    )))
}

pub(super) fn call(request: &Value) -> Result<String, String> {
    let value = match request.string("action") {
        Some("layout") => layout(request)?,
        Some("fits") => fits(request)?,
        Some(_) => return Err("unknown sheet action".into()),
        None => candidates(request)?,
    };
    let mut text = String::new();
    json::write_value(&value, &mut text);
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(tiles: &[(i64, i64)]) -> Value {
        Value::list(
            tiles
                .iter()
                .map(|&(w, h)| Value::list(vec![Value::Int(w), Value::Int(h)]))
                .collect(),
        )
    }

    fn call_json(fields: &[(&str, Value)]) -> Result<Value, String> {
        let mut rec = Record::empty();
        for (k, v) in fields {
            rec.set(k, v.clone());
        }
        let text = call(&Value::Record(rec))?;
        Ok(json::parse(&text).unwrap())
    }

    #[test]
    fn sheet_layout_computes_dimensions_and_cell_rects() {
        assert!(call_json(&[
            ("action", Value::string("layout")),
            ("tiles", pairs(&[])),
        ])
        .is_err());
        let small = call_json(&[
            ("action", Value::string("layout")),
            ("tiles", pairs(&[(50, 40)])),
        ])
        .unwrap();
        assert_eq!(small.integer("width"), Some(322));
        assert_eq!(small.integer("height"), Some(102));
        let cells = small.field("cells").as_list().unwrap();
        assert_eq!(cells.len(), 1);
        let nums = |v: &Value| -> Vec<f64> {
            v.as_list()
                .unwrap()
                .iter()
                .map(|n| n.as_finite_double().unwrap())
                .collect()
        };
        assert_eq!(nums(cells[0].field("label")), vec![16.0, 71.0, 290.0, 18.0]);
        assert_eq!(
            nums(cells[0].field("picture")),
            vec![136.0, 22.0, 50.0, 40.0]
        );
        let four = call_json(&[
            ("action", Value::string("layout")),
            ("tiles", pairs(&[(400, 300); 4])),
        ])
        .unwrap();
        assert_eq!(four.integer("width"), Some(2 * 416 + 16));
        assert_eq!(four.integer("height"), Some(2 * 350 + 12));
    }

    #[test]
    fn sheet_fits_checks_pixel_budget_after_earlier_tiles() {
        let half = (4000, 2000);
        let check = |w: f64, h: f64, scale: f64, tiles: &[(i64, i64)]| {
            call_json(&[
                ("action", Value::string("fits")),
                ("width", Value::Double(w)),
                ("height", Value::Double(h)),
                ("scale", Value::Double(scale)),
                ("tiles", pairs(tiles)),
            ])
            .unwrap()
        };
        assert_eq!(check(2000.0, 1000.0, 2.0, &[half]), Value::Bool(true));
        assert_eq!(check(2001.0, 1000.0, 2.0, &[half]), Value::Bool(false));
        assert_eq!(check(1.0, 1.0, 1.0, &[half, half]), Value::Bool(false));
        assert_eq!(check(0.0, 10.0, 1.0, &[]), Value::Bool(false));
    }
}
