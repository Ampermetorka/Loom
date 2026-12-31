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

#[test]
fn a_window_overlay_asks_for_frames_only_while_its_picture_flies() {
    use crate::desktop::window::tests::text_page_config;
    use loom_compiler::{Options, Trust, libraries::Libraries};

    let source = r#"import effects
        on fly() { effects.fly("frames:status:still", [12, 28, 16, 16], "target", ["duration": 1, "elevation": 0]) }
        ZStack(alignment: .topLeading) {
            VStack(spacing: 0) {
                Spacer().frame(width: 16, height: 16).id("target")
            }.padding(top: 28, leading: 140)
        }.fillWidth().fillHeight()"#;
    let options = Options { trust: Trust::App, prelude: None, libraries: &Libraries::standard(), resolver: None, source_id: None, lints: false, pixels: false };
    let document = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
    let config = text_page_config(1., 4096 | 4194304, "", &[]);
    let page = loom_bridge::loom_page_open(document.as_ptr(), document.len(), 2, config.as_ptr(), config.len());
    assert_eq!(page.state, 0);
    let id = page.id;

    let int = |n: i64| [vec![3], n.to_le_bytes().to_vec()].concat();
    let number = |n: f64| [vec![4], n.to_le_bytes().to_vec()].concat();
    let text = |s: &str| [vec![5], (s.len() as u32).to_le_bytes().to_vec(), s.as_bytes().to_vec()].concat();
    let list = |items: &[Vec<u8>]| [vec![6], (items.len() as u32).to_le_bytes().to_vec(), items.concat()].concat();
    let advance = |packet: &[u8]| {
        let reply = loom_bridge::loom_page_advance(id, packet.as_ptr(), packet.len());
        assert_eq!(reply.state, 0);
        if reply.id != 0 { assert!(loom_bridge::loom_bridge_free(reply.id)); }
    };
    let tick = |time: f64| advance(&[b"LPI0".as_slice(), &time.to_le_bytes()].concat());
    let wake = |query: &str, time| {
        let request = [b"LPI1".to_vec(), list(&[text(query), number(time)])].concat();
        let reply = loom_bridge::loom_page_observe(id, request.as_ptr(), request.len());
        if reply.state == 1 {
            assert_eq!(reply.reason, 5);
            return None;
        }
        assert_eq!(reply.state, 0, "{query} at {time}");
        let mut wait = [0; 8];
        let present = loom_bridge::loom_bridge_read(reply.id, wait.as_mut_ptr(), wait.len());
        assert!(loom_bridge::loom_bridge_free(reply.id));
        present.then(|| f64::from_le_bytes(wait))
    };
    let picture_x = || loom_bridge::with_page_snapshot(id, |page| page.effects.first().map(|effect| effect.frame_at(page.frame_seconds).x)).unwrap();

    let binding = list(&[text("effects.fly"), int(1), int(0), int(3), int(4)]);
    advance(&[b"LPS1LPI1".to_vec(), list(&[text("bindings"), list(&[binding])])].concat());
    tick(10.);
    assert_eq!(wake("frameWake", 10.), None);
    assert_eq!(wake("nextWake", 10.), None);
    assert_eq!(picture_x(), None);

    let event = list(&[int(1), text("fly"), list(&[])]);
    advance(&[b"LPS1LPI1".to_vec(), list(&[text("send"), number(10.), event])].concat());
    assert_eq!(loom_bridge::with_page_snapshot(id, |page| page.display.drawing().is_none()), Some(true));
    let mut x = picture_x().unwrap();
    let mut now = 10.;
    while now < 11. {
        let wait = wake("frameWake", now).expect("the overlay needs its next frame");
        assert!(0. < wait && wait <= 1. / 60. + 1e-12);
        assert_eq!(wake("nextWake", now), Some(wait));
        now += wait;
        tick(now);
        if now < 11. {
            let next = picture_x().unwrap();
            assert!(next > x, "the picture did not move at {now}");
            x = next;
        }
    }
    assert_eq!(picture_x(), None);
    assert_eq!(wake("frameWake", now), None);
    assert_eq!(wake("nextWake", now), None);
    assert!(loom_bridge::loom_bridge_free(id));
}
