use super::commands::*;
use super::pipelines::Pipeline;
use super::plan::{Plan, RECORD};
use super::{floats, marks};
use crate::{Error, Mesh, Panel, Scene, Vertex, grass};
use std::sync::LazyLock;

pub(super) const BLADE: usize = 24;
pub(super) const SPOT: usize = 52;
pub(super) const SPARK: usize = 64;
pub(super) const SIGHT: usize = 288;

static FLAT: LazyLock<Mesh> = LazyLock::new(|| square(1));
static BENT: LazyLock<Mesh> = LazyLock::new(|| square(40));

fn square(side: u32) -> Mesh {
    let row = side + 1;
    let at = |step: u32| step as f32 / side as f32 - 0.5;
    let vertices = (0..row * row).map(|i| Vertex {
        position: [at(i % row), at(i / row), 0.],
        normal: [0., 0., 1.],
        color: u32::MAX,
        uv: [0.; 2],
    });
    let indices = (0..side * side).flat_map(|i| {
        let first = i / side * row + i % side;
        [first, first + 1, first + row + 1, first, first + row + 1, first + row]
    });
    Mesh::new(vertices.collect(), indices.collect()).unwrap()
}

pub(super) struct Panels<'a> {
    shown: Vec<&'a Panel>,
    records: usize,
}

impl Plan<'_> {
    pub fn panels<'a>(&mut self, scene: &'a Scene) -> Result<Panels<'a>, Error> {
        let panels = &scene.detail.panels;
        if panels.len() > 65_536 {
            return Err(Error::Limit);
        }
        let is_sound = |panel: &&Panel| {
            !panel.shade.is_nan() && panel.world.iter().flatten().chain(&panel.extent).all(|part| part.is_finite())
        };
        let shown: Vec<_> = panels.iter().filter(|_| !scene.view.linear).filter(is_sound).collect();
        let records = self.place(16);
        for panel in &shown {
            let sides = u32::from(panel.lit) | u32::from(panel.casts) << 2 | u32::from(panel.receives) << 3;
            self.record(panel.world, [panel.color, sides | marks(panel.ascii_style, panel.ascii_set), 0, 0]);
        }
        Ok(Panels { shown, records })
    }

    pub fn cast_panels(&mut self, panels: &Panels<'_>) {
        if panels.shown.iter().any(|panel| panel.casts) {
            self.set(Command::Pipeline(Pipeline::ShadowMesh));
            self.set(Command::Raster { depth: Depth::Nearer, cull: Cull::None, is_biased: true });
            self.shape(&FLAT, panels.records, panels.shown.len());
        }
    }

    pub fn draw_panels(&mut self, panels: &Panels<'_>, is_ascii: bool) {
        for (i, panel) in panels.shown.iter().enumerate() {
            let is_bent = panel.bevel > 0.;
            let bevel = if is_bent { panel.bevel } else { 0. };
            let shape = self.constant([bevel, panel.shade.clamp(0., 1.), 0., 0., 0., 0., 0., 0.]);
            self.set(Command::Pipeline(Pipeline::Panel.informed(is_ascii)));
            self.set(Command::Raster { depth: Depth::Nearer, cull: Cull::None, is_biased: false });
            self.buffer(Stage::Vertex, 3, shape, 32, 1);
            self.texture(1, &panel.picture);
            self.set(Command::Sampler { index: 1, sampler: Sampler::PLAIN });
            self.shape(if is_bent { &BENT } else { &FLAT }, panels.records + i * RECORD, 1);
        }
    }

    fn cards(&mut self, pipeline: Pipeline, offset: usize, stride: usize, count: usize) {
        self.set(Command::Pipeline(pipeline));
        self.set(Command::Raster { depth: Depth::Nearer, cull: Cull::None, is_biased: false });
        self.buffer(Stage::Vertex, 0, offset, stride, count);
        self.set(Command::Draw { vertices: 6, instances: count });
    }

    pub fn grass(&mut self, scene: &Scene, is_ascii: bool) -> Result<(), Error> {
        if !self.sheet() {
            return Ok(());
        }
        for field in grass::admitted_fields(&scene.detail).1.filter(|field| !field.blades.is_empty()) {
            let blades = self.place(16);
            self.bytes.try_reserve(field.blades.len() * BLADE).map_err(|_| Error::Limit)?;
            for blade in &field.blades {
                let [x, y, z] = blade.root;
                floats(self.bytes, [x, y, z, blade.height]);
                self.bytes.extend(blade.color.to_le_bytes());
                self.bytes.extend(blade.glyph.to_le_bytes());
            }
            let live = field.live;
            let rates = self.constant([live.rate, live.motion, live.wind, f32::from(live.enabled()), 0., 0., 0., 0.]);
            let record = self.place(16);
            let look = 1 | u32::from(field.receives) << 3 | marks(field.ascii_style, field.ascii_set);
            self.record(field.transform, [field.color, look, field.sway.to_bits(), u32::from(field.weight)]);
            self.buffer(Stage::Vertex, 1, record, RECORD, 1);
            self.buffer(Stage::Vertex, 3, rates, 32, 1);
            self.cards(Pipeline::Grass.informed(is_ascii), blades, BLADE, field.blades.len());
        }
        Ok(())
    }

    pub fn particles(&mut self, scene: &Scene, is_ascii: bool) -> Result<(), Error> {
        let detail = &scene.detail;
        let count = detail.particles.len().min(detail.limits.particles.min(20_000) * 4);
        if count == 0 || !self.sheet() {
            return Ok(());
        }
        let spots = self.place(16);
        self.bytes.try_reserve(count * SPOT).map_err(|_| Error::Limit)?;
        for spot in &detail.particles[..count] {
            floats(self.bytes, [spot.centre, spot.across, spot.along, spot.color].into_iter().flatten());
            let look = u32::from(spot.code) | u32::from(spot.lit) << 8 | u32::from(spot.narrow) << 9;
            self.bytes.extend(look.to_le_bytes());
        }
        self.cards(Pipeline::Particle.informed(is_ascii), spots, SPOT, count);
        Ok(())
    }

    pub fn emitters(&mut self, scene: &Scene) -> Result<(), Error> {
        let limit = scene.detail.limits.emissions.min(8_000);
        let shown: Vec<_> = scene.detail.emitters.iter().take(limit).filter(|spark| spark.has_cell() && spark.has_place()).collect();
        if shown.is_empty() {
            return Ok(());
        }
        let view = &scene.view;
        let sight = if view.linear { 0 } else { self.place(256) };
        if !view.linear {
            floats(self.bytes, view.view_proj.into_iter().flatten());
            for side in [view.eye, view.right, view.up] {
                floats(self.bytes, super::vector(side, 0.));
            }
            self.bytes.resize(sight + SIGHT, 0);
        }
        let mut sparks = self.place(16);
        for spark in &shown {
            let [r, g, b, a] = spark.color;
            let color = [r.max(0.), g.max(0.), b.max(0.), a.min(1.)];
            floats(self.bytes, [spark.place, spark.motion, color, spark.extra].into_iter().flatten());
        }
        for same in shown.chunk_by(|a, b| {
            a.sprite.id == b.sprite.id && a.additive == b.additive && a.facing == b.facing
        }) {
            let spark = same[0];
            let [width, height] = [spark.sprite.width(), spark.sprite.height()];
            if width.max(height) > 2048 || width * height > 1_048_576 {
                return Err(Error::InvalidTexture);
            }
            let facing = spark.facing.map_or([0.; 4], |side| super::vector(side, 1.));
            let [x, y, z, w] = facing;
            let facing = self.constant([x, y, z, w, 0., 0., 0., 0.]);
            self.set(Command::Pipeline(match (view.linear, spark.additive) {
                (false, false) => Pipeline::Emitter,
                (false, true) => Pipeline::BrightEmitter,
                (true, false) => Pipeline::GlossEmitter,
                (true, true) => Pipeline::GlossBrightEmitter,
            }));
            self.set(Command::Raster { depth: Depth::Behind, cull: Cull::None, is_biased: false });
            self.buffer(Stage::Vertex, 0, sparks, SPARK, same.len());
            self.buffer(Stage::Vertex, 1, facing, 32, 1);
            self.buffer(Stage::Vertex, 2, sight, SIGHT, 1);
            self.texture(0, &spark.sprite);
            self.set(Command::Sampler { index: 0, sampler: Sampler::SPRITE });
            self.set(Command::Draw { vertices: 6, instances: same.len() });
            sparks += same.len() * SPARK;
        }
        Ok(())
    }
}
