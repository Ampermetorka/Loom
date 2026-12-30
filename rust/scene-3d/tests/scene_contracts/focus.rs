use super::*;
use loom_raster_3d::Scene;

fn picture(blur: f32, letters: bool) -> Arc<Draw> {
    let mut scene = Scene::default();
    scene.view.ascii = letters;
    let shot = Shot {
        size: [1100, 700],
        tilt: Some([0.5, 0.2, blur, 2.]),
        ascii: letters.then(|| metal::Ascii {
            size: [550, 350],
            cells: [92, 35],
            uniforms: [[0.; 4]; 55],
            finds_edges: true,
            letters: metal::Sheet::new([6, 10], 1, 1, vec![255; 60]).unwrap(),
            fine: None,
        }),
        moves: false,
    };
    let draw = Frames::default().draw(&scene, &shot).unwrap().clone();
    metal::check(draw.commands(), draw.bytes().len(), draw.resources()).unwrap();
    draw
}

#[test]
fn the_blur_pyramid_leaves_the_focus_band_out_of_both_edge_passes() {
    for (blur, count) in [(0., 0), (3., 3), (6., 4), (12., 5), (24., 6)] {
        let view = picture(blur, false);
        assert!(matches!(view.commands()[0],Command::Surface{is_read,..} if is_read==(blur>0.)));
        let sizes: Vec<_> = view
            .commands()
            .iter()
            .filter_map(|command| match command {
                Command::Target {
                    size,
                    samples: 1,
                    is_passing: false,
                    ..
                } if (2..1100).contains(&size[0]) => Some(*size),
                _ => None,
            })
            .collect();
        assert_eq!(
            sizes,
            [
                [550, 350],
                [275, 175],
                [138, 88],
                [69, 44],
                [35, 22],
                [18, 11]
            ][..count]
        );
        let edges: Vec<_> = view
            .commands()
            .iter()
            .filter_map(|command| match command {
                Command::Scissor {
                    width: 1100,
                    top,
                    height,
                    ..
                } => Some([*top, *top + *height]),
                _ => None,
            })
            .collect();
        if blur == 0. {
            assert!(edges.is_empty());
        } else {
            assert_eq!(edges, [[0, 212], [489, 700]]);
        }
    }
}

#[test]
fn when_both_passes_are_requested_the_blur_reads_the_finished_letters() {
    let off = picture(0., true);
    let on = picture(6., true);
    let last_letter = |draw: &Draw| {
        draw.commands()
            .iter()
            .rposition(|c| matches!(c, Command::Texture { .. }))
            .unwrap()
    };
    let at = last_letter(&on);
    assert_eq!(at, last_letter(&off));
    let levels = on.commands()[at + 1..]
        .iter()
        .filter(|c| matches!(c, Command::Target { .. }))
        .count();
    assert_eq!(levels, 4);
    assert!(
        off.commands()[at + 1..]
            .iter()
            .all(|c| !matches!(c, Command::Target { .. }))
    );
    assert_eq!(
        on.commands()
            .iter()
            .filter(|c| matches!(c, Command::Scissor { .. }))
            .count(),
        8
    );
}

#[test]
fn the_double_scale_window_releases_all_blur_passes_when_focus_is_disabled() {
    let scene = Scene::default();
    let mut frames = Frames::default();
    let mut shot = Shot {
        size: [2200, 1400],
        ..Default::default()
    };
    let baseline = frames.draw(&scene, &shot).unwrap().clone();
    let levels = [
        [1100, 700],
        [550, 350],
        [275, 175],
        [138, 88],
        [69, 44],
        [35, 22],
    ];
    for (radius, count) in [(6., 4), (3., 3), (12., 5), (24., 6)] {
        let (focus, band) = if radius == 24. {
            (0.5, 0.)
        } else {
            (0.55, 0.12)
        };
        shot.tilt = Some([focus, band, radius, 2.]);
        let draw = frames.draw(&scene, &shot).unwrap();
        let targets = draw
            .commands()
            .iter()
            .filter_map(|command| match command {
                Command::Target {
                    samples: 1,
                    size,
                    is_passing: false,
                    ..
                } if size[0] > 1 => Some(*size),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(targets, levels[..count]);
        assert_ne!(draw.pipelines() & !baseline.pipelines(), 0);
        shot.tilt = None;
        let off = frames.draw(&scene, &shot).unwrap();
        assert_eq!(off.commands(), baseline.commands());
        assert_eq!(off.bytes(), baseline.bytes());
        assert_eq!(off.pipelines(), baseline.pipelines());
    }
}
