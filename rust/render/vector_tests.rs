use super::*;
use loom_render::{
    bindings::{Content, Instance, Prepared},
    vector::{VectorClip, VectorDrawing, VectorLimits, VectorNode, VectorPaint, VectorPicture},
};

struct Artwork(VectorPicture<'static>);

impl Bindings for Artwork {
    fn vector_source(&self, _: &DisplayLayer) -> Option<(&[VectorPicture<'_>], Trust)> {
        Some((std::slice::from_ref(&self.0), Trust::App))
    }
}

fn vector_image(presenter: &mut Presenter, artwork: &Artwork, revision: Revision) -> std::sync::Arc<gpui::RenderImage> {
    let frame = Frame { x: 0., y: 0., width: 8., height: 8. };
    let mut display = Display::default();
    display.layers.push(DisplayLayer { instance: 0, element: 0, frame, clip: frame, opacity: 1., ops: 0 });
    display.ops.push(Op::Vector { frame, picture: 0, color: [1.; 4], tint: None });
    let surface = Surface { width: 8., height: 8., scale: 1., effects: true };
    presenter.update(surface, revision, RuntimeFrame { display: &display, resources: artwork }).unwrap();
    let [item] = presenter.scene.as_ref().unwrap().items() else { panic!("expected one composited vector") };
    let Shape::Image(draw) = &item.shape else { panic!("expected a vector picture") };
    draw.data.clone()
}

fn vector_pixels(source: VectorPicture<'static>) -> Vec<u8> {
    let revision = Revision { session: 1, resources: 1, display: 1 };
    vector_image(&mut Presenter::default(), &Artwork(source), revision).as_bytes(0).unwrap().to_vec()
}

fn overlapping_fills() -> VectorPicture<'static> {
    let group = |opacity| VectorNode { is_group: true, end: 4, opacity, ..Default::default() };
    let fill = |end, point_start, color, fill_opacity| VectorNode {
        end, verb_count: 5, point_start, fill: VectorPaint::Color(color), fill_opacity, ..Default::default()
    };
    let mut source = VectorPicture {
        view_box: [0., 0., 8., 8.],
        verbs: vec![0, 1, 1, 1, 4].into(),
        nodes: vec![group(0.6), group(0.7), fill(3, 0, 0xff0000ff, 1.), fill(4, 8, 0x0000ffff, 0.8)].into(),
        ..Default::default()
    };
    for p in [0., 0., 6., 0., 6., 8., 0., 8., 2., 0., 8., 0., 8., 8., 2., 8.] {
        source.points.push(p);
    }
    source
}

#[test]
fn vector_picture_reuses_pixels_until_the_resource_changes_in_place() {
    let mut presenter = Presenter::default();
    let mut art = Artwork(overlapping_fills());
    let mut revision = Revision { session: 1, display: 1, resources: 1 };
    let first = vector_image(&mut presenter, &art, revision);
    revision.display += 1;
    let same = vector_image(&mut presenter, &art, revision);
    assert!(std::sync::Arc::ptr_eq(&first, &same));
    let address = art.0.nodes.as_ptr();
    art.0.nodes.to_mut()[2].fill = VectorPaint::Color(0x00ff00ff);
    assert_eq!(art.0.nodes.as_ptr(), address);
    revision.resources += 1;
    let changed = vector_image(&mut presenter, &art, revision);
    assert_eq!(&first.as_bytes(0).unwrap()[..4], &[0, 0, 107, 107]);
    assert_eq!(&changed.as_bytes(0).unwrap()[..4], &[0, 107, 0, 107]);
}

#[test]
fn vector_picture_fades_the_overlap_once_per_group() {
    let pixels = vector_pixels(overlapping_fills());
    assert_eq!(&pixels[0..4], &[0, 0, 107, 107]);
    assert_eq!(&pixels[16..20], &[86, 0, 22, 107]);
    assert_eq!(&pixels[28..32], &[86, 0, 0, 86]);
}

#[test]
fn vector_picture_clips_a_filled_path_before_painting_its_sibling() {
    let mut source = VectorPicture {
        view_box: [0., 0., 8., 8.],
        verbs: vec![0, 1, 1, 4, 0, 1, 1, 1, 4, 0, 1, 1, 1, 4].into(),
        nodes: vec![
            VectorNode { end: 1, verb_count: 4, clip: 0, ..Default::default() },
            VectorNode { end: 2, verb_count: 4, transform: 0, ..Default::default() },
        ].into(),
        clips: vec![VectorClip { start: 0, end: 1, transform: -1, is_user_space: true }].into(),
        clip_nodes: vec![VectorNode {
            end: 1, verb_start: 4, verb_count: 10, point_start: 6, is_even_odd: true, ..Default::default()
        }].into(),
        ..Default::default()
    };
    for p in [0., 0., 8., 0., 0., 8., 0., 0., 8., 0., 8., 8., 0., 8., 2., 2., 6., 2., 6., 6., 2., 6.] {
        source.points.push(p);
    }
    for p in [0.25, 0., 0., 0.25, 3., 3.] {
        source.transforms.push(p);
    }
    let pixels = vector_pixels(source);
    let alpha = |x: usize, y: usize| pixels[4 * (y * 8 + x) + 3];
    assert_eq!([alpha(1, 1), alpha(2, 2), alpha(3, 3), alpha(6, 6)], [255, 0, 255, 0]);
}

#[test]
#[ignore = "requires Swift vector captures from proof/vectors"]
fn swift_vectors_match_rust() {
    let _guard = media::tests::exclusive();
    let dir = PathBuf::from(std::env::var_os("LOOM_SWIFT_RENDER_SHOTS").unwrap());
    let frame = Frame {
        x: 8.,
        y: 6.,
        width: 80.,
        height: 60.,
    };
    let full = Frame {
        x: 0.,
        y: 0.,
        width: 96.,
        height: 72.,
    };
    let mut display = Display::default();
    let current = [51. / 255., 153. / 255., 68. / 255., 1.];
    display.layers.push(DisplayLayer {
        element: 0,
        instance: 0,
        clip: full,
        frame: full,
        opacity: 1.,
        ops: 0,
    });
    display.ops.push(Op::Fill {
        frame: full,
        color: [38. / 255., 51. / 255., 68. / 255., 1.],
        radius: 0.,
        ellipse: false,
    });
    display.ops.push(Op::Vector {
        frame,
        picture: 0,
        color: current,
        tint: None,
    });
    let instances = [Instance {
        content: Content::Vector {
            picture: 0,
            drawing: 0,
        },
        ..Default::default()
    }];
    let mut differences = Vec::new();
    for scale in [1., 1.5, 2.] {
        let mut capture = Capture::open(96., 72., scale).unwrap();
        for index in 0..12 {
            let bytes = std::fs::read(dir.join(format!("vector-{index}.bin"))).unwrap();
            let vector = VectorPicture::decode(&bytes, &VectorLimits::APP).unwrap();
            let drawing = VectorDrawing::new(&vector, frame, current, None, Trust::App).unwrap();
            let prepared = Prepared {
                instances: &instances,
                drawings: &[drawing.list()],
                ..Default::default()
            };
            let input = RuntimeFrame {
                display: &display,
                resources: &prepared,
            };
            let revision = Revision {
                session: index + 1,
                display: 0,
                resources: 0,
            };
            let candidate = capture.render(revision, input).unwrap().unwrap();
            let name = format!("vectors-{index}-{scale}.png");
            let expected = image::open(dir.join(&name)).unwrap().into_rgba8();
            assert_eq!(candidate.dimensions(), expected.dimensions());
            let different = candidate
                .pixels()
                .zip(expected.pixels())
                .filter(|(a, b)| a != b)
                .count();
            if different != 0 {
                differences.push((name, different));
            }
        }
    }
    assert!(differences.is_empty(), "{differences:?}");
}
