use super::{Arg, ArgValue, Ast, Codegen, Location, Result, Scope, Value, error};
use crate::{
    Record,
    text::{clusters, is_whitespace},
};
use std::{collections::HashMap, fmt::Write};

pub(super) fn color(value: &Value) -> Option<i64> {
    if let Value::Int(n @ 0..=0xffffff) = value {
        return Some(*n);
    }
    let text = value.as_str()?;
    let digits = text.strip_prefix('#').unwrap_or(text);
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = i64::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        3 => Some((((n & 0xf00) << 8) | ((n & 0xf0) << 4) | (n & 0xf)) * 17),
        6 => Some(n),
        _ => None,
    }
}

impl Codegen<'_> {
    pub(super) fn voxels(&mut self, args: &[Arg], scope: &Scope, loc: Location) -> Result<Value> {
        if let [Arg { label: None, value: ArgValue::Expr(e), .. }] = args {
            let Ast::Literal(Value::String(name)) = e else {
                return Err(error("Voxels(\"name\") names a top-level voxels declaration", Some(loc)));
            };
            if let Some(value) = self.voxel_cache.get(name.as_ref()) {
                return Ok(value.clone());
            }
            let file = self.file.clone();
            let decl = file
                .voxels
                .iter()
                .find(|model| model.name == name.as_ref())
                .ok_or_else(|| error(format!("unknown voxels {name}"), Some(loc)))?;
            let value = self.voxel_model(&decl.args, &Scope::root(0), decl.loc)?;
            self.voxel_cache.insert(name.to_string(), value.clone());
            return Ok(value);
        }
        self.voxel_model(args, scope, loc)
    }

    fn voxel_model(&mut self, args: &[Arg], scope: &Scope, loc: Location) -> Result<Value> {
        let mut palette = vec![Value::Int(0)];
        let mut index = HashMap::new();
        let mut size = None;
        let mut data = std::rc::Rc::<str>::from("");
        let mut scale = 1.0 / 16.0;
        for arg in args {
            let at = Some(arg.loc.unwrap_or(loc));
            let (Some(label), ArgValue::Expr(e)) = (&arg.label, &arg.value) else {
                return Err(error("voxels take palette:, size:, data: and scale:", at));
            };
            let value =
                self.constant(e, scope)?.ok_or_else(|| error(format!("voxels {label}: must be a constant"), at))?;
            match label.as_str() {
                "palette" => {
                    let Value::Record(fields) = value else {
                        return Err(error("voxels palette: is a record [\"a\": \"#rrggbb\", …]", at));
                    };
                    for (key, value) in fields.iter() {
                        if clusters(key).len() != 1 || &**key == "." || is_whitespace(key) {
                            return Err(error("voxels palette keys are single characters (not \".\" or space)", at));
                        }
                        let rgb = color(value)
                            .ok_or_else(|| error(format!("voxels palette colour for {key} is \"#rrggbb\""), at))?;
                        index.insert(loom_strings::canonical(key).into_owned(), palette.len());
                        palette.push(Value::Int(rgb));
                    }
                    if palette.len() > 61 {
                        return Err(error("at most 60 voxel colours", at));
                    }
                }
                "size" => {
                    let Some([x, y, z]) = value.as_list() else { return Err(error("voxels size: is [x, y, z]", at)) };
                    let dimensions = [x, y, z].map(|v| v.as_int().unwrap_or_default());
                    if dimensions.iter().any(|n| !(1..=64).contains(n)) {
                        return Err(error("voxels size: is [x, y, z], each 1…64", at));
                    }
                    size = Some(dimensions);
                }
                "data" => {
                    let Value::String(text) = value else { return Err(error("voxels data: is a string", at)) };
                    data = text;
                }
                "scale" => {
                    scale = value
                        .as_double()
                        .filter(|n| *n > 0.0 && *n <= 100.0)
                        .ok_or_else(|| error("voxels scale: is a positive number", at))?;
                }
                _ => return Err(error(format!("unknown voxels argument {label} (data, palette, scale, size)"), at)),
            }
        }
        let size = size.ok_or_else(|| error("voxels need size: [x, y, z]", Some(loc)))?;
        if palette.len() == 1 {
            return Err(error("voxels need a palette:", Some(loc)));
        }
        let total = size.iter().product::<i64>() as usize;
        let mut grid = String::new();
        let (mut count, mut run, mut last) = (0, 0, 0);
        let mut flush = |n: usize, id: usize| {
            if n > 1 {
                let _ = write!(grid, "{n}");
            }
            if n > 0 {
                grid.push((65 + id as u8) as char)
            }
        };
        for (a, b) in clusters(&data) {
            let ch = &data[a as usize..b as usize];
            if is_whitespace(ch) {
                continue;
            }
            let id = if ch == "." {
                0
            } else {
                *index.get(loom_strings::canonical(ch).as_ref()).ok_or_else(|| {
                    error(format!("voxels data uses \"{ch}\", which is not in the palette"), Some(loc))
                })?
            };
            count += 1;
            if count > total {
                continue;
            }
            if id != last {
                flush(run, last);
                run = 0;
                last = id;
            }
            run += 1;
        }
        if count != total {
            return Err(error(format!("voxels data has {count} cells, size {size:?} needs {total}"), Some(loc)));
        }
        flush(run, last);
        Ok(Value::Record(Record::from_pairs([
            ("size".into(), Value::list(size.into_iter().map(Value::Int).collect())),
            ("palette".into(), Value::list(palette)),
            ("grid".into(), Value::String(grid.into())),
            ("scale".into(), Value::Double(scale)),
        ])))
    }
}
