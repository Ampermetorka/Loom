#![forbid(unsafe_code)]

mod model_page;

use loom_runtime::session::{Event, Input};
use loom_scene_3d::{
    AnimationSource, Bounds, GroundHit, GroundQuery, Matrix, MeshVertex, ModelCommand, ModelPlayer, NodeFrame,
    Play, RigSpec,
};
use model_page::{hero, played, played_by};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

const WALK: Event<'static> = Event::Handler("play", &[Input::Text("walk")]);
const MISSING: Event<'static> = Event::Handler("play", &[Input::Text("fly")]);

#[test]
fn an_action_plays_stops_and_seeks_the_clip_of_a_model() {
    let walk = played(r#".play("walk")"#, 13, &[]).0;
    let still = played("", 1, &[]).0.remove(0);
    let events = [
        (2, WALK),
        (4, MISSING),
        (5, Event::Handler("stop", &[])),
        (7, Event::Handler("seek", &[Input::Double(0.5)])),
        (8, WALK),
        (8, Event::Handler("speed", &[Input::Int(4)])),
    ];
    let shown = played(r#".id("hero")"#, 11, &events).0;
    let poses = [
        None,
        None,
        Some(1),
        Some(2),
        Some(3),
        Some(3),
        Some(3),
        Some(8),
        Some(4),
        Some(8),
        Some(12),
    ];
    let seen = [
        &still, &walk[1], &walk[2], &walk[3], &walk[4], &walk[8], &walk[12],
    ];
    assert!((1..7).all(|i| !seen[..i].contains(&seen[i])));
    for (frame, pose) in poses.into_iter().enumerate() {
        assert!(
            shown[frame] == *pose.map_or(&still, |pose| &walk[pose]),
            "frame {frame} is not pose {pose:?} of the walk"
        );
    }
}

struct Counted<T>(T, Arc<AtomicUsize>);

impl AnimationSource for Counted<Arc<dyn AnimationSource>> {
    fn player(self: Arc<Self>) -> Box<dyn ModelPlayer> {
        Box::new(Counted(self.0.clone().player(), self.1.clone()))
    }
}

impl ModelPlayer for Counted<Box<dyn ModelPlayer>> {
    fn configure(&mut self, spec: &Play) {
        self.0.configure(spec);
    }

    fn command(&mut self, command: ModelCommand<'_>) -> bool {
        self.0.command(command)
    }

    fn hold(&mut self, rig: Option<&RigSpec>) {
        self.0.hold(rig);
    }

    fn hide(&mut self, submeshes: &[usize]) {
        self.0.hide(submeshes);
    }

    fn advance(&mut self, dt: f32) -> Option<Bounds> {
        self.1.fetch_add(1, Ordering::Relaxed);
        self.0.advance(dt)
    }

    fn settle(
        &mut self,
        node: &NodeFrame,
        ground: &mut dyn FnMut(GroundQuery) -> Option<GroundHit>,
    ) -> Option<Bounds> {
        self.0.settle(node, ground)
    }

    fn weights(&self, submesh: usize) -> &[f32] {
        self.0.weights(submesh)
    }

    fn reshape(&self, submesh: usize, base: &[MeshVertex], out: &mut [MeshVertex]) -> bool {
        self.0.reshape(submesh, base, out)
    }

    fn moving(&self) -> bool {
        self.0.moving()
    }

    fn settling(&self) -> bool {
        self.0.settling()
    }

    fn landings(&self) -> Vec<(usize, [f32; 3])> {
        self.0.landings()
    }

    fn take_events(&mut self) -> Vec<(String, String)> {
        self.0.take_events()
    }

    fn skin(&self) -> Option<&Arc<[Matrix]>> {
        self.0.skin()
    }

    fn joint(&mut self, joint: usize) -> Option<Matrix> {
        self.0.joint(joint)
    }
}

#[test]
fn a_model_that_plays_nothing_takes_no_step() {
    for (event, is_played) in [(MISSING, false), (WALK, true)] {
        let count = Arc::new(AtomicUsize::new(0));
        let mut hero = hero();
        let resource = Arc::get_mut(&mut hero).unwrap();
        let rig = resource.animation.take().unwrap();
        resource.animation = Some(Arc::new(Counted(rig, count.clone())));
        played_by(hero, r#".id("hero")"#, 6, &[(2, event)]);
        assert_eq!(count.load(Ordering::Relaxed) > 0, is_played);
    }
}
