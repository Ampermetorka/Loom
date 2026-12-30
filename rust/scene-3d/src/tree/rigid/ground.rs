use super::*;

impl Scene {
    pub(crate) fn sculpt(&mut self, key: u64, center: [f32; 2], radius: f32, amount: f32) -> bool {
        let standing = self.standing_on(key, center, radius);
        let Some(placed) = self.authored(key).and_then(|id| self.snapshot().get(id).copied()) else { return false };
        let Some(land) = self.data.lands.get_mut(&key) else { return false };
        let changed = land.sculpt(placed.instance, center, radius, amount).unwrap_or_default();
        if changed.is_empty() {
            return false;
        }
        let bodies = &mut self.data.bodies;
        let ground = bodies.live.iter().find(|item| item.key == key).and_then(|item| item.ground.as_ref());
        if let (Some(world), Some((_, shapes))) = (&mut bodies.world, ground) {
            for shape in changed.iter().filter_map(|&chunk| shapes.get(chunk)) {
                world.refit_heightfield(*shape);
            }
        }
        for (body, point, old) in standing {
            let new = self.snapshot().ground(key, point.x, point.z).map_or(old, |(height, _)| height);
            if let Some(world) = &mut self.data.bodies.world
                && new > old
            {
                world.set_transform(body, world.position(body) + V3::new(0., new - old, 0.), world.rotation(body));
            }
        }
        true
    }

    fn standing_on(&self, key: u64, [x, z]: [f32; 2], radius: f32) -> Vec<(i32, V3, f32)> {
        let mut found: Vec<(i32, V3, f32)> = Vec::new();
        let bodies = &self.data.bodies;
        let (Some(world), Some(&ground)) = (&bodies.world, bodies.handles.get(&key)) else { return found };
        let snapshot = self.snapshot();
        world.visit_touching(ground, |body, normal, point, _| {
            let is_near = (point.x - x).powi(2) + (point.z - z).powi(2) <= radius * radius;
            let is_new = found.iter().all(|(other, ..)| *other != body);
            if normal.y < 0. && is_near && is_new && world.body_type(body) == BodyType::Dynamic {
                found.extend(snapshot.ground(key, point.x, point.z).map(|(height, _)| (body, point, height)));
            }
        });
        found
    }

    pub(crate) fn redraw_lands(&mut self, picture: &mut crate::raster::Picture) {
        if self.data.bodies.world.as_ref().is_some_and(|world| world.watchdog.paused) {
            return;
        }
        let d = &mut self.data;
        let mut lands = std::mem::take(&mut d.lands);
        for (key, land) in &mut lands {
            if land.redraw(self.trust) == Some(true)
                && let Some(i) = d.authored.get(key).and_then(|&id| d.resolve(id))
                && let Some(surface) = d.surfaces.get(i).copied().flatten()
            {
                picture.parts(surface.mesh, land.parts.iter().map(|(_, mesh)| mesh));
                d.nodes[i].shape = land.bounds();
                d.queue(i);
            }
        }
        d.lands = lands;
    }
}
