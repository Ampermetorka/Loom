use super::{Record, Value, mesh_filter::matches};
use crate::{model::material_key, raster::multiplied};

const MOST_NAMES: usize = 32;
const LONGEST_NAME: usize = 200;

fn kept(name: &str) -> String {
    loom_runtime::letters::characters(name).take(LONGEST_NAME).collect()
}

struct Coat {
    color: u32,
    keeps_texture: bool,
    takes_tint: bool,
}

pub(crate) struct MaterialColors(Vec<(String, Coat)>);

impl MaterialColors {
    pub(super) fn read(spec: Record<'_>) -> Option<Self> {
        let fields = spec.fields.0.iter().zip(spec.fields.1);
        let mut fields: Vec<_> =
            fields.filter_map(|(&name, &value)| Some((spec.values.string(name).ok()?, value))).collect();
        fields.sort_unstable_by_key(|&(name, _)| name);
        fields.truncate(MOST_NAMES);
        let coats = fields.into_iter().filter_map(|(name, value)| {
            let name = kept(name);
            let pattern = match name.strip_suffix(".*") {
                Some(stem) => material_key(stem) + ".*",
                None => material_key(&name),
            };
            let details = matches!(value, Value::Record(_)).then(|| Record::new(spec.values, value));
            let color = details.map_or(Some(value), |details| details.get("color"))?;
            let coat = Coat {
                color: spec.color(Some(color), u32::MAX),
                keeps_texture: details.is_none_or(|details| details.boolean("texture", true)),
                takes_tint: details.is_some_and(|details| details.boolean("tint", false)),
            };
            (!pattern.is_empty()).then_some((pattern, coat))
        });
        let coats: Vec<_> = coats.collect();
        (!coats.is_empty()).then_some(Self(coats))
    }

    pub(crate) fn paint(&self, material: &str, part: &mut loom_raster_3d::Instance, own: u32, tint: u32) {
        let fitting = self.0.iter().rev().filter(|(pattern, _)| matches(pattern, material));
        let nearest = fitting.max_by_key(|(pattern, _)| match pattern.as_str() {
            "*" => 0,
            pattern if pattern == material => usize::MAX,
            pattern => pattern.chars().count(),
        });
        let Some((_, coat)) = nearest else { return };
        let alpha = (coat.color >> 24).min(own >> 24);
        let color = coat.color & 0xff_ffff | alpha << 24;
        part.color = if coat.takes_tint { multiplied(color, tint) } else { color };
        if !coat.keeps_texture {
            part.surface.texture = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::kept;

    #[test]
    fn a_material_name_keeps_its_first_200_characters() {
        for stem in ["e\u{301}".repeat(150), "\u{1112}\u{1161}\u{11ab}".repeat(70), "\u{e1c}\u{e49}\u{e32}".repeat(70), "x".repeat(198)] {
            let name = format!("{stem}.*");
            assert_eq!(kept(&name), name);
        }
        for (name, scalars, bytes) in [
            (format!("{}e\u{301}.*", "x".repeat(199)), 201, 202),
            (format!("{}\u{1f44d}\u{1f3fd}.*", "x".repeat(198)), 201, 207),
            (format!("{}.*", "\u{e9}".repeat(199)), 200, 399),
            (format!("{}.*", "x".repeat(199)), 200, 200),
        ] {
            let cut = kept(&name);
            assert_eq!((cut.chars().count(), cut.len()), (scalars, bytes));
            assert!(name.starts_with(&cut) && !cut.ends_with(".*"));
        }
    }
}
