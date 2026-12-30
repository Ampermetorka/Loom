use super::*;
use loom_physics::{
    fields::{Field, FieldKind},
    math::V3,
};

impl Record<'_> {
    pub(super) fn force_fields(self) -> Vec<Field> {
        let listed = self.list("fields").unwrap_or(&[]).iter().take(16);
        listed.filter_map(|&field| Record::new(self.values, field).force_field()).collect()
    }

    fn force_field(self) -> Option<Field> {
        let vector = |name| {
            let &[x, y, z] = self.list(name)? else { return None };
            Some(V3::from_array([x, y, z].map(|v| self.number(Some(v), 0.).clamp(-1e5, 1e5))))
        };
        let mask = self.get("mask").and_then(|v| self.values.double(v)).filter(|n| n.is_finite());
        Some(Field {
            kind: FieldKind::from_raw(self.text("case")?)?,
            center: vector("center").unwrap_or(V3::ZERO),
            half: vector("size").map(|v| v.abs() * 0.5),
            radius: self.float("radius", 0.).clamp(0., 1e5),
            vector: vector("vector").unwrap_or(V3::ZERO),
            strength: self.float("strength", 1.).clamp(-20_000., 20_000.),
            mask: mask.map_or(u32::MAX, |n| n as u32),
        })
    }
}
