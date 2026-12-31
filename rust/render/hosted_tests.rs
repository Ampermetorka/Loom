use super::*;
use loom_render::{bindings::Prepared, runtime::HostedPage};

fn display(frames: &[Frame], colors: &[Option<[f64; 4]>]) -> Display {
    let mut d = Display::default();
    let clip = Frame {
        x: 0.,
        y: 0.,
        width: 96.,
        height: 72.,
    };
    for (index, (&f, color)) in frames.iter().zip(colors).enumerate() {
        d.layers.push(DisplayLayer {
            element: index as u32,
            instance: index as u32,
            frame: f,
            clip,
            opacity: 1.,
            ops: d.ops.len() as u32,
        });
        if let Some(color) = color {
            d.ops.push(Op::Fill {
                frame: f,
                color: *color,
                radius: 0.,
                ellipse: false,
            });
        }
    }
    d
}

#[test]
fn hosted_page_paints_between_its_siblings_in_local_coordinates() {
    let _guard = media::tests::exclusive();
    let viewport = Frame {
        x: 0.,
        y: 0.,
        width: 96.,
        height: 72.,
    };
    let pane = Frame {
        x: 10.,
        y: 16.,
        width: 42.,
        height: 30.,
    };
    let front = Frame {
        x: 20.,
        y: 19.,
        width: 10.,
        height: 12.,
    };
    let base = [0., 0., 1., 1.];
    let green = [0., 1., 0., 1.];
    let red = [1., 0., 0., 1.];
    let outer = display(&[viewport, pane, front], &[Some(base), None, Some(red)]);
    let child = display(&[viewport], &[Some(green)]);
    let hosts = [HostedPage {
        instance: 1,
        page: RuntimeFrame {
            display: &child,
            resources: &(),
        },
    }];
    let prepared = Prepared {
        hosted: &hosts,
        ..Default::default()
    };
    let input = RuntimeFrame {
        display: &outer,
        resources: &prepared,
    };
    let flat = display(
        &[viewport, pane, front],
        &[Some(base), Some(green), Some(red)],
    );
    let rev = Revision {
        session: 1,
        display: 1,
        resources: 1,
    };
    for scale in [1., 1.5, 2.] {
        let mut a = Capture::open(96., 72., scale).unwrap();
        let mut b = Capture::open(96., 72., scale).unwrap();
        let shot = a.render(rev, input).unwrap().unwrap();
        assert!(shot == b.render(rev, &flat).unwrap().unwrap());
        assert!(a.render(rev, input).unwrap().is_none());
        assert!(a.expose().unwrap() == shot);
    }
}

#[test]
fn a_hosted_page_draws_its_effect_in_local_coordinates_until_it_ends() {
    let _guard = media::tests::exclusive();
    let viewport = Frame { x: 0., y: 0., width: 96., height: 72. };
    let pane = Frame { x: 10., y: 16., width: 42., height: 30. };
    let effect = Frame { x: 4., y: 6., width: 8., height: 8. };
    let outer = display(&[viewport, pane], &[Some([0., 0., 1., 1.]), None]);
    let child = display(&[viewport], &[Some([0., 1., 0., 1.])]);
    let decoded = resources::DecodedPicture::rgba(1, 1, &[255, 0, 0, 255]).unwrap();
    let pictures = [Picture {
        handle: decoded.handle().unwrap(),
        time: 0.,
        shape: BoxShape { frame: effect, ..Default::default() },
        image: effect,
        tint: None,
        opacity: 1.,
        grows: 0.,
    }];
    let mut capture = Capture::open(96., 72., 1.).unwrap();
    for (index, pictures) in [pictures.as_slice(), &[]].into_iter().enumerate() {
        let child_resources = Prepared { departing_pictures: pictures, ..Default::default() };
        let hosts = [HostedPage { instance: 1, page: RuntimeFrame { display: &child, resources: &child_resources } }];
        let outer_resources = Prepared { hosted: &hosts, ..Default::default() };
        let input = RuntimeFrame { display: &outer, resources: &outer_resources };
        let revision = Revision { session: 1, display: 1, resources: index as u64 + 1 };
        let frame = capture.render(revision, input).unwrap().unwrap();
        assert_eq!(frame.get_pixel(6, 8).0, [0, 0, 255, 255]);
        assert_eq!(frame.get_pixel(16, 24).0, if index == 0 { [255, 0, 0, 255] } else { [0, 255, 0, 255] });
    }
}
