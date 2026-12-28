#![forbid(unsafe_code)]

use loom_render::{
    Frame,
    list::{Command, Error, Layer, Surface},
    runtime::{Bindings, Display},
    scene_drawing::SceneDrawing,
    software::paint,
};
use loom_runtime::display::{
    Cap, Command as Item, Effect, Join, MaskKind, MaskOperand, Scene, Shell, Step, TextReveal,
};

struct Resources;
impl Bindings for Resources {}

struct RevealResources<'a> {
    bands: Option<&'a [Frame]>,
}

impl Bindings for RevealResources<'_> {
    fn reveal_bands(&self, _instance: u32) -> Result<Option<&[Frame]>, Error> {
        Ok(self.bands)
    }
}

fn alpha_at(pixels: &[u8], width: usize, x: usize, y: usize) -> u8 {
    pixels[(y * width + x) * 4 + 3]
}

#[test]
fn nested_path_stencils_keep_the_outer_content_split() {
    let frame = Frame {
        x: 12.,
        y: 5.,
        width: 64.,
        height: 32.,
    };
    let mut scene = Scene::default();
    scene.masks.push(MaskOperand::Path {
        trim: None,
        data: "M0 0L24 16L8 6Z".into(),
        outline: vec![],
        stroke: 0.,
        cap: Cap::Butt,
        join: Join::Miter,
        even_odd: true,
    });
    let mask = |kind, end, stencil| Step::Group {
        effect: Effect::Mask {
            kind,
            bounds: frame,
            operand: 0,
            stencil,
        },
        end,
    };
    let fill = Step::Fill {
        shell: Shell {
            frame,
            radii: [0.; 4],
            smooth: false,
        },
        color: [1.; 4],
    };
    scene.commands = [
        mask(MaskKind::Content, 4, 3),
        mask(MaskKind::Path, 3, u32::MAX),
        fill,
        fill,
    ]
    .map(|step| Item {
        element: 0,
        instance: 0,
        step,
    })
    .into();
    let drawing = SceneDrawing::new(&scene, frame, &Resources, &Display::default()).unwrap();
    let list = drawing.list();
    assert!(matches!(
        list.layers,
        [
            Layer::Mask { content: 3, .. },
            Layer::Mask { content: 1, .. }
        ]
    ));
    assert!(matches!(
        list.commands,
        [
            Command::Group { children: 4, .. },
            Command::Group { children: 2, .. },
            Command::Quad(_),
            Command::Path(_),
            Command::Quad(_)
        ]
    ));
    assert_eq!(list.paths[0].transform.tx, frame.x);
}
#[test]
fn stroked_path_stencils_only_keep_the_sampled_span() {
    let frame = Frame { x: 8., y: 12., width: 40., height: 40. };
    let mut scene = Scene::default();
    let fill = Step::Fill { shell: Shell { frame, radii: [0.; 4], smooth: false }, color: [1.; 4] };
    scene.commands = [
        Step::Group {
            effect: Effect::Mask { kind: MaskKind::Path, bounds: frame, operand: 0, stencil: u32::MAX },
            end: 2,
        },
        fill,
    ].map(|step| Item { element: 0, instance: 0, step }).into();

    for (trim, points) in [
        ([0.25, 0.75], &[5., 4., 15., 4.][..]),
        ([0.0, 0.0], &[][..]),
    ] {
        scene.masks = vec![MaskOperand::Path {
            trim: Some(trim),
            data: "M0 4 L20 4".into(),
            outline: vec![],
            stroke: 2.,
            cap: Cap::Butt,
            join: Join::Miter,
            even_odd: false,
        }];
        let display = SceneDrawing::new(&scene, frame, &Resources, &Display::default()).unwrap();
        assert_eq!(display.list().coordinates, points);
    }
}

#[test]
fn outlined_path_stencils_union_and_cut_even_odd_rings() {
    let frame = Frame { x: 0., y: 0., width: 32., height: 32. };
    let surface = Surface { width: 32., height: 32., scale: 1., effects: true };
    let fill = Step::Fill { shell: Shell { frame, radii: [0.; 4], smooth: false }, color: [1., 0., 0., 1.] };
    let mut scene = Scene::default();
    scene.commands = [
        Step::Group {
            effect: Effect::Mask { kind: MaskKind::Path, bounds: frame, operand: 0, stencil: u32::MAX },
            end: 2,
        },
        fill,
    ].map(|step| Item { element: 0, instance: 0, step }).into();

    scene.masks = vec![MaskOperand::Path {
        trim: None,
        data: "M4 16 L28 16".into(),
        outline: vec![4., 14.],
        stroke: 0.,
        cap: Cap::Butt,
        join: Join::Miter,
        even_odd: false,
    }];
    let union_drawing = SceneDrawing::new(&scene, frame, &Resources, &Display::default()).unwrap();
    assert_eq!(union_drawing.list().paths.len(), 2);
    let union_image = paint(surface, union_drawing.list(), &union_drawing.content).unwrap();
    assert_eq!(alpha_at(union_image.bgra(), 32, 16, 16), 255);
    assert_eq!(alpha_at(union_image.bgra(), 32, 16, 11), 255);
    assert_eq!(alpha_at(union_image.bgra(), 32, 16, 4), 0);

    scene.masks = vec![MaskOperand::Path {
        trim: None,
        data: "M4 16 L28 16".into(),
        outline: vec![6., 10., 14., 10.],
        stroke: 0.,
        cap: Cap::Butt,
        join: Join::Miter,
        even_odd: true,
    }];
    let ring_drawing = SceneDrawing::new(&scene, frame, &Resources, &Display::default()).unwrap();
    assert_eq!(ring_drawing.list().paths.len(), 2);
    let ring_image = paint(surface, ring_drawing.list(), &ring_drawing.content).unwrap();
    assert_eq!(alpha_at(ring_image.bgra(), 32, 16, 16), 0);
    assert_eq!(alpha_at(ring_image.bgra(), 32, 16, 11), 255);
    assert_eq!(alpha_at(ring_image.bgra(), 32, 16, 21), 255);
    assert_eq!(alpha_at(ring_image.bgra(), 32, 16, 4), 0);

    scene.masks = vec![MaskOperand::Path {
        trim: None,
        data: "M4 16 L28 16".into(),
        outline: vec![8., 8.],
        stroke: 0.,
        cap: Cap::Butt,
        join: Join::Miter,
        even_odd: true,
    }];
    let empty_drawing = SceneDrawing::new(&scene, frame, &Resources, &Display::default()).unwrap();
    assert!(empty_drawing.list().paths.is_empty());
    let empty_image = paint(surface, empty_drawing.list(), &empty_drawing.content).unwrap();
    assert!(empty_image.bgra().iter().all(|&b| b == 0));
}

#[test]
fn text_reveal_groups_clip_or_mask_to_revealed_bands() {
    let viewport = Frame { x: 0., y: 0., width: 32., height: 24. };
    let frame = Frame { x: 4., y: 2., width: 24., height: 20. };
    let surface = Surface { width: 32., height: 24., scale: 1., effects: true };
    let mut scene = Scene::default();
    scene.commands = [
        Step::Group {
            effect: Effect::TextReveal {
                frame,
                reveal: TextReveal { from: 0., to: 10., progress: 0.5 },
            },
            end: 2,
        },
        Step::Fill {
            shell: Shell { frame, radii: [0.; 4], smooth: false },
            color: [0., 1., 0., 1.],
        },
    ].map(|step| Item { element: 0, instance: 7, step }).into();

    let passthrough = SceneDrawing::new(&scene, viewport, &RevealResources { bands: None }, &Display::default()).unwrap();
    let passthrough_img = paint(surface, passthrough.list(), &passthrough.content).unwrap();
    assert_eq!(alpha_at(passthrough_img.bgra(), 32, 10, 6), 255);
    assert_eq!(alpha_at(passthrough_img.bgra(), 32, 10, 16), 255);

    let hidden = SceneDrawing::new(&scene, viewport, &RevealResources { bands: Some(&[]) }, &Display::default()).unwrap();
    let hidden_img = paint(surface, hidden.list(), &hidden.content).unwrap();
    assert!(hidden_img.bgra().iter().all(|&b| b == 0));

    let single_band = [Frame { x: 2., y: 2., width: 10., height: 6. }];
    let single = SceneDrawing::new(&scene, viewport, &RevealResources { bands: Some(&single_band) }, &Display::default()).unwrap();
    assert!(matches!(single.list().layers, [Layer::Clip(_)]));
    let single_img = paint(surface, single.list(), &single.content).unwrap();
    assert_eq!(alpha_at(single_img.bgra(), 32, 10, 6), 255);
    assert_eq!(alpha_at(single_img.bgra(), 32, 10, 16), 0);

    let two_bands = [
        Frame { x: 0., y: 0., width: 20., height: 6. },
        Frame { x: 0., y: 12., width: 10., height: 6. },
        Frame { x: 0., y: 18., width: 0., height: 2. },
    ];
    let multi = SceneDrawing::new(&scene, viewport, &RevealResources { bands: Some(&two_bands) }, &Display::default()).unwrap();
    assert!(matches!(multi.list().layers, [Layer::Mask { content: 1, .. }]));
    let multi_img = paint(surface, multi.list(), &multi.content).unwrap();
    assert_eq!(alpha_at(multi_img.bgra(), 32, 18, 4), 255);
    assert_eq!(alpha_at(multi_img.bgra(), 32, 10, 10), 0);
    assert_eq!(alpha_at(multi_img.bgra(), 32, 10, 16), 255);
    assert_eq!(alpha_at(multi_img.bgra(), 32, 18, 16), 0);
}

