use super::Page;
use crate::{
    controls::{Point, batch::Input},
    identity::InstanceId,
    layout::tree::Kind,
    values::{Error, Result},
};

pub type SceneEvent = (&'static str, String, [f64; 4]);

#[derive(Clone, Copy, Default, PartialEq)]
enum Press {
    #[default]
    None,
    Page,
    Scene(u64),
    Body(u64),
}

#[derive(Default)]
pub(super) struct ScenePointer {
    press: Press,
    over: Option<Point>,
    centers: Vec<(u64, [f64; 6])>,
}

impl ScenePointer {
    fn owner(&self) -> Option<u64> {
        match self.press {
            Press::Scene(scene) | Press::Body(scene) => Some(scene),
            _ => None,
        }
    }

    pub(super) fn takes(&self, input: &Input<'_>) -> bool {
        match input {
            Input::ClickPress { .. } | Input::DoubleTap { .. } => self.owner().is_some(),
            Input::DragBegin { .. } => matches!(self.press, Press::Body(_)),
            _ => false,
        }
    }
}

impl Page<'_> {
    pub fn holds_scene(&self) -> bool {
        self.scenes.owner().is_some()
    }

    pub fn scene_input(&mut self, phase: u32, point: Point) -> Result<Vec<SceneEvent>> {
        let place = [point.x, point.y];
        if !place.iter().all(|v| v.is_finite()) {
            return Err(Error::InvalidReference);
        }
        let mut events = Vec::new();
        match phase {
            0 => {
                if let Some(old) = self.scenes.owner() {
                    self.scene_pointer(old, 8, place);
                }
                self.scenes.press = Press::None;
                let Some((scene, place)) = self.scene_at(point)? else {
                    return Ok(events);
                };
                self.scenes.press = if self.scene_pointer(scene, 9, place).is_some() {
                    Press::Body(scene)
                } else if self.session.has_handler("tap3d")
                    && self.scene_pointer(scene, 0, place).is_some()
                {
                    Press::Scene(scene)
                } else {
                    Press::Page
                };
                if self.holds_scene() {
                    events.push(("", String::new(), [0.; 4]));
                }
            }
            1 => {
                if let Some(scene) = self.scenes.owner()
                    && let Some(place) = self.held_point(scene, point)
                {
                    events.extend(self.scene_pointer(scene, 1, place));
                }
            }
            2 | 8 if self.scenes.press == Press::None => return Ok(events),
            2 | 8 => {
                if let Some(scene) = self.scenes.owner() {
                    if phase == 2
                        && let Some(place) = self.held_point(scene, point)
                    {
                        events.extend(self.scene_pointer(scene, 2, place));
                    } else {
                        self.scene_pointer(scene, 8, place);
                    }
                }
                self.scenes.press = Press::None;
            }
            3 => self.scenes.over = Some(point),
            _ => return Err(Error::InvalidReference),
        }
        if phase >= 2 {
            events.extend(self.hover_scenes()?);
        }
        Ok(events)
    }

    pub(super) fn hover_scenes(&mut self) -> Result<Vec<SceneEvent>> {
        let Some(point) = self.scenes.over else {
            return Ok(Vec::new());
        };
        if self.scenes.press != Press::None || !self.session.has_handler("hover3d") {
            return Ok(Vec::new());
        }
        let over = self.scene_at(point)?;
        let mut events = Vec::new();
        for (scene, _) in self.session.mounted_scenes() {
            if Some(scene) != over.map(|(id, _)| id) {
                events.extend(self.scene_pointer(scene, 3, [-1e9; 2]));
            }
        }
        if let Some((scene, place)) = over {
            events.extend(self.scene_pointer(scene, 3, place));
        }
        Ok(events)
    }

    pub fn panel_placements(
        &mut self,
        wheel: &mut Vec<(u64, [f64; 6])>,
    ) -> Result<Vec<(u64, [f64; 6])>> {
        if !self.session.has_visible_scene() {
            self.scenes.centers.clear();
            wheel.clear();
            return Ok(Vec::new());
        }
        self.sync_controls()?;
        let state = self.interaction.as_mut().ok_or(Error::PageFault)?;
        let view = state.view.scene().ok_or(Error::PageFault)?;
        let centers: Vec<_> = view
            .tree
            .panels
            .iter()
            .filter_map(|&(at, _)| view.tree.panel_placement(at, None))
            .collect();
        let mut updates = std::mem::take(wheel);
        if centers != self.scenes.centers {
            let previous: std::collections::HashMap<_, _> =
                self.scenes.centers.iter().copied().collect();
            for &(id, matrix) in &centers {
                if previous.get(&id) != Some(&matrix)
                    && !updates.iter().any(|&(other, _)| other == id)
                {
                    updates.push((id, matrix));
                }
            }
            self.scenes.centers = centers;
        }
        Ok(updates)
    }

    fn scene_point(&self, at: u32, local: Point) -> Option<[f64; 2]> {
        let [x, y] = self
            .layout
            .element_origin(self.layout.element(at as usize)?);
        Some([x + local.x, y + local.y])
    }

    fn held_point(&mut self, scene: u64, point: Point) -> Option<[f64; 2]> {
        let at = self.layout.mounted_instance(InstanceId(scene))?;
        let local = self.text_point(point, at)?;
        if self.interaction.as_ref()?.view.targets().get(at as usize)?.control.busy {
            return None;
        }
        self.scene_point(at, local)
    }

    fn scene_at(&mut self, point: Point) -> Result<Option<(u64, [f64; 2])>> {
        if !self.session.has_visible_scene() {
            return Ok(None);
        }
        self.sync_controls()?;
        let state = self.interaction.as_mut().ok_or(Error::PageFault)?;
        let view = state.view.scene().ok_or(Error::PageFault)?;
        let items = self.session.instances();
        let scene = Kind::Scene3D as u8;
        let hit = state
            .controls
            .walk
            .first(&view.tree, view.root, point, |hit| {
                let at = hit.instance as usize;
                let target = &view.targets[at];
                items[at].kind == scene
                    || !target.control.busy && target.takes_press()
                    || self
                        .layout
                        .element(at)
                        .and_then(|e| self.layout.effects.get(&e))
                        .is_some_and(|fx| fx.has_physics())
            });
        let Some(hit) = hit else { return Ok(None) };
        let item = items[hit.instance as usize];
        if item.kind != scene || view.targets[hit.instance as usize].control.busy {
            return Ok(None);
        }
        Ok(self
            .scene_point(hit.instance, hit.point)
            .map(|p| (item.identity.0, p)))
    }
}
