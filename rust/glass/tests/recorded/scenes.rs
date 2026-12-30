use super::outline::rect;
use super::{Tokens, ds, flag, joined};
use loom_glass::control_scenes;
use loom_glass::displacement::Displacement;
use loom_glass::rect_ops;
use loom_glass::segments::SegmentSize;
use loom_glass::tab_lens::TabLens;
use loom_glass::{CaptureFormat, Number, Scene, Size, Snap};

fn rgba(c: &loom_glass::Rgba) -> [f64; 4] {
    [c.r, c.g, c.b, c.a]
}

pub fn dump(s: &Scene) -> String {
    let mut names: Vec<&str> = Number::ALL
        .iter()
        .filter(|&&n| n != Number::BackdropClarity)
        .map(|n| n.name())
        .collect();
    names.sort_unstable();
    let mut out = vec![
        ds(&[s.canvas.width, s.canvas.height]),
        ds(&[s.scale, s.backdrop_scale, s.margin_width, s.smoothness]),
        s.elements.len().to_string(),
    ];
    for e in &s.elements {
        out.push(format!(
            "{} {}",
            ds(&[
                e.frame.x,
                e.frame.y,
                e.frame.width,
                e.frame.height,
                e.corner_radius,
                e.gradient_ovalization,
                e.stretch.width,
                e.stretch.height
            ]),
            flag(e.continuous)
        ));
    }
    let numbers: Vec<f64> = names.iter().map(|name| s.inputs.num_named(name)).collect();
    out.push(ds(&numbers));
    for key in [
        "BleedColorMatrixFillColor",
        "FaceColorMatrixFillColor",
        "ShadowColorMatrixFillColor",
    ] {
        out.push(match s.inputs.color(key) {
            Some(c) => format!("1 {}", ds(&rgba(&c))),
            None => "0".into(),
        });
    }
    out.push(match s.inputs.shadow_offset {
        Some(p) => format!("1 {}", ds(&[p.x, p.y])),
        None => "0".into(),
    });
    out.push(match &s.rim {
        Some(r) => {
            let mut v = vec![
                r.key_angle,
                r.fill_angle,
                r.key_spread,
                r.fill_spread,
                r.key_height,
                r.fill_height,
                r.key_amount,
                r.fill_amount,
                r.curvature,
                r.diffuse_amount_scale,
                r.diffuse_height_scale,
                r.diffuse_spread_scale,
            ];
            v.extend(rgba(&r.key_color));
            v.extend(rgba(&r.fill_color));
            v.push(r.opacity);
            v.extend(r.matrix);
            v.push(r.clamp);
            format!("1 {}", ds(&v))
        }
        None => "0".into(),
    });
    out.push(match &s.tint {
        Some(t) => {
            let mut v = t.matrix.to_vec();
            v.extend([t.clamp, t.fill_offset]);
            v.extend(t.distances);
            v.extend(t.alphas);
            v.extend(t.bezier);
            format!("1 {}", ds(&v))
        }
        None => "0".into(),
    });
    out.push(match &s.foreground {
        Some(f) => format!(
            "1 {}",
            ds(&[
                f.refraction_amount,
                f.refraction_height,
                f.refraction_offset,
                f.refraction_angle,
                f.aberration_amount,
                f.aberration_height,
                f.aberration_offset,
                f.aberration_angle,
                f.edge_start,
                f.edge_end,
                f.edge_opacity_start,
                f.edge_opacity_end
            ])
        ),
        None => "0".into(),
    });
    let o = &s.render_options;
    let snap = match o.capture_snap {
        Snap::None => "none".to_string(),
        Snap::Nearest => "nearest".to_string(),
        Snap::Down(1.0) => "down".to_string(),
        Snap::Down(k) => format!("down{k}"),
    };
    let format = match o.pyramid_capture_format {
        CaptureFormat::Auto => "auto",
        CaptureFormat::Eight => "8",
        CaptureFormat::Half => "16f",
    };
    out.push(format!(
        "{} {}{} {} {snap} {format}",
        ds(&[
            o.target_gamma,
            o.pyramid_reach,
            o.pyramid_extra_outset,
            o.headroom,
            o.pyramid_apron_k
        ]),
        flag(o.pyramid_covers_stretch),
        flag(o.pyramid_y_up),
        o.pyramid_edge_mode
    ));
    out.push(match &s.shape_transform {
        Some(t) => format!(
            "1 {}",
            ds(&[t.origin.x, t.origin.y, t.scale.width, t.scale.height])
        ),
        None => "0".into(),
    });
    out.push(ds(&[s.origin_px.x, s.origin_px.y]));
    out.join(" ")
}

pub fn dump_displacement(x: Option<&Displacement>) -> String {
    match x {
        Some(x) => format!(
            "{} {} {}",
            dump(&x.scene),
            ds(&[
                rect_ops::min_x(x.lens),
                rect_ops::min_y(x.lens),
                rect_ops::width(x.lens),
                rect_ops::height(x.lens),
                x.height,
                f64::from(x.amount),
                f64::from(x.flex)
            ]),
            flag(x.inside)
        ),
        None => "nil".into(),
    }
}

fn or_nil(scene: Option<Scene>) -> String {
    scene.map_or_else(|| "nil".into(), |scene| dump(&scene))
}

pub fn controls(t: &mut Tokens) -> String {
    let index = t.int() as usize;
    let frame = rect(t);
    let canvas = Size::new(t.double(), t.double());
    let lens = control_scenes::lens(frame, canvas, t.double());
    let names = control_scenes::NAMES;
    let name = names.get(index % (names.len() + 1)).unwrap_or(&"missing");
    let mut platters = Vec::new();
    for dark in [true, false] {
        for size in [
            SegmentSize::Large,
            SegmentSize::Regular,
            SegmentSize::ExtraLarge,
        ] {
            for key in [true, false] {
                platters.push(or_nil(control_scenes::segment_platter(size, dark, key)));
            }
        }
    }
    [
        or_nil(control_scenes::scene(name)),
        or_nil(lens),
        platters.join("|"),
    ]
    .join(" ; ")
}

pub fn tab_lens(t: &mut Tokens) -> String {
    let frame = rect(t);
    let size = Size::new(t.double(), t.double());
    let lens = TabLens::new(frame, size, t.double(), t.double());
    let canvas = Size::new(t.double(), t.double());
    let scale = t.double();
    let origin = [t.int(), t.int()];
    let extent = [t.int(), t.int()];
    let ints = |values: [i64; 4]| values.map(|value| value.to_string()).join(",");
    let edges = lens.missed_edges(scale, origin, extent);
    let icons = lens.icons(canvas, scale);
    let (drop, blur, opacity) = lens.inner_shadow();
    [
        or_nil(lens.scene(canvas, scale)),
        dump_displacement(lens.backdrop(canvas, scale).as_ref()),
        joined(icons.iter().map(|icon| dump_displacement(Some(icon))), "|"),
        ints(TabLens::whole_pixels(lens.rect, scale)),
        joined(edges.into_iter().map(ints), "/"),
        ds(&[
            lens.full_height,
            lens.icon_opacity(),
            lens.magnification(),
            drop,
            blur,
            opacity,
        ]),
    ]
    .join(" ; ")
}
