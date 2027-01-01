#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_scene_2d::{
    game::{CameraRig, SpriteClip, SpriteEvent, SpriteSheet},
    *,
};

#[test]
fn testCameraReadsItsOptionsAndKeepsThemInRange() {
    let mut rig = CameraRig::default();
    let c = Camera::new(
        CameraOptions {
            target: "hero",
            zoom: Some(100.),
            smoothing: Some(-1.),
            dead_zone: Some([-10., 4.]),
            look_ahead_x: Some(0.5),
            shake: Some(900.),
            bounds: Some([1., 2., 30., 40.]),
            ..Default::default()
        },
        None,
        &mut rig,
    );
    assert_eq!(c.target, "hero");
    assert_eq!(c.fixed, None);
    assert_eq!(c.zoom, 8.);
    assert_eq!(rig.smoothing, 0.);
    assert_eq!(rig.dead_zone, [10., 4., 0.]);
    assert_eq!(rig.look_ahead, [0.5, 0., 0.]);
    assert_eq!(rig.shake_amplitude, [400., 400., 0.]);
    assert_eq!(rig.bounds_min, Some([1., 2., 0.]));
    assert_eq!(rig.bounds_max, Some([31., 42., 0.]));
}
#[test]
fn testCameraFallsBackToTheWorldAndToAFixedPoint() {
    let mut rig = CameraRig::default();
    rig.bounds_min = Some([0.; 3]);
    assert_eq!(Camera::new(Default::default(), None, &mut rig).bounds, None);
    assert_eq!(rig.bounds_min, None);
    let fixed = Camera::new(
        CameraOptions {
            fixed: true,
            ..Default::default()
        },
        Some([300., 200.]),
        &mut rig,
    );
    assert_eq!(fixed.fixed, Some([0.; 2]));
    assert_eq!(fixed.bounds, Some([0., 0., 300., 200.]));
    let bad = Camera::new(
        CameraOptions {
            fixed: true,
            at: Some([5., 6.]),
            bounds: Some([0., 0., -1., 9.]),
            ..Default::default()
        },
        None,
        &mut rig,
    );
    assert_eq!(bad.fixed, Some([5., 6.]));
    assert_eq!(bad.bounds, None);
}
#[test]
fn testCameraRejectsBoundsWhoseMaxOverflows() {
    for bounds in [
        [3.0e38, 0., 3.0e38, 10.],
        [0., 3.0e38, 10., 3.0e38],
    ] {
        let mut rig = CameraRig::default();
        let cam = Camera::new(
            CameraOptions {
                bounds: Some(bounds),
                ..Default::default()
            },
            None,
            &mut rig,
        );
        assert_eq!(cam.bounds, None);
        assert_eq!(rig.bounds_min, None);
        assert_eq!(rig.bounds_max, None);

        let fallback = Camera::new(
            CameraOptions {
                bounds: Some(bounds),
                ..Default::default()
            },
            Some([300., 200.]),
            &mut rig,
        );
        assert_eq!(fallback.bounds, Some([0., 0., 300., 200.]));
        assert_eq!(rig.bounds_min, Some([0., 0., 0.]));
        assert_eq!(rig.bounds_max, Some([300., 200., 0.]));
    }
    let mut rig = CameraRig::default();
    let valid = Camera::new(
        CameraOptions {
            bounds: Some([-3.0e38, 0., 3.0e38, 10.]),
            ..Default::default()
        },
        None,
        &mut rig,
    );
    assert_eq!(valid.bounds, Some([-3.0e38, 0., 3.0e38, 10.]));
    assert_eq!(rig.bounds_max, Some([0., 10., 0.]));
}
#[test]
fn testWorldSizeMustBePositiveAndIsBounded() {
    assert_eq!(world_size([5e9, 20.]), Some([1e6, 20.]));
    for x in [0., f64::NAN, f64::INFINITY] {
        assert_eq!(world_size([x, 1.]), None);
    }
}
#[test]
fn follow_waits_for_the_new_target_and_starts_at_its_first_position() {
    let mut camera = CameraState::default();
    let size = [320., 180.];
    let hero = Some([240., 90.]);
    let follow = |target| {
        Some(CameraOptions {
            target,
            ..Default::default()
        })
    };
    camera.configure(follow("hero"), None, size, 1, false, hero);
    let first = camera.show(1., size, hero, 1.).unwrap();
    camera.configure(follow("hero"), None, size, 1, false, None);
    assert_eq!(camera.show(1., size, None, 1.), Some(first));

    camera.configure(follow("ball"), None, size, 1, false, None);
    assert_eq!(camera.show(1., size, None, 1.), Some(first));
    let ball = [720., 120.];
    camera.step(1. / 60., size, Some(ball), [0.; 2]);
    assert_eq!(camera.show(0., size, Some(ball), 1.).unwrap().center, ball);
}

#[test]
fn paused_fixed_camera_releases_the_old_clamp_when_zoom_changes() {
    let mut camera = CameraState::default();
    let size = [200., 100.];
    let world = Some([600., 300.]);
    for (zoom, center) in [(1., [100., 250.]), (2., [60., 270.]), (1., [100., 250.])] {
        let options = CameraOptions {
            fixed: true,
            at: Some([60., 270.]),
            zoom: Some(zoom),
            ..Default::default()
        };
        camera.configure(Some(options), world, size, 1, true, None);
        assert_eq!(camera.show(0., size, None, 1.).unwrap().center, center);
    }
    let expanded = CameraOptions {
        fixed: true,
        at: Some([60., 270.]),
        bounds: Some([-100., 0., 700., 400.]),
        ..Default::default()
    };
    camera.configure(Some(expanded), world, size, 1, true, None);
    assert_eq!(camera.show(0., size, None, 1.).unwrap().center, [60., 270.]);
}

#[test]
fn testCameraViewMapsPointsBothWays() {
    let view = CameraView {
        center: [100., 50.],
        size: [200., 100.],
        zoom: 2.,
    };
    assert_eq!(view.visible(), [50., 25., 100., 50.]);
    assert_eq!(view.content_origin(), [50., 25.]);
    assert_eq!(view.offset(), [0.; 2]);
    assert_eq!(view.content([0.; 2]), [50., 25.]);
    assert_eq!(view.content([200., 100.]), [150., 75.]);
    assert_eq!(view.shown([150., 75.]), [200., 100.]);
}
#[test]
fn testCameraSnapsToDevicePixels() {
    let c = Camera::new(
        CameraOptions {
            zoom: Some(2.),
            ..Default::default()
        },
        None,
        &mut CameraRig::default(),
    );
    assert_eq!(c.snapped([10.3, 10.1], 2.), [10.25, 10.]);
    assert_eq!(c.half([200., 100.]), [50., 25., 0.]);
}
#[test]
fn testFrozenSpriteStopsRequestingTicksUntilSpeedChanges() {
    let mut s = Sprites::default();
    let k = s.sheet(
        SpriteSheet::new("s", [1, 1], 2, vec![SpriteClip::new("run", &[0, 1], 10.)]),
        [2, 1],
    );
    let id = s.insert(k).unwrap();
    let c = |speed| SpriteCommand::Configure {
        id,
        clip: Some("run"),
        playing: true,
        flip: None,
        speed,
    };
    s.frame(&[c(0.)], 0., false, false);
    assert!(!s.wants_clock());
    s.frame(&[], 0.11, false, false);
    assert_eq!(s.picture(id).unwrap().part.x, 0);
    s.frame(&[c(1.)], 0., false, false);
    assert!(s.wants_clock());
    s.frame(&[], 0.11, false, false);
    assert_eq!(s.picture(id).unwrap().part.x, 1);
    s.frame(&[c(0.)], 0., false, false);
    assert!(!s.wants_clock());
}
#[test]
fn testControllerClipFiresItsFirstFrameEventBeforeAdvancing() {
    let mut s = Sprites::default();
    let mut run = SpriteClip::new("run", &[0, 1], 10.);
    run.events = vec![
        SpriteEvent {
            frame: 0,
            name: "run-start".into(),
        },
        SpriteEvent {
            frame: 1,
            name: "step".into(),
        },
    ];
    let k = s.sheet(
        SpriteSheet::new("a", [1, 1], 2, vec![SpriteClip::new("idle", &[0], 0.), run]),
        [2, 1],
    );
    let id = s.insert(k).unwrap();
    assert!(s.frame(&[], 0., true, true).events.is_empty());
    let notes = &s
        .frame(
            &[SpriteCommand::Body {
                id,
                mode: Some("run"),
                walking: false,
                facing: 1.,
            }],
            0.,
            true,
            true,
        )
        .events;
    assert_eq!(notes[0].event.as_deref(), Some("run-start"));
    assert_eq!(notes[0].clip, 1);
    assert_eq!(s.picture(id).unwrap().part.x, 0);
    assert_eq!(
        s.frame(&[], 0.1, true, true).events[0].event.as_deref(),
        Some("step")
    );
}
#[test]
fn testASpriteFacesTheWayItsBodyWalks() {
    let mut s = Sprites::default();
    let k = s.sheet(
        SpriteSheet::new(
            "a",
            [2, 2],
            2,
            vec![
                SpriteClip::new("idle", &[0], 0.),
                SpriteClip::new("walk", &[1], 0.),
            ],
        ),
        [4, 2],
    );
    let id = s.insert(k).unwrap();
    s.frame(&[], 0., false, false);
    assert!(!s.picture(id).unwrap().flipped);
    s.frame(
        &[SpriteCommand::Body {
            id,
            mode: None,
            walking: true,
            facing: -1.,
        }],
        0.1,
        false,
        false,
    );
    assert!(s.picture(id).unwrap().flipped);
    assert_eq!(s.picture(id).unwrap().part.x, 2);
}
#[test]
fn testParticleSamplePreservesRGBOrderAndFade() {
    let mut p = Particles::default();
    p.spawn(1, 4, &[0x12ab34], &mut || 0.5, |_, _| [10., 20., 0., 0.]);
    let full = p.items()[0].sample();
    assert_eq!(full.rgb, 0x12ab34);
    assert!((full.alpha - 1.).abs() < 1e-6);
    p.step(p.items()[0].life - 0.3, [0.; 2], None);
    let fading = p.items()[0].sample();
    assert_eq!(fading.rgb, 0x12ab34);
    assert!((fading.alpha - 0.5).abs() < 1e-4);
}
#[test]
fn testParticleLimitsFollowTrustAndBudget() {
    for (trust, n) in [
        (Trust::Untrusted, 300),
        (Trust::User, 2000),
        (Trust::App, 6000),
    ] {
        assert_eq!(particle_limit(trust, None), n);
    }
    assert_eq!(particle_limit(Trust::App, Some(300)), 300);
    assert_eq!(particle_limit(Trust::Untrusted, Some(300)), 300);
    assert_eq!(particle_limit(Trust::App, Some(12)), 12);
}

#[test]
fn testExplicitClipAndSpriteEnd() {
    let mut s = Sprites::default();
    let k = s.sheet(
        SpriteSheet::new(
            "hero",
            [2, 2],
            2,
            vec![
                SpriteClip::new("idle", &[0], 0.),
                SpriteClip::new("jump", &[1], 10.),
            ],
        ),
        [4, 2],
    );
    let id = s.insert(k).unwrap();
    let f = s.frame(
        &[SpriteCommand::Configure {
            id,
            clip: Some("jump"),
            flip: None,
            playing: true,
            speed: 1.,
        }],
        0.,
        false,
        true,
    );
    assert_eq!(f.pictures.len(), 1);
    let p = f.pictures[0].1.unwrap();
    assert_eq!(p.part.x / 2, 1);
    assert!((p.unit.unwrap()[2] - 0.5).abs() < 1e-6);
}
#[test]
fn eventLimitAndRemovalDuringABatch() {
    let mut s = Sprites::default();
    let mut clip = SpriteClip::new("walk", &[0], 240.);
    clip.events.push(SpriteEvent {
        frame: 0,
        name: "step".into(),
    });
    let k = s.sheet(SpriteSheet::new("s", [1, 1], 1, vec![clip]), [1, 1]);
    let ids: Vec<_> = (0..64).map(|_| s.insert(k).unwrap()).collect();
    let out = s.frame(&[], 1., true, true);
    assert_eq!(out.events.len(), 16);
    assert!(out.events.iter().all(|n| n.id == ids[0]));
    let cmd: Vec<_> = ids.iter().copied().map(SpriteCommand::Remove).collect();
    let out = s.frame(&cmd, 1., true, true);
    assert!(out.events.is_empty());
    assert_eq!(out.pictures.len(), 64);
    assert!(out.pictures.iter().all(|p| p.1.is_none()));
    assert!(!s.wants_clock());
}
#[test]
fn testSpriteReturnsAfterAMissingFrame() {
    let mut s = Sprites::default();
    let k = s.sheet(
        SpriteSheet::new(
            "hero",
            [8, 8],
            2,
            vec![SpriteClip::new("run", &[0, 1], 10.)],
        ),
        [16, 8],
    );
    let id = s.insert(k).unwrap();
    s.atlas(k, [8, 8]);
    s.frame(&[], 0., false, false);
    assert!(s.picture(id).unwrap().unit.is_some());
    s.frame(&[], 0.11, false, false);
    assert!(s.picture(id).unwrap().unit.is_none());
    s.frame(&[], 0.11, false, false);
    assert_eq!(s.picture(id).unwrap().unit.unwrap()[2], 1.);
    s.atlas(k, [16, 8]);
    s.frame(&[], 0., false, false);
    assert_eq!(s.picture(id).unwrap().unit.unwrap()[2], 0.5);
}
#[test]
fn lastPoseOfEachSurvivingSpriteIsShown() {
    let mut s = Sprites::default();
    let k = s.sheet(SpriteSheet::new("s", [1, 1], 1, vec![]), [1, 1]);
    let a = s.insert(k).unwrap();
    let b = s.insert(k).unwrap();
    let p = |id, x| SpriteCommand::Pose {
        id,
        position: [x, 4.],
        rotation: [0., 1.],
        scale: 3.,
        center: [1., 2.],
    };
    assert_eq!(
        s.frame(
            &[
                p(a, 1.),
                p(b, 2.),
                p(a, 3.),
                p(b, 4.),
                SpriteCommand::Remove(a)
            ],
            0.,
            false,
            false
        )
        .poses,
        [(b, [11., 10., 0., 1.])]
    );
    assert_eq!(
        s.frame(&[p(b, 1.)], 0., false, false).poses,
        [(b, [2., 10., 0., 1.])]
    );
    assert!(s.frame(&[], 0., false, false).poses.is_empty());
}
#[test]
fn compactionPreservesLiveHandlesAndRegistrationOrder() {
    let mut sprites = Sprites::default();
    let k = sprites.sheet(SpriteSheet::new("a", [1, 1], 1, vec![]), [1, 1]);
    let ids: Vec<_> = (0..256).map(|_| sprites.insert(k).unwrap()).collect();
    sprites.frame(&[], 0., false, false);
    let commands: Vec<_> = ids
        .iter()
        .copied()
        .filter(|id| id % 4 != 0)
        .map(SpriteCommand::Remove)
        .collect();
    sprites.frame(&commands, 0., false, false);
    let next = sprites.insert(k).unwrap();
    assert!(next > ids[255]);
    for id in ids {
        assert_eq!(sprites.picture(id).is_some(), id % 4 == 0);
    }
    let pose = |id| SpriteCommand::Pose {
        id,
        position: [1., 2.],
        rotation: [1., 0.],
        scale: 1.,
        center: [0.; 2],
    };
    let frame = sprites.frame(&[pose(253), pose(252), pose(next)], 0., false, false);
    assert_eq!(
        frame.poses.iter().map(|p| p.0).collect::<Vec<_>>(),
        [252, next]
    );
}

fn check_spatial_projection(origin: Point) {
    let camera = CameraView {
        center: [600., 50.],
        size: [200., 100.],
        zoom: 1.,
    };
    let bell = SpatialSource::Body([12., 1.]);
    let lamp = SpatialSource::CameraChild {
        frame: [origin[0], origin[1], 10., 10.],
        offset: [615., 65.],
    };
    for (element, x, y) in [(bell, 100., 50.), (lamp, 120., 70.)] {
        assert!(element.contains());
        let position = element
            .position(Some(camera), 50., origin, |[x, y]| {
                [origin[0] + x, origin[1] + y]
            })
            .unwrap();
        assert!((position[0] as f64 - (origin[0] + x)).abs() <= 0.6);
        assert!((position[1] as f64 - (origin[1] + y)).abs() <= 0.6);
        assert_eq!(position[2], 0.);
    }
    assert!(!SpatialSource::Outside.contains());
    assert!(
        SpatialSource::Outside
            .position(None, 1., origin, |p| p)
            .is_none()
    );
}

#[test]
fn testSpatialAudioPositionsAreSeenThroughTheCamera() {
    check_spatial_projection([0., 0.]);
}

#[test]
fn testASoundIsHeardWhereTheCameraShowsItsBody() {
    check_spatial_projection([23., 11.]);
}
#[test]
fn testAFinishedOneShotClipPlaysAgainWhenItIsNamedAgain() {
    let mut s = Sprites::default();
    let mut attack = SpriteClip::new("attack", &[0, 1], 10.);
    attack.repeats = false;
    let k = s.sheet(SpriteSheet::new("s", [1, 1], 2, vec![attack]), [2, 1]);
    let id = s.insert(k).unwrap();
    let c = |clip| SpriteCommand::Configure {
        id,
        clip,
        playing: true,
        flip: None,
        speed: 1.,
    };
    s.frame(&[c(Some("attack"))], 0., false, false);
    s.frame(&[], 1., false, false);
    assert_eq!(s.picture(id).unwrap().part.x, 1);
    s.frame(&[c(None)], 0., false, false);
    s.frame(&[c(Some("attack"))], 0., false, false);
    assert_eq!(s.picture(id).unwrap().part.x, 0);
}
