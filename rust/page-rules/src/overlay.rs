use loom_compiler::{NodeKind, PropKey};
use loom_runtime::model::{PropertyValue, Value as Held};

use crate::{
    page::{Fields as Record, Page, Refusal as Broken, Verdict},
    particles::{SYMBOLS, listed},
};

pub(crate) fn check<'p>(page: &'p Page<'p>) -> Verdict {
    let repeated = page.repeated();
    let mut found = Vec::new();
    let (mut shaders, mut scenes) = (0, 0);
    for (index, node) in page.nodes() {
        scenes += usize::from(Page::is(node, NodeKind::Scene3D));
        shaders += usize::from(page.prop(node, PropKey::Shader).is_some());
        let spec = page.prop(node, PropKey::Particles);
        let draws = Page::is(node, NodeKind::Particles);
        if !draws && spec.is_none() {
            continue;
        }
        let record = match spec {
            Some(PropertyValue::Constant(value)) => page.record(value),
            _ => None,
        };
        let image = page.prop(node, PropKey::Image).filter(|_| draws).map(|image| match image {
            PropertyValue::Constant(value) => page.text(value),
            _ => None,
        });
        found.push((spec.is_none(), record, image, repeated[index]));
    }
    let cells: Vec<Vec<Option<Vec<_>>>> = found
        .iter()
        .map(|&(_, record, ..)| {
            let list = record.and_then(|record| record.get("cells")).and_then(|cells| page.list(cells));
            let cell = |&cell| page.record(cell).map(|cell| plain(page, cell));
            list.unwrap_or_default().iter().map(cell).collect()
        })
        .collect();
    let borrowed: Vec<Vec<Option<Fields>>> =
        cells.iter().map(|cells| cells.iter().map(|cell| cell.as_deref()).collect()).collect();
    let fields: Vec<Option<Vec<_>>> = found
        .iter()
        .zip(&borrowed)
        .map(|(&(bare, record, ..), cells)| match record {
            Some(record) => Some(
                record
                    .iter()
                    .map(|(key, value)| match page.list(value) {
                        Some(_) if key == "cells" => (key, Value::Cells(cells)),
                        _ => (key, read(page, value)),
                    })
                    .collect(),
            ),
            None => bare.then(Vec::new),
        })
        .collect();
    let emitters: Vec<_> = found
        .iter()
        .zip(&fields)
        .map(|(&(_, _, particle_image, repeated), fields)| Emitter {
            fields: fields.as_deref(),
            particle_image,
            repeated,
        })
        .collect();
    validate(&emitters, shaders, scenes).map_err(|refusal| {
        let over_budget = matches!(
            refusal,
            Refusal::Number(..) | Refusal::Emitters | Refusal::Particles(_) | Refusal::Shaders | Refusal::Scenes | Refusal::Repeated
        );
        Broken { over_budget, ..Broken::page(reason(refusal)) }
    })
}

fn read<'p>(page: &'p Page<'p>, value: Held) -> Value<'p> {
    match value {
        Held::Int(_) | Held::Double(_) | Held::Bool(_) => page.double(value).map_or(Value::Other, Value::Number),
        Held::String(_) => page.text(value).map_or(Value::Other, |text| Value::Text(text, page.double(value))),
        Held::Record(_) => Value::Record,
        _ => Value::Other,
    }
}

fn plain<'p>(page: &'p Page<'p>, record: Record<'p>) -> Vec<(&'p str, Value<'p>)> {
    record.iter().map(|(key, value)| (key, read(page, value))).collect()
}

fn reason(refusal: Refusal) -> String {
    match refusal {
        Refusal::Literal => "Overlay particles take literal options such as Particles(birthRate: 12, lifetime: 10, color: \"#ffffff\"); switch emitters on and off with if".into(),
        Refusal::Image => format!("Overlay particles draw a soft dot or one of the SF Symbols {}", SYMBOLS.join(", ")),
        Refusal::Cells => "Overlay particles take 1–4 cells, each a record of particle options without cells".into(),
        Refusal::Cell => "Each overlay particle cell is a record of particle options".into(),
        Refusal::Symbol => format!("Overlay particle image must be one of the SF Symbols {}", SYMBOLS.join(", ")),
        Refusal::Text(key) => format!("Overlay particle option {key} takes a string"),
        Refusal::Number(key, max) => format!("Overlay particle option {key} must be a number of at most {max}"),
        Refusal::Unsupported(key) => format!("Overlay particles don't support {key}"),
        Refusal::Malformed => "Overlay particles name an option twice".into(),
        Refusal::Emitters => "Overlays use at most 4 particle emitters".into(),
        Refusal::Particles(live) => format!(
            "Overlay particles would keep about {live} alive at once; the limit is 500. Lower birthRate or lifetime"
        ),
        Refusal::Shaders => "Overlays use at most 2 views with .shader".into(),
        Refusal::Scenes => "Overlays use at most 1 Scene3D".into(),
        Refusal::Repeated => {
            "Overlay particle emitters can't repeat inside for loops or lists; use cells for several kinds of particles".into()
        }
    }
}

type Fields<'a> = &'a [(&'a str, Value<'a>)];

enum Value<'a> {
    Number(f64),
    Text(&'a str, Option<f64>),
    Record,
    Cells(&'a [Option<Fields<'a>>]),
    Other,
}

struct Emitter<'a> {
    fields: Option<Fields<'a>>,
    particle_image: Option<Option<&'a str>>,
    repeated: bool,
}

enum Refusal<'a> {
    Literal,
    Image,
    Cells,
    Cell,
    Symbol,
    Text(&'a str),
    Number(&'a str, u16),
    Unsupported(&'a str),
    Malformed,
    Emitters,
    Particles(u32),
    Shaders,
    Scenes,
    Repeated,
}

#[derive(Clone, Copy)]
struct Rates {
    birth: f64,
    lifetime: f64,
    range: f64,
}

fn load<'a>(fields: Fields<'a>) -> Result<f64, Refusal<'a>> {
    options(fields, None)
}

fn options<'a>(fields: Fields<'a>, inherited: Option<Rates>) -> Result<f64, Refusal<'a>> {
    let mut rates = inherited.unwrap_or(Rates { birth: 10., lifetime: 2., range: 0. });
    let mut cells = None;
    for (i, &(key, ref value)) in fields.iter().enumerate() {
        if fields[..i].iter().any(|&(k, _)| k == key) {
            return Err(Refusal::Malformed);
        }
        match key {
            "cells" => match value {
                Value::Cells(list) if (1..=4).contains(&list.len()) => cells = Some(*list),
                _ => return Err(Refusal::Cells),
            },
            "image" => {
                if !matches!(value, Value::Text(name, _) if listed(SYMBOLS, name)) {
                    return Err(Refusal::Symbol);
                }
            }
            "color" | "shape" | "mode" | "renderMode" => {
                if !matches!(value, Value::Text(..) | Value::Record) {
                    return Err(Refusal::Text(key));
                }
            }
            _ => {
                let max = match key {
                    "birthRate" => 60,
                    "lifetime" => 12,
                    "lifetimeRange" | "scale" | "scaleRange" => 4,
                    "size" => 48,
                    "velocity" | "velocityRange" | "direction" | "emissionRange" | "spin" | "spinRange"
                    | "scaleSpeed" | "alphaSpeed" | "alphaRange" | "xAcceleration" | "yAcceleration" | "colorRange"
                    | "x" | "y" | "width" | "height" => 1000,
                    _ => return Err(Refusal::Unsupported(key)),
                };
                let n = match value {
                    Value::Number(n) | Value::Text(_, Some(n)) if n.abs() <= f64::from(max) => *n,
                    _ => return Err(Refusal::Number(key, max)),
                };
                match key {
                    "birthRate" => rates.birth = n,
                    "lifetime" => rates.lifetime = n,
                    "lifetimeRange" => rates.range = n,
                    _ => {}
                }
            }
        }
    }
    if let Some(cells) = cells {
        let mut total = 0.;
        for cell in cells {
            total += options(cell.ok_or(Refusal::Cell)?, Some(rates))?;
        }
        Ok(total)
    } else {
        let birth = if rates.birth < 0. { 0. } else { rates.birth };
        Ok(birth * (rates.lifetime + rates.range.max(0.)).max(0.01))
    }
}

fn validate<'a>(emitters: &[Emitter<'a>], shaders: usize, scenes: usize) -> Result<(), Refusal<'a>> {
    let mut live = 0.;
    for emitter in emitters {
        let fields = emitter.fields.ok_or(Refusal::Literal)?;
        if let Some(image) = emitter.particle_image
            && !image.is_some_and(|s| s.is_empty() || listed(SYMBOLS, s))
        {
            return Err(Refusal::Image);
        }
        live += load(fields)?;
    }
    if emitters.len() > 4 {
        Err(Refusal::Emitters)
    } else if live > 500. {
        Err(Refusal::Particles(live.round() as u32))
    } else if shaders > 2 {
        Err(Refusal::Shaders)
    } else if scenes > 1 {
        Err(Refusal::Scenes)
    } else if emitters.iter().any(|e| e.repeated) {
        Err(Refusal::Repeated)
    } else {
        Ok(())
    }
}
