use super::builder::recipe;
use super::outline::{point, rect, rect_words, step};
use super::{Tokens, d, ds, flag, floats, joined, shown};
use loom_glass::frame_grid::FrameGrid;
use loom_glass::layout::BACKDROP_CLARITY;
use loom_glass::lens::SegmentedLens;
use loom_glass::lens_motion::LensSprings;
use loom_glass::press::{Press, PressState};
use loom_glass::rect_ops;
use loom_glass::sdf;
use loom_glass::segments::{SegmentSize, SegmentedLayout};
use loom_glass::spring::{Spring, SpringValue};
use loom_glass::tab_ink;
use loom_glass::tint_rule;
use loom_glass::{
    Capture, CaptureFormat, Foreground, PyramidPlan, Recipe, Rgba, ShapeTransform, Snap,
    blur_fill_opacities, flags, hdr_factor, pack, pack_foreground, pack_rim, pack_tint, sdf_args,
    shadow_vibrancy_contribution,
};
use loom_glass::{Point, Rect, Size};

fn point_words(point: Point) -> String {
    ds(&[point.x, point.y])
}

fn size(t: &mut Tokens) -> Size {
    Size::new(t.double(), t.double())
}

fn spring(t: &mut Tokens) -> Spring {
    Spring::new(t.double(), t.double())
}

fn press_state(s: &PressState) -> String {
    [
        d(s.scale),
        point_words(s.glow_center),
        ds(&[s.glow_size, s.glow_base_size, s.glow_limit]),
        flag(s.glow_is_white).into(),
        ds(&[s.glow_opacity, s.big_glow_opacity]),
        flag(s.active).into(),
    ]
    .join(" ")
}

fn grid(t: &mut Tokens) -> Option<FrameGrid> {
    match t.word() {
        "n" => None,
        "p" => Some(FrameGrid::new(t.double(), t.double())),
        _ => {
            let count = t.int() as usize;
            FrameGrid::from_targets(&t.doubles(count))
        }
    }
}

fn ints(values: &[i64]) -> String {
    joined(values.iter().map(i64::to_string), ",")
}

pub fn scene(t: &mut Tokens) -> String {
    let recipe = recipe(t);
    let canvas = size(t);
    let (scale, layer) = (t.double(), t.double());
    let frames: Vec<(Rect, f64)> = (0..t.int()).map(|_| (rect(t), t.double())).collect();
    let mut scene = recipe.scene("x", canvas, scale, &frames, layer);
    for _ in 0..t.int() {
        let element = &mut scene.elements[t.int() as usize];
        element.continuous = t.flag();
        element.gradient_ovalization = t.double();
        element.stretch = size(t);
    }
    for _ in 0..t.int() {
        let name = t.word();
        scene.inputs.numbers.set_named(name, t.optional_double());
    }
    for _ in 0..t.int() {
        let key = t.word();
        let color = Rgba::new(t.double(), t.double(), t.double(), t.double());
        scene.inputs.colors.set(key, color);
    }
    if t.flag() {
        scene.inputs.shadow_offset = Some(point(t));
    }
    scene.backdrop_scale = t.double();
    scene.margin_width = t.double();
    scene.scale = t.double();
    if t.flag()
        && let Some(rim) = scene.rim.as_mut()
    {
        rim.opacity = 0.0;
    }
    let o = &mut scene.render_options;
    o.capture_snap = Snap::parse(t.word());
    o.pyramid_apron_k = t.double();
    o.pyramid_reach = t.double();
    o.pyramid_extra_outset = t.double();
    o.pyramid_covers_stretch = t.flag();
    o.pyramid_y_up = t.flag();
    o.pyramid_capture_format = CaptureFormat::parse(t.word());
    o.pyramid_no_base_mip = t.int();
    o.headroom = t.double();
    o.target_gamma = t.double();
    scene.shape_transform = t.flag().then(|| ShapeTransform {
        origin: point(t),
        scale: size(t),
    });
    scene.origin_px = point(t);
    let capture = Capture::new(&scene);
    let plan = PyramidPlan::new(&scene);
    let geometry = plan.geometry();
    let captured = |capture: &Capture| {
        format!(
            "{} {} {} {}",
            point_words(capture.origin_points),
            capture.width,
            capture.height,
            d(capture.texels_per_point)
        )
    };
    let mut out = vec![
        rect_words(scene.union_frame()),
        captured(&capture),
        ds(&[plan.c, plan.cpx]),
        flag(plan.downsample_capture).into(),
        flag(plan.y_up).into(),
        ints(&plan.window_texels),
        ints(&plan.cap_origin),
        ints(&plan.cap_size),
        ints(&plan.l0_origin),
        ints(&plan.dst0),
        flag(plan.no_base_mip).into(),
        plan.mips.to_string(),
        plan.n_top.to_string(),
        ds(&[plan.radius_l0, plan.apron]),
        plan.grid.to_string(),
        flag(plan.capture_half).into(),
        ds(&plan.extent),
        flag(plan.skips_pyramid()).into(),
        ints(&plan.pyramid_bounds()),
        ints(&plan.tex_coord_base()),
        ints(&plan.cap_origin_canvas()),
        ints(&plan.l0_origin_canvas()),
        ints(&plan.stored_size()),
        captured(&geometry),
    ];
    let i = &scene.inputs;
    let (lighten, darken, normal) = blur_fill_opacities(i);
    out.extend([
        flags(i).name().into(),
        ds(&[
            hdr_factor(i, scene.render_options.headroom),
            lighten,
            darken,
            normal,
            shadow_vibrancy_contribution(i),
            PyramidPlan::max_blur_radius_points(i),
        ]),
    ]);
    if !scene.elements.is_empty() {
        let (first, placed, second) = sdf_args(&scene.elements[0]);
        out.extend([
            floats(&pack(&scene, &capture)[..BACKDROP_CLARITY]),
            floats(&pack(&scene, &geometry)[..BACKDROP_CLARITY]),
            floats(&first),
            floats(&placed),
            floats(&second),
        ]);
    }
    let gamma = scene.render_options.target_gamma;
    if let Some(tint) = &scene.tint {
        out.extend([false, true].map(|whole| floats(&pack_tint(tint, gamma, whole))));
    }
    if let Some(rim) = &scene.rim {
        out.push(floats(&pack_rim(rim, t.double(), gamma)));
    }
    let foreground = match t.word() {
        "n" => Foreground::none(),
        "l" => Foreground::content_lensing(),
        _ => Foreground::default(),
    };
    out.extend([
        floats(&pack_foreground(
            &foreground,
            scene.scale,
            capture.width,
            capture.height,
        )),
        ints(&Foreground::content_offscreen(rect(t))),
        d(Recipe::edge_highlight(scene.scale)),
    ]);
    out.join(" ")
}

pub fn evaluated(t: &mut Tokens) -> String {
    let s = spring(t);
    let (distance, velocity) = s.evaluate(t.double(), t.double(), t.double());
    ds(&[distance, velocity, s.omega0(), s.stiffness(), s.damping()])
}

pub fn settling(t: &mut Tokens) -> String {
    d(spring(t).settle_time(t.double(), t.double(), t.double()))
}

pub fn flex(t: &mut Tokens) -> String {
    let s = Spring::flex(t.double());
    ds(&[s.response, s.damping_fraction])
}

pub fn value(t: &mut Tokens) -> String {
    let mut v = SpringValue::new(t.double(), spring(t));
    let mut out = Vec::new();
    while let Some(op) = t.next_word() {
        match op {
            "R" => v.retarget(t.double(), spring(t), t.double(), t.double()),
            "E" => v.end(t.double()),
            "S" => v.set(t.double(), t.double(), t.double()),
            _ => {
                let time = t.double();
                let steps = t.optional_int();
                out.push(format!(
                    "{} {}{}{}",
                    ds(&[
                        v.value(time),
                        v.raw_value(time),
                        v.velocity(time),
                        v.displacement(time),
                        v.value_at_step(time, steps),
                        v.raw_value_at_step(time, steps)
                    ]),
                    flag(v.ended(time)),
                    flag(v.ended_at_step(time, steps)),
                    flag(v.is_settled(time, 1e-3))
                ));
            }
        }
    }
    out.join(" ")
}

pub fn press(t: &mut Tokens) -> String {
    let mut press = if t.word() == "w" {
        Press::sized(t.double(), t.double())
    } else {
        Press::new(t.double(), t.double(), t.double(), spring(t), spring(t))
    };
    press.settle_epsilon = (t.double(), t.double());
    press.presentation_leaks = t.flag();
    press.drag_glow_distance = t.double();
    press.release_cutoff = t.optional_double();
    press.next_press_unanimated = t.flag();
    press.press_lead = t.double();
    press.glow_base_size = t.double();
    press.frame_grid = grid(t);
    let mut out = Vec::new();
    while let Some(op) = t.next_word() {
        match op {
            "P" => press.press(point(t), t.double()),
            "D" => press.drag(point(t), t.double()),
            "U" => press.end_press(point(t), t.double()),
            "F" => {
                if let Some(grid) = grid(t) {
                    press.follow(&grid);
                }
            }
            _ => out.push(format!(
                "{} {}{}",
                press_state(&press.state(t.double())),
                flag(press.is_pressed()),
                flag(press.dropped_on_release())
            )),
        }
    }
    out.join(" ")
}

pub fn glow(t: &mut Tokens) -> String {
    let (width, height, scale) = (t.double(), t.double(), t.double());
    let lens = rect(t);
    let stretch = t.flag().then(|| size(t));
    let canvas = size(t);
    let (little, big) = Press::glow_levels(width);
    let source = Press::lens_source_size(lens, scale);
    let tab_source = Press::tab_lens_source_size(lens, stretch, canvas, scale);
    let (sigma, amplitude) = Press::little_glow_shadow(width);
    ds(&[
        Press::glow_side(width, height),
        Press::pressed_scale_for(width, height),
        little,
        big,
        source.width,
        source.height,
        tab_source.width,
        tab_source.height,
        sigma,
        amplitude,
        Press::release_cutoff_for(width).unwrap_or(-1.0),
    ])
}

fn segments(t: &mut Tokens) -> (SegmentSize, SegmentedLayout) {
    let size = SegmentSize::from_name(t.word()).expect("a size");
    let count = t.int() as usize;
    (size, SegmentedLayout::new(&t.doubles(count), size))
}

pub fn layout(t: &mut Tokens) -> String {
    let (size, layout) = segments(t);
    let count = layout.pill_frames.len();
    let each = |words: &dyn Fn(usize) -> String| joined((0..count).map(words), ",");
    let mut out = vec![
        ds(&[
            layout.control_size.width,
            layout.control_size.height,
            size.height(),
            size.pill_inset(),
            size.label_padding(),
            size.pill_height(),
            size.lift_outset_x(),
            size.lift_outset_y(),
            size.displacement_height(),
        ]),
        joined(layout.text_widths.iter().map(|width| d(*width)), ","),
        each(&|i| rect_words(layout.pill_frames[i])),
    ];
    if count > 0 {
        let selected = t.int() as usize % count;
        out.extend([
            each(&|i| rect_words(layout.pressed_frame(i, selected))),
            each(&|i| rect_words(layout.lifted(layout.pill_frames[i]))),
            layout.segment_at(t.double()).to_string(),
            each(&|i| point_words(layout.clone_anchor(i))),
            each(&|i| rect_words(layout.slot_frame(i))),
            each(&|i| rect_words(layout.label_text_box(i))),
        ]);
    }
    out.join(" ")
}

pub fn lens(t: &mut Tokens) -> String {
    let (_, layout) = segments(t);
    let mut lens = SegmentedLens::new(layout, t.int() as usize);
    lens.set_frame_grid(grid(t));
    let mut out = Vec::new();
    while let Some(op) = t.next_word() {
        match op {
            "D" => lens.mouse_down(t.double(), t.double(), t.double()),
            "G" => lens.mouse_dragged(t.double(), t.double(), t.double()),
            "U" => lens.mouse_up(t.double(), t.double(), t.double()),
            "M" => out.push(flag(lens.pointer_moved(t.double(), t.double())).into()),
            "X" => out.push(flag(lens.pointer_exited(t.double())).into()),
            "C" => lens.cancel(t.double()),
            "S" => lens.set_selected(t.int() as usize, t.flag(), t.double(), t.optional_int()),
            _ => {
                let s = lens.state(t.double());
                let changes = lens.take_selection_changes();
                out.push(format!(
                    "{} {} {} {} {} {} {} {} {} c{}",
                    rect_words(s.rect),
                    d(s.p),
                    flag(s.lifted),
                    s.selected,
                    press_state(&s.platter),
                    flag(s.animating),
                    s.pill_layers,
                    flag(s.clones_grouped),
                    ds(&[s.lens_scale.width, s.lens_scale.height]),
                    joined(changes.iter().map(|index| index.to_string()), ",")
                ));
            }
        }
    }
    out.join(" | ")
}

pub fn lens_springs(t: &mut Tokens) -> String {
    let mut springs = LensSprings::new(t.flag());
    let grid = grid(t);
    let frames = grid.as_ref();
    let mut out: Vec<String> = Vec::new();
    while let Some(op) = t.next_word() {
        match op {
            "P" => springs.place(rect(t), t.double()),
            "M" => springs.move_to(rect(t), t.double(), t.double()),
            "K" => {
                let replaying = t.flag();
                let timer = t.optional_double();
                springs.start_queued(replaying, frames, || timer);
            }
            "S" => springs.start(t.double()),
            "F" => out.push(rect_words(springs.frame(t.double(), frames))),
            "X" => {
                let (frame, time) = (rect(t), t.double());
                let flexed = springs.flexed(frame, time, frames, rect_ops::mid_x);
                out.push(rect_words(flexed));
            }
            "R" => out.push(d(springs.progress(t.double(), frames))),
            "O" => out.push(d(springs.optics(t.double(), frames))),
            "Z" => out.push(flag(springs.is_settled(t.double())).into()),
            "D" => springs.remove(),
            _ => out.push(flag(springs.is_placed()).into()),
        }
    }
    out.join(" ")
}

fn color(t: &mut Tokens) -> Vec<f64> {
    let count = t.int() as usize;
    t.doubles(count)
}

pub fn ink(t: &mut Tokens) -> String {
    let mut out = Vec::new();
    while let Some(op) = t.next_word() {
        out.push(match op {
            "S" => ds(&tab_ink::same()),
            "H" => ds(&tab_ink::highlight(t.flag())),
            "N" => ds(&tab_ink::neutral(t.flag())),
            "E" => {
                let dark = t.flag();
                ds(&tab_ink::selected(&color(t), dark))
            }
            _ => {
                let matrix = std::array::from_fn(|_| t.double());
                ds(&tab_ink::blend(&matrix, &color(t), t.double()))
            }
        });
    }
    out.join(" | ")
}

pub fn tint(t: &mut Tokens) -> String {
    let color = color(t);
    let (dark, clear, key) = (t.flag(), t.flag(), t.flag());
    let tint = tint_rule::tint(&color, dark, clear, key);
    [
        ds(&tint_rule::matrix(&color, dark, clear, key)),
        ds(&[tint.clamp, tint.fill_offset]),
        ds(&tint.distances),
        ds(&tint.alphas),
        ds(&tint.bezier),
    ]
    .join(" ")
}

pub fn margins(t: &mut Tokens) -> String {
    let (smallest, dark) = (t.double(), t.flag());
    let bounds = rect(t);
    let spacing = t.double();
    [
        ds(&[
            sdf::margin(smallest, dark),
            sdf::group_clamp(smallest, spacing, dark),
        ]),
        rect_words(sdf::image_rect(bounds, dark)),
        rect_words(sdf::group_image_rect(bounds, smallest, spacing, dark)),
    ]
    .join(" ")
}

pub fn limits(t: &mut Tokens) -> String {
    let values = color(t);
    let size = sdf::pixel_size(t.double(), t.double(), t.double());
    let (width, height, count) = (t.int(), t.int(), t.int());
    format!(
        "{} {} {} {}",
        flag(sdf::usable(&values)),
        shown(size, |(width, height)| format!("{width},{height}")),
        flag(sdf::affordable(width, height, count)),
        ints(&sdf::jumps(width, height))
    )
}

pub fn path(t: &mut Tokens) -> String {
    let (tolerance, limit, scale, cap) = (t.double(), t.int(), t.double(), t.int());
    let steps: Vec<_> = (0..t.int()).map(|_| step(t.word(), || point(t))).collect();
    let segments = sdf::segments(&steps, tolerance, limit as usize);
    let crossings = segments
        .as_ref()
        .and_then(|segments| sdf::intersections(segments, cap as usize));
    format!(
        "{}|{}|{}",
        segments.map_or_else(|| "nil".into(), |segments| floats(&segments)),
        shown(crossings, |count| count.to_string()),
        flag(sdf::fillable(&steps, scale))
    )
}
