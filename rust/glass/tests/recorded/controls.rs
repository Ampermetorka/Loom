use super::builder::encoded;
use super::outline::{point, rect, rect_words};
use super::scenes::{dump, dump_displacement};
use super::{Tokens, ds, flag, joined, shown};
use loom_glass::builder::{Builder, Frame, Mask, Parts};
use loom_glass::lens::LensState;
use loom_glass::plan::Plan;
use loom_glass::press::PressState;
use loom_glass::program_controls::Vibrant;
use loom_glass::segmented::{self, LensDraw, Pass, Segmented, SegmentedPasses};
use loom_glass::segments::{SegmentSize, SegmentedLayout};
use loom_glass::tab_ink;
use loom_glass::tab_lens::TabLens;
use loom_glass::tabs::Tabs;
use loom_glass::{Rect, Size};

fn summary(plan: &Plan) -> String {
    let numbers = [
        plan.origin_pixels[0],
        plan.origin_pixels[1],
        plan.root_pixels[0],
        plan.root_pixels[1],
        plan.width,
        plan.height,
    ];
    format!(
        "{} {} {} {}",
        ds(&plan.canvas),
        joined(numbers.iter().map(|number| number.to_string()), ","),
        dump(&plan.root),
        dump(&plan.local_scene())
    )
}

fn run(plan: &Plan, build: impl FnOnce(&mut Builder) -> bool) -> String {
    encoded(Frame::crop(plan), build)
}

fn size(t: &mut Tokens) -> Size {
    Size::new(t.double(), t.double())
}

pub fn lens(t: &mut Tokens) -> String {
    let frame = rect(t);
    let canvas = size(t);
    let scale = t.double();
    let progress = t.double();
    let (dark, pill, follows) = (t.flag(), t.flag(), t.flag());
    let parts = Parts::from_raw(t.int() as u8);
    let Some(plan) = segmented::lens_plan(frame, canvas, scale) else {
        return "noplan".into();
    };
    let draw = LensDraw {
        rect: frame,
        canvas,
        scale,
        progress,
        dark,
        draws_pill: pill,
        follows_tabs: follows,
        parts,
    };
    format!(
        "{} ; {}",
        summary(&plan),
        run(&plan, |b| b.lens(draw, &plan))
    )
}

fn tab_lens(t: &mut Tokens) -> TabLens {
    let frame = rect(t);
    let size = size(t);
    let (optics, progress) = (t.double(), t.double());
    TabLens::new(frame, size, optics, progress)
}

pub fn tabs(t: &mut Tokens) -> String {
    let lens = tab_lens(t);
    let dark = t.flag();
    let canvas = size(t);
    let scale = t.double();
    let bar = rect(t);
    let gamma = t.double();
    let bend = t.int();
    let opacity = t.double();
    let count = t.int() as usize;
    let color: Vec<f64> = (0..count).map(|_| t.double()).collect();
    let amount = t.double();
    let f = Tabs {
        tabs: lens,
        dark,
        canvas,
        scale,
    };
    let Some(plan) = f.plan(bar, gamma) else {
        return "noplan".into();
    };
    let ink = tab_ink::blend(&tab_ink::selected(&color, dark), &color, amount);
    [
        summary(&plan),
        run(&plan, |b| b.tab_highlight(&f, opacity, gamma)),
        run(&plan, |b| b.tab_backdrop(&f, &plan)),
        run(&plan, |b| b.tab_glass(&f, &plan)),
        run(&plan, |b| b.tab_ink(ink, bar, None, canvas, scale, gamma)),
        run(&plan, |b| b.tab_content(&f, bend as usize, &plan)),
        run(&plan, |b| b.tab_edge(&f, &plan)),
    ]
    .join(" ; ")
}

fn press_state(t: &mut Tokens) -> PressState {
    PressState {
        scale: t.double(),
        glow_center: point(t),
        glow_size: t.double(),
        glow_base_size: t.double(),
        glow_limit: t.double(),
        glow_is_white: t.flag(),
        glow_opacity: t.double(),
        big_glow_opacity: t.double(),
        active: t.flag(),
    }
}

fn lens_state(t: &mut Tokens) -> LensState {
    LensState {
        rect: rect(t),
        p: t.double(),
        lifted: t.flag(),
        selected: t.int() as usize,
        platter: press_state(t),
        animating: t.flag(),
        pill_layers: t.int(),
        clones_grouped: t.flag(),
        lens_scale: size(t),
    }
}

fn masks(t: &mut Tokens) -> Vec<Option<Mask>> {
    (0..t.int())
        .map(|_| {
            if !t.flag() {
                return None;
            }
            let frame = rect(t);
            let (width, height, seed) = (t.int(), t.int(), t.int());
            let coverage = (0..width * height)
                .map(|i| seed.wrapping_add(i.wrapping_mul(37)) as u8)
                .collect();
            Some(Mask {
                coverage,
                width,
                height,
                rect: frame,
            })
        })
        .collect()
}

fn vibrant(vibrant: &Vibrant, label: Option<usize>) -> String {
    let shaped = |shape: &Option<(Rect, f64)>| match shape {
        Some((rect, radius)) => format!("1 {} {}", rect_words(*rect), ds(&[*radius])),
        None => "0".into(),
    };
    [
        "V".into(),
        shown(label, |index| index.to_string()),
        ds(&vibrant.matrix),
        ds(&[vibrant.clamp, vibrant.opacity]),
        shaped(&vibrant.shape),
        shaped(&vibrant.clip),
        shaped(&vibrant.knock),
        vibrant
            .mask
            .map_or_else(|| "0".into(), |rect| format!("1 {}", rect_words(rect))),
        flag(vibrant.offscreen8).into(),
    ]
    .join(" ")
}

fn passes(passes: &[Pass]) -> String {
    let words = |pass: &Pass| match pass {
        Pass::Displacement(displacement) => {
            format!("D {}", dump_displacement(Some(displacement)))
        }
        Pass::Vibrant(pass, label) => vibrant(pass, *label),
    };
    joined(passes.iter().map(words), "|")
}

pub fn segmented(t: &mut Tokens) -> String {
    let name = t.word();
    let count = t.int() as usize;
    let advances: Vec<f64> = (0..count).map(|_| t.double()).collect();
    let layout = SegmentedLayout::new(&advances, SegmentSize::from_name(name).expect("a size"));
    let state = lens_state(t);
    let (dark, key) = (t.flag(), t.flag());
    let origin = point(t);
    let canvas = size(t);
    let (scale, zoom, gamma) = (t.double(), t.double(), t.double());
    let labels = masks(t);
    let f = Segmented {
        layout,
        state,
        dark,
        key,
        origin,
    };
    let Some((plan, platter)) = f.plan(canvas, scale, zoom, gamma) else {
        return "noplan".into();
    };
    let rects: Vec<Option<Rect>> = labels.iter().map(|m| m.as_ref().map(|m| m.rect)).collect();
    let made = SegmentedPasses::new(&f, &plan.root, &rects);
    let lens = made.lens.as_ref().map_or_else(
        || "L nil".to_string(),
        |lens| {
            let numbers = [lens.foreground_aspect, lens.opacity];
            format!("L {} {}", dump(&lens.scene), ds(&numbers))
        },
    );
    [
        summary(&plan),
        dump(&platter),
        made.platter.len().to_string(),
        passes(&made.platter),
        made.clones.len().to_string(),
        passes(&made.clones),
        lens,
        run(&plan, |b| b.segmented(&f, &plan, &labels)),
    ]
    .join(" ; ")
}
