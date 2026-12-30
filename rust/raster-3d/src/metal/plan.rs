use super::blur;
use super::cards::{Panels, SIGHT};
use super::commands::*;
use super::pipelines::Pipeline;
use super::resources::{self, Resource, Sheet};
use super::{Bound, Paint, Shot, UNIFORMS, floats, parameters, vector};
use crate::{Coverage, Error, Instance, Matrix, Mesh, Scene, Surface, Texture, Wrap, geometry, gloss};
use std::collections::HashMap;

pub(super) const RECORD: usize = 80;
pub(super) const BONE: usize = 64;
pub(super) const LETTERS: usize = 80;
pub(super) const FACE: usize = 32;
pub(super) const NUMBERS: usize = 880;
pub(super) const PAINT: usize = 176;
pub(super) const SEAT: usize = 160;
const SHADOW_SIDE: usize = 1024;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Look {
    mesh: u64,
    textures: [Option<u64>; 4],
    wraps: [Wrap; 2],
    coverage: Coverage,
    glow: [f32; 3],
    relief: f32,
    culls: bool,
    pub is_model: bool,
    has_letters: bool,
    cuts_letters: bool,
    paint: Option<*const Paint>,
}

#[derive(Clone, Copy)]
pub(super) struct Item<'a> {
    pub item: &'a Instance,
    pub look: Look,
    pub is_hidden: bool,
}

#[derive(Clone, Copy)]
struct Run<'a> {
    first: usize,
    count: usize,
    item: &'a Instance,
    look: Look,
    is_hidden: bool,
    casts: bool,
}

pub(super) struct Plan<'a> {
    pub bytes: &'a mut Vec<u8>,
    commands: &'a mut Vec<Command>,
    resources: &'a mut Vec<Resource>,
    held: [Option<Command>; REGISTERS],
    constants: HashMap<[u32; 8], usize>,
    records: usize,
    joints: Option<[usize; 2]>,
    table: Option<[usize; 2]>,
    sheet: Option<u64>,
}

fn look(item: &Instance, scene: &Scene) -> Look {
    let surface = &item.surface;
    let id = |texture: &Option<Texture>| texture.as_ref().map(|texture| texture.id);
    let is_plain = scene.view.ascii || scene.view.linear;
    let glyph = surface.glyph.filter(|_| surface.kind == 3 && !is_plain).and_then(|index| scene.detail.glyphs.get(index));
    Look {
        mesh: item.mesh.0.id,
        textures: [&surface.texture, &surface.emission_texture, &surface.normal_map, &surface.finish_map].map(id),
        wraps: [surface.wrap, surface.emission_wrap],
        coverage: if is_plain { Coverage::Opaque } else { surface.coverage },
        glow: surface.emission,
        relief: surface.normal_scale,
        culls: surface.culls,
        is_model: item.mesh.0.model.is_some(),
        has_letters: glyph.is_some(),
        cuts_letters: glyph.is_some_and(|glyph| glyph.cutout > 0.),
        paint: surface.paint.as_ref().filter(|_| !is_plain).map(std::sync::Arc::as_ptr),
    }
}

fn chosen(scene: &Scene) -> Result<Vec<Item<'_>>, Error> {
    let sun = scene.shadow().filter(|_| !scene.view.linear).map(|shadow| shadow.matrix);
    let mut budget = scene.view.triangles;
    let mut items = Vec::new();
    items.try_reserve_exact(scene.instances.len()).map_err(|_| Error::Limit)?;
    for hidden in [false, true] {
        for item in &scene.instances {
            let count = item.mesh.indices().len() / 3;
            let is_hidden = geometry::is_outside(item, scene.view.view_proj);
            let is_cast = || item.surface.casts && sun.is_some_and(|sun| !geometry::is_outside(item, sun));
            if count == 0 || count > budget || is_hidden != hidden || is_hidden && !is_cast() {
                continue;
            }
            budget -= count;
            items.push(Item { item, look: look(item, scene), is_hidden });
        }
    }
    items.sort_by_key(|one| (one.look.is_model, one.is_hidden, one.look.mesh));
    Ok(items)
}

fn runs<'a>(items: &[Item<'a>]) -> Vec<Run<'a>> {
    let mut runs: Vec<Run<'a>> = Vec::new();
    for (first, &Item { item, look, is_hidden }) in items.iter().enumerate() {
        let casts = item.surface.casts;
        match runs.last_mut() {
            Some(run) if run.look == look && run.is_hidden == is_hidden => {
                run.count += 1;
                run.casts |= casts;
            }
            _ => runs.push(Run { first, count: 1, item, look, is_hidden, casts }),
        }
    }
    runs
}

fn distance(item: &Instance, eye: [f32; 3]) -> f32 {
    let [middle, _] = item.mesh.0.bounds();
    let world = crate::math::transform(item.transform, vector(middle, 1.));
    let offset = crate::math::sub(crate::math::xyz(world), eye);
    crate::math::dot(offset, offset)
}

impl<'a> Plan<'a> {
    pub fn new(bytes: &'a mut Vec<u8>, commands: &'a mut Vec<Command>, resources: &'a mut Vec<Resource>) -> Self {
        Self {
            bytes,
            commands,
            resources,
            held: [None; REGISTERS],
            constants: HashMap::new(),
            records: 0,
            joints: None,
            table: None,
            sheet: None,
        }
    }

    pub fn set(&mut self, command: Command) {
        if let Some(register) = command.register() {
            if self.held[register] == Some(command) {
                return;
            }
            self.held[register] = Some(command);
            if let Some(other) = command.shared() {
                self.held[other] = None;
            }
        }
        self.commands.push(command);
    }

    pub fn pass(&mut self, pass: Pass) {
        self.held = [None; REGISTERS];
        self.commands.push(Command::Pass(pass));
    }

    pub fn place(&mut self, alignment: usize) -> usize {
        let offset = self.bytes.len().next_multiple_of(alignment);
        self.bytes.resize(offset, 0);
        offset
    }

    pub fn constant(&mut self, values: [f32; 8]) -> usize {
        let key = values.map(f32::to_bits);
        if let Some(&offset) = self.constants.get(&key) {
            return offset;
        }
        let offset = self.place(256);
        floats(self.bytes, values);
        self.constants.insert(key, offset);
        offset
    }

    pub fn buffer(&mut self, stage: Stage, index: u8, offset: usize, stride: usize, count: usize) {
        self.set(Command::Buffer { stage, index, offset, stride, count });
    }

    pub fn keep(&mut self, resource: Resource) {
        if self.resources.last().is_none_or(|last| last.id() != resource.id()) {
            self.resources.push(resource);
        }
    }

    pub fn picture(&mut self, index: u8, texture: &Texture, is_decoded: bool) {
        self.keep(Resource::Texture(texture.clone()));
        self.set(Command::Texture { index, id: texture.id, is_decoded });
    }

    pub fn texture(&mut self, index: u8, texture: &Texture) {
        self.picture(index, texture, false);
    }

    pub fn record(&mut self, transform: Matrix, numbers: [u32; 4]) {
        floats(self.bytes, transform.into_iter().flatten());
        self.bytes.extend(numbers.into_iter().flat_map(u32::to_le_bytes));
    }

    fn poses(items: &[Item<'_>]) -> (Vec<[u32; 2]>, Vec<Matrix>) {
        let mut joints = Vec::new();
        let mut known: HashMap<*const Matrix, usize> = HashMap::new();
        let poses = items.iter().map(|one| {
            let Some(pose) = one.item.mesh.1.as_ref().filter(|pose| !pose.is_empty()) else { return [0, 0] };
            let first = *known.entry(pose.as_ptr()).or_insert_with(|| {
                joints.extend(pose.iter().copied());
                joints.len() - pose.len()
            });
            [first as u32, pose.len() as u32]
        });
        (poses.collect(), joints)
    }

    fn keep_joints(&mut self, joints: &[Matrix]) -> Result<(), Error> {
        if !joints.is_empty() {
            let offset = self.place(16);
            self.bytes.try_reserve(joints.len() * BONE).map_err(|_| Error::Limit)?;
            floats(self.bytes, joints.iter().flatten().flatten().copied());
            self.joints = Some([offset, joints.len()]);
        }
        Ok(())
    }

    fn records(&mut self, items: &[Item<'_>], poses: &[[u32; 2]]) -> Result<(), Error> {
        self.records = self.place(16);
        self.bytes.try_reserve(items.len() * RECORD).map_err(|_| Error::Limit)?;
        for (one, &[first, count]) in items.iter().zip(poses) {
            let look = parameters(&one.item.surface, one.look.is_model);
            self.record(one.item.transform, [one.item.color, look, first, count]);
        }
        Ok(())
    }

    fn table(&mut self, scene: &Scene, sheet: Option<&Sheet>) {
        let glyphs = &scene.detail.glyphs;
        let Some(sheet) = sheet else { return };
        self.keep(Resource::Sheet(sheet.clone()));
        self.sheet = Some(sheet.id);
        if glyphs.is_empty() {
            return;
        }
        let offset = self.place(16);
        for glyph in glyphs {
            let live = glyph.live;
            let weight = f32::from(glyph.weight) + 4. * f32::from(glyph.water);
            floats(self.bytes, [glyph.cell[0], glyph.cell[1], glyph.fill, glyph.grain]);
            floats(self.bytes, [glyph.codes.len() as f32, glyph.sparse, glyph.ink, weight]);
            self.bytes.extend_from_slice(&glyph.codes);
            self.bytes.resize(self.bytes.len() + 16 - glyph.codes.len(), 0);
            floats(self.bytes, [glyph.cutout, glyph.ink_floor, live.light, 0.]);
            floats(self.bytes, [live.rate, live.motion, live.wind, f32::from(live.enabled())]);
        }
        self.table = Some([offset, glyphs.len()]);
    }

    pub fn sheet(&mut self) -> bool {
        let Some(id) = self.sheet else { return false };
        self.set(Command::Texture { index: 2, id, is_decoded: false });
        self.set(Command::Sampler { index: 2, sampler: Sampler::LETTERS });
        true
    }

    fn letters(&mut self) -> Result<(), Error> {
        let [offset, count] = self.table.filter(|_| self.sheet()).ok_or(Error::InvalidTexture)?;
        self.buffer(Stage::Fragment, 3, offset, LETTERS, count);
        Ok(())
    }

    pub fn joints(&mut self) {
        let [offset, count] = self.joints.unwrap_or([0, UNIFORMS / BONE]);
        self.buffer(Stage::Vertex, 3, offset, BONE, count);
    }

    pub fn outline(&mut self, mesh: &Mesh, instances: usize) {
        self.keep(Resource::Mesh(Mesh(mesh.0.clone(), None)));
        self.set(Command::Mesh(mesh.0.id));
        self.set(Command::Indexed { count: mesh.indices().len(), instances });
    }

    pub fn shape(&mut self, mesh: &Mesh, offset: usize, count: usize) {
        self.buffer(Stage::Vertex, 1, offset, RECORD, count);
        self.outline(mesh, count);
    }

    fn surface(&mut self, look: &Look, surface: &Surface, cutoff: f32, is_clear: bool) {
        let [r, g, b] = look.glow;
        let has_glow = f32::from(look.textures[1].is_some());
        let offset = self.constant([r, g, b, 0., cutoff, f32::from(is_clear), has_glow, look.relief]);
        self.buffer(Stage::Fragment, 4, offset, FACE, 1);
        let maps = [&surface.texture, &surface.emission_texture, &surface.normal_map, &surface.finish_map];
        for (index, map) in [1, 4, 5, 6].into_iter().zip(maps) {
            self.texture(index, map.as_ref().unwrap_or(resources::white()));
        }
        for (index, wrap) in [1, 3].into_iter().zip(look.wraps) {
            self.set(Command::Sampler { index, sampler: Sampler::of(wrap) });
        }
    }

    fn mesh(&mut self, run: &Run<'_>) {
        if run.look.is_model {
            self.joints();
        }
        self.shape(&run.item.mesh, self.records + run.first * RECORD, run.count);
    }

    fn shadows(&mut self, runs: &[Run<'_>], panels: &Panels<'_>, has_shadow: bool) -> Result<(), Error> {
        let (slot, side) = (Slot::Shadow, if has_shadow { SHADOW_SIDE } else { 1 });
        self.set(Command::Target { slot, format: Format::Depth, size: [side; 2], samples: 1, is_passing: false });
        self.pass(Pass { depth: Some(slot), keeps_depth: true, ..Pass::of([None; 2], Load::Cleared) });
        if has_shadow {
            self.cast(runs, panels)?;
        }
        self.set(Command::End);
        Ok(())
    }

    fn cast(&mut self, runs: &[Run<'_>], panels: &Panels<'_>) -> Result<(), Error> {
        self.buffer(Stage::Vertex, 2, 0, UNIFORMS, 1);
        for run in runs.iter().filter(|run| run.casts) {
            let look = &run.look;
            let is_cut = look.coverage != Coverage::Opaque && !look.has_letters;
            let pipeline = match (look.is_model, look.cuts_letters, is_cut) {
                (false, false, _) => Pipeline::ShadowMesh,
                (false, true, _) => Pipeline::ShadowMeshLetters,
                (true, true, _) => Pipeline::ShadowModelLetters,
                (true, false, true) => Pipeline::ShadowModelCut,
                (true, false, false) => Pipeline::ShadowModel,
            };
            let is_open = if look.is_model { !look.culls } else { look.cuts_letters };
            let cull = if is_open { Cull::None } else { Cull::Back };
            self.set(Command::Pipeline(pipeline));
            self.set(Command::Raster { depth: Depth::Nearer, cull, is_biased: true });
            if look.cuts_letters {
                self.letters()?;
            }
            if pipeline == Pipeline::ShadowModelCut {
                let cutoff = if let Coverage::Mask(value) = look.coverage { value - 0.001 } else { 0.999 };
                self.surface(look, &run.item.surface, cutoff, false);
            }
            self.mesh(run);
        }
        self.cast_panels(panels);
        Ok(())
    }

    fn solid(&mut self, runs: &[Run<'_>], is_ascii: bool) -> Result<(), Error> {
        for run in runs.iter().filter(|run| !run.is_hidden) {
            let look = &run.look;
            let (pipeline, cutoff) = match (look.is_model, look.has_letters, look.coverage) {
                (false, false, _) => (Pipeline::Mesh, -1.),
                (false, true, _) => (Pipeline::MeshLetters, -1.),
                (true, true, _) => (Pipeline::ModelLetters, -1.),
                (true, false, Coverage::Opaque) => (Pipeline::Model, -1.),
                (true, false, Coverage::Mask(value)) => (Pipeline::ModelCut, value - 0.001),
                (true, false, Coverage::Blend) => (Pipeline::ModelCut, 0.999),
            };
            let cull = if look.is_model && !look.culls { Cull::None } else { Cull::Back };
            if let Some(paint) = run.item.surface.paint.as_ref().filter(|_| look.paint.is_some()) {
                self.paint(paint);
                self.mesh(run);
                continue;
            }
            self.set(Command::Pipeline(pipeline.informed(is_ascii)));
            self.set(Command::Raster { depth: Depth::Nearer, cull, is_biased: false });
            if look.has_letters {
                self.letters()?;
            }
            if look.is_model {
                self.surface(look, &run.item.surface, cutoff, false);
            }
            self.mesh(run);
        }
        Ok(())
    }

    fn paint(&mut self, paint: &Paint) {
        let offset = self.place(256);
        floats(self.bytes, paint.numbers);
        self.keep(Resource::Program(paint.program.clone()));
        self.set(Command::Program { pipeline: Pipeline::Material, id: paint.program.id });
        self.set(Command::Raster { depth: Depth::Nearer, cull: Cull::Back, is_biased: false });
        self.buffer(Stage::Fragment, 4, offset, PAINT, 1);
        self.blanks([5, 6, 7], [4, 5]);
        for (slot, input) in (0..).zip(&paint.inputs) {
            let Some(Bound { image, sampler }) = input else { continue };
            self.keep(image.clone());
            self.set(Command::Texture { index: 5 + slot, id: image.id(), is_decoded: false });
            self.set(Command::Sampler { index: 4 + slot, sampler: *sampler });
        }
    }

    fn blanks(&mut self, textures: [u8; 3], samplers: [u8; 2]) {
        for index in textures {
            self.texture(index, resources::white());
        }
        for index in samplers {
            self.set(Command::Sampler { index, sampler: Sampler::PLAIN });
        }
    }

    fn sprites(&mut self, scene: &Scene, is_front: bool) {
        for sprites in scene.detail.sprites.iter().filter(|sprites| sprites.is_front == is_front && sprites.count > 0) {
            let offset = self.place(256);
            floats(self.bytes, sprites.numbers);
            self.keep(Resource::Program(sprites.program.clone()));
            self.set(Command::Program { pipeline: Pipeline::Sprites, id: sprites.program.id });
            self.set(Command::Raster { depth: Depth::Any, cull: Cull::None, is_biased: false });
            self.buffer(Stage::Vertex, 0, offset, SEAT, 1);
            self.buffer(Stage::Fragment, 0, offset, SEAT, 1);
            self.blanks([1, 2, 3], [0, 1]);
            self.set(Command::Strip { instances: sprites.count });
        }
    }

    fn clear(&mut self, runs: &[Run<'_>], items: &[Item<'_>], eye: [f32; 3]) {
        let mut order = Vec::new();
        for run in runs.iter().filter(|run| !run.is_hidden && run.look.is_model && !run.look.has_letters) {
            if run.look.coverage == Coverage::Blend {
                order.extend((run.first..run.first + run.count).map(|first| {
                    let item = items[first].item;
                    (distance(item, eye), Run { first, count: 1, item, ..*run })
                }));
            }
        }
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, run) in &order {
            self.set(Command::Pipeline(Pipeline::ModelClear));
            self.surface(&run.look, &run.item.surface, -1., true);
            let sides: &[Cull] = if run.look.culls { &[Cull::Back] } else { &[Cull::Front, Cull::Back] };
            for &cull in sides {
                self.set(Command::Raster { depth: Depth::Behind, cull, is_biased: false });
                self.mesh(run);
            }
        }
    }

    pub fn cover(&mut self, pipeline: Pipeline, sources: &[Slot]) {
        self.set(Command::Pipeline(pipeline));
        self.set(Command::Raster { depth: Depth::Any, cull: Cull::None, is_biased: false });
        for (index, &slot) in sources.iter().enumerate() {
            self.set(Command::Shown { index: index as u8, slot });
        }
        if !sources.is_empty() {
            self.set(Command::Sampler { index: 0, sampler: Sampler::PLAIN });
        }
    }

    fn blur(&mut self, passes: &[blur::Pass], size: [usize; 2]) {
        let whole = |level: usize| if level == 0 { Slot::Screen } else { Slot::BLURS[level - 1] };
        let draw = Command::Draw { vertices: 3, instances: 1 };
        for (&slot, pass) in Slot::BLURS.iter().zip(passes) {
            self.set(Command::Target { slot, format: Format::Bgra, size: pass.size, samples: 1, is_passing: false });
        }
        for level in 0..passes.len() {
            self.pass(Pass::of([Some(whole(level + 1)), None], Load::Anything));
            self.cover(Pipeline::BlurDown, &[whole(level)]);
            self.set(draw);
            self.set(Command::End);
        }
        for (level, pass) in passes.iter().enumerate().rev() {
            let [width, height] = if level == 0 { size } else { passes[level - 1].size };
            let params = self.constant(pass.params);
            self.pass(Pass::of([Some(whole(level)), None], Load::Kept));
            self.cover(Pipeline::BlurUp, &[whole(level + 1)]);
            self.buffer(Stage::Fragment, 0, params, 32, 1);
            for [top, bottom] in [[0, pass.top], [pass.bottom, height]] {
                if top < bottom {
                    self.set(Command::Scissor { left: 0, top, width, height: bottom - top });
                    self.set(draw);
                }
            }
            self.set(Command::End);
        }
    }

    fn main(&mut self, shot: &Shot, linear: bool, [r, g, b, a]: [f32; 4]) {
        let color = [r * a, g * a, b * a, a];
        if let Some(ascii) = &shot.ascii {
            for (slot, format) in
                [(Slot::Scene, Format::Bgra), (Slot::Info, Format::Rgba), (Slot::SceneDepth, Format::Depth)]
            {
                self.set(Command::Target { slot, format, size: ascii.size, samples: 1, is_passing: false });
            }
            self.pass(Pass {
                depth: Some(Slot::SceneDepth),
                keeps_depth: true,
                clear: [[color[0], color[1], color[2], 1.], [1., 0., 0., 0.5]],
                ..Pass::of([Some(Slot::Scene), Some(Slot::Info)], Load::Cleared)
            });
            return;
        }
        let format = if linear { Format::BgraLinear } else { Format::Bgra };
        for (slot, format) in [(Slot::Color, format), (Slot::Depth, Format::Depth)] {
            self.set(Command::Target { slot, format, size: shot.size, samples: 4, is_passing: true });
        }
        let shown = |part: f32| if linear { gloss::linear(part) } else { part };
        self.pass(Pass {
            resolve: Some(Slot::Screen),
            depth: Some(Slot::Depth),
            clear: [[shown(color[0]), shown(color[1]), shown(color[2]), a], [0.; 4]],
            ..Pass::of([Some(Slot::Color), None], Load::Cleared)
        });
    }

    pub fn scene(&mut self, scene: &Scene, shot: &Shot, sheet: Option<&Sheet>) -> Result<(), Error> {
        let view = &scene.view;
        let is_ascii = shot.ascii.is_some();
        if is_ascii != view.ascii || is_ascii && view.linear {
            return Err(Error::InvalidSize);
        }
        let items = chosen(scene)?;
        let (poses, joints) = Self::poses(&items);
        if !view.linear {
            self.records(&items, &poses)?;
        }
        self.keep_joints(&joints)?;
        self.table(scene, sheet);
        let panels = self.panels(scene)?;
        let runs = runs(&items);
        let mut levels = [blur::Pass::default(); blur::MOST];
        let tilt = shot.tilt.filter(|_| !view.linear);
        let count = tilt.map_or(0, |tilt| blur::passes(tilt, shot.size, &mut levels));
        let has_shadow = !view.linear && scene.shadow().is_some();
        let keeps = if shot.moves { 5 } else { 0 };
        self.set(Command::Surface { size: shot.size, linear: view.linear, is_read: count > 0, keeps });
        if !view.linear {
            self.shadows(&runs, &panels, has_shadow)?;
        }
        self.main(shot, view.linear, view.background.to_le_bytes().map(|part| f32::from(part) / 255.));
        let has_sprites = !is_ascii && !view.linear;
        if has_sprites {
            self.sprites(scene, false);
        }
        self.buffer(Stage::Vertex, 2, 0, if view.linear { SIGHT } else { UNIFORMS }, 1);
        if view.linear {
            self.surfaces(&items, &poses);
        } else {
            self.buffer(Stage::Fragment, 0, 0, UNIFORMS, 1);
            self.set(Command::Shown { index: 0, slot: Slot::Shadow });
            self.set(Command::Sampler { index: 0, sampler: Sampler::SHADOW });
            self.solid(&runs, is_ascii)?;
            self.clear(&runs, &items, view.eye);
            self.grass(scene, is_ascii)?;
            self.particles(scene, is_ascii)?;
            self.draw_panels(&panels, is_ascii);
        }
        if !is_ascii {
            self.emitters(scene)?;
            if view.vignette > 0. && !view.linear {
                self.cover(Pipeline::Vignette, &[]);
                self.set(Command::Draw { vertices: 3, instances: 1 });
            }
        }
        if has_sprites {
            self.sprites(scene, true);
        }
        self.set(Command::End);
        if let Some(ascii) = &shot.ascii {
            self.ascii(ascii);
        }
        self.blur(&levels[..count], shot.size);
        Ok(())
    }
}
