use super::{Tokens, d, double, ds, flag, floats, joined, shown};
use loom_glass::wave::{DiscModel, WaveFields, WaveModel, WaveRandom, WaveSpec};
use loom_glass::wave_rules::{WaveColors, WaveShapes, color_progress, should_animate_wave, step};

fn fields(tokens: &mut Tokens) -> WaveFields {
    WaveFields {
        rest: tokens.optional_double(),
        max: tokens.optional_double(),
        crests: tokens.optional_double(),
        amplitude: tokens.optional_double(),
        travel: tokens.optional_double(),
        flat: tokens.optional() == Some("1"),
        animated: tokens.optional().map(|word| word != "0"),
        seed: tokens.optional_int(),
        disc: tokens.optional_double(),
    }
}

pub fn random(tokens: &mut Tokens) -> String {
    let mut random = WaveRandom::new(tokens.optional_int());
    joined((0..tokens.int()).map(|_| d(random.next_unit())), " ")
}

pub fn spec(tokens: &mut Tokens) -> String {
    let spec = WaveSpec::new(fields(tokens));
    let width = tokens.double();
    format!(
        "{} {} {} {} {} {} {} {} {}",
        ds(&[spec.rest, spec.max_level]),
        spec.crests,
        ds(&[spec.amplitude, spec.travel]),
        flag(spec.flat),
        flag(spec.animated),
        shown(spec.seed, |seed| seed.to_string()),
        shown(spec.disc, d),
        ds(&[spec.overflow(), spec.height()]),
        d(spec.edge_inset(width))
    )
}

pub fn wave(tokens: &mut Tokens) -> String {
    let spec = WaveSpec::new(fields(tokens));
    let width = tokens.double();
    let mut model = WaveModel::new(spec.crests, spec.seed);
    while let Some(op) = tokens.next_word() {
        let value = double(&op[1..]);
        match &op[..1] {
            "L" => model.set_level(value),
            _ => model.advance(value),
        }
    }
    format!(
        "{} {}",
        ds(&[model.target(), model.level()]),
        floats(&model.parameters(width, &spec))
    )
}

pub fn disc(tokens: &mut Tokens) -> String {
    let spec = WaveSpec::new(fields(tokens));
    let side = tokens.double();
    let mut disc = DiscModel::new(spec.seed);
    while let Some(op) = tokens.next_word() {
        match &op[..1] {
            "S" => disc.set_active(&op[1..] == "1"),
            "L" => disc.set_level(double(&op[1..])),
            _ => disc.advance(double(&op[1..])),
        }
    }
    format!(
        "{} {} {} {} {}",
        ds(&[disc.target(), disc.level(), disc.presence()]),
        flag(disc.is_active()),
        flag(disc.is_settled()),
        d(DiscModel::side(side)),
        floats(&disc.parameters(side, spec.flat))
    )
}

pub fn shapes(tokens: &mut Tokens) -> String {
    let mut shapes = WaveShapes::default();
    let mut spec = WaveSpec::default();
    let width = tokens.double();
    let mut steps = Vec::new();
    while let Some(op) = tokens.next_word() {
        match op {
            "C" => {
                let next = WaveSpec::new(fields(tokens));
                steps.push(flag(shapes.configure(&next, &spec)));
                spec = next;
            }
            "H" => steps.push(flag(shapes.hears(tokens.double()))),
            "L" => shapes.set_level(tokens.double(), &spec),
            _ => shapes.advance(tokens.double()),
        }
    }
    let parameters = shapes.parameters(width, &spec);
    format!(
        "{} {}",
        steps.join(","),
        shown(parameters, |values| floats(&values))
    )
}

pub fn rules(tokens: &mut Tokens) -> String {
    let seconds = tokens.double();
    let (flat, reduces) = (tokens.flag(), tokens.flag());
    let settled = tokens.optional().map(|word| word == "1");
    let (animated, active) = (tokens.flag(), tokens.flag());
    format!(
        "{} {}",
        ds(&[step(seconds), color_progress(seconds)]),
        flag(should_animate_wave(
            flat,
            || reduces,
            settled,
            animated,
            || active
        ))
    )
}

fn list(word: &str) -> impl Iterator<Item = &str> {
    word.split(',').filter(|item| *item != ".")
}

pub fn colors(tokens: &mut Tokens) -> String {
    let mut colors: WaveColors<i64, f64> = WaveColors::default();
    let mut seen = Vec::new();
    while let Some(op) = tokens.next_word() {
        match op {
            "P" => {
                let fades = tokens.flag();
                let palette = list(tokens.word())
                    .map(|item| item.parse().expect("an integer"))
                    .collect();
                seen.push(flag(colors.change(palette, fades)).to_string());
            }
            "A" => colors.advance(tokens.double()),
            _ => {
                let target = list(tokens.word()).map(double).collect();
                colors.show(target, |from, to, mix| from + (to - from) * mix);
                seen.push(joined(colors.shown().iter().map(|value| d(*value)), ","));
            }
        }
        seen.push(flag(colors.is_fading()).to_string());
    }
    seen.join(" ")
}
