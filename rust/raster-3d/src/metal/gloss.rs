use super::cards::SIGHT;
use super::commands::*;
use super::pipelines::Pipeline;
use super::plan::{Item, Plan};
use super::{floats, resources};
use crate::{Gloss, GlossMap, Texture, Wrap, gloss};

pub(super) const BLOCK: usize = 176;

type Map<'a> = Option<(&'a Texture, [f32; 4], Sampler)>;

fn map(map: &GlossMap) -> (&Texture, [f32; 4], Sampler) {
    (&map.texture, map.transform, Sampler::map(map.wrap, map.filter))
}

impl Plan<'_> {
    pub fn surfaces(&mut self, items: &[Item<'_>], poses: &[[u32; 2]]) {
        self.buffer(Stage::Fragment, 1, 0, SIGHT, 1);
        for (one, &[first, count]) in items.iter().zip(poses).filter(|(one, _)| !one.is_hidden) {
            let (item, surface) = (one.item, &one.item.surface);
            let plain = surface.linear.is_none().then(|| Gloss::plain(surface));
            let Some(shine) = surface.linear.as_ref().or(plain.as_ref()) else { continue };
            let repeats = Sampler::of(Wrap::default());
            let own = || surface.texture.as_ref().map(|own| (own, [1., -1., 0., 1.], repeats));
            let base: Map<'_> = shine.texture.as_ref().map(map).or_else(own);
            let glow: Map<'_> = shine.glow.as_ref().map(map);
            let [relief, finish] = [&surface.normal_map, &surface.finish_map].map(Option::as_ref);
            let block = self.place(256);
            floats(self.bytes, item.transform.into_iter().flatten());
            let has = |is_there: bool| f32::from(is_there);
            for values in [
                gloss::decode(item.color.to_le_bytes()),
                base.map_or([1., 1., 0., 0.], |(_, transform, _)| transform),
                glow.map_or([1., 1., 0., 0.], |(_, transform, _)| transform),
                [shine.metalness, shine.roughness, shine.emission, shine.fill],
                [shine.clearcoat, shine.coat_roughness, has(shine.lit), has(finish.is_some())],
                [has(base.is_some()), has(glow.is_some()), has(relief.is_some()), surface.normal_scale],
            ] {
                floats(self.bytes, values);
            }
            self.bytes.extend([first, count, 0, 0].into_iter().flat_map(u32::to_le_bytes));
            self.set(Command::Pipeline(if one.look.is_model { Pipeline::GlossModel } else { Pipeline::GlossMesh }));
            let cull = if one.look.is_model && !surface.culls { Cull::None } else { Cull::Back };
            self.set(Command::Raster { depth: Depth::Nearer, cull, is_biased: false });
            for stage in [Stage::Vertex, Stage::Fragment] {
                self.buffer(stage, 1 - stage as u8, block, BLOCK, 1);
            }
            let white = resources::white();
            let (picture, _, sampler) = base.unwrap_or((white, [0.; 4], Sampler::PLAIN));
            self.picture(0, picture, true);
            self.set(Command::Sampler { index: 0, sampler });
            let (picture, _, sampler) = glow.unwrap_or((white, [0.; 4], Sampler::PLAIN));
            self.picture(1, picture, false);
            self.set(Command::Sampler { index: 1, sampler });
            self.picture(2, relief.unwrap_or(white), false);
            self.picture(3, finish.unwrap_or(white), false);
            self.set(Command::Sampler { index: 2, sampler: repeats });
            if one.look.is_model {
                self.joints();
            }
            self.outline(&item.mesh, 1);
        }
    }
}
