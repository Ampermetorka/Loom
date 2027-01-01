use super::{HashMap, Record, Value};
use loom_raster_3d::{Filter, Gloss, GlossMap, Texture, WrapMode};

struct Slide {
    by: [f32; 2],
    wait: f64,
    span: f64,
    every: f64,
    power: f32,
    back: bool,
    from: f64,
}

impl Slide {
    fn read(spec: Record<'_>) -> Self {
        let number = |name, fallback, least, most| {
            spec.get(name).and_then(|v| spec.values.double(v)).filter(|v| v.is_finite()).map_or(fallback, |v: f64| v.clamp(least, most))
        };
        Self {
            by: spec.range("by", [0.; 2]),
            wait: number("wait", 0., 0., 3600.),
            span: number("span", 1., 0.01, 3600.),
            every: number("every", 0., 0., 7200.),
            power: number("power", 1., 0.1, 10.) as f32,
            back: spec.boolean("back", false),
            from: number("from", 0., 0., 1e12),
        }
    }

    fn offset(&self, time: f64) -> [f32; 2] {
        let travel = self.wait + self.span * if self.back { 2. } else { 1. };
        let moved = ((self.from + time) % self.every.max(travel) - self.wait) / self.span;
        let part = (if self.back && moved > 1. { 2. - moved } else { moved }).clamp(0., 1.) as f32;
        let part = if self.power == 1. { part } else { 1. - (1. - part).powf(self.power) };
        self.by.map(|v| v * part)
    }
}

fn kept(name: &str) -> String {
    loom_runtime::letters::characters(name).take(200).collect()
}

fn name<'a>(material: Record<'a>, field: &str) -> Option<&'a str> {
    let name = material.text(field).or_else(|| Record::new(material.values, material.get(field)?).text("asset"));
    name.filter(|name| !name.is_empty())
}

pub(super) fn names(material: Record<'_>) -> impl Iterator<Item = &str> {
    ["texture", "emissive"].into_iter().filter_map(move |field| name(material, field))
}

struct Image {
    name: String,
    transform: [f32; 4],
    slide: Option<Slide>,
    wrap: WrapMode,
    filter: Filter,
}

impl Image {
    fn read(material: Record<'_>, field: &str) -> Option<Self> {
        let spec = Record::new(material.values, material.get(field)?);
        let name = name(material, field)?;
        let [u, v] = spec.range("scale", [1.; 2]);
        let [x, y] = spec.range("offset", [0.; 2]);
        Some(Self {
            name: kept(name),
            transform: [u, v, x, y],
            slide: matches!(spec.get("slide"), Some(Value::Record(_)))
                .then(|| Slide::read(Record::new(spec.values, spec.get("slide").unwrap_or(Value::Null)))),
            wrap: match spec.text("wrap") {
                Some("repeat") => WrapMode::Repeat,
                Some("mirror") => WrapMode::Mirror,
                Some("zero") => WrapMode::Zero,
                _ => WrapMode::Clamp,
            },
            filter: match spec.text("filter") {
                Some("nearest") => Filter::Nearest,
                Some("linear") => Filter::Linear,
                _ => Filter::Trilinear,
            },
        })
    }

    fn bind(&self, textures: &HashMap<String, Texture>, time: f64) -> Option<GlossMap> {
        let [u, v, x, y] = self.transform;
        let [right, down] = self.slide.as_ref().map_or([0.; 2], |slide| slide.offset(time));
        Some(GlossMap {
            texture: textures.get(&self.name)?.clone(),
            transform: [u, v, x + right, y + down],
            wrap: self.wrap,
            filter: self.filter,
        })
    }
}

pub(crate) struct Material {
    base: Gloss,
    texture: Option<Image>,
    emissive: Option<Image>,
}

impl Material {
    pub(super) fn read(spec: Record<'_>) -> Self {
        let texture = Image::read(spec, "texture");
        let emissive = Image::read(spec, "emissive");
        Self {
            base: Gloss {
                emission: spec.float("emission", f32::from(emissive.is_some())).clamp(0., 100.),
                metalness: spec.float("metalness", 0.).clamp(0., 1.),
                roughness: spec.float("roughness", 0.5).clamp(0., 1.),
                clearcoat: spec.float("clearcoat", 0.).clamp(0., 1.),
                coat_roughness: spec.float("coatRoughness", 0.).clamp(0., 1.),
                fill: spec.float("fill", 0.).clamp(0., 10.),
                ..Gloss::default()
            },
            texture,
            emissive,
        }
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.texture.iter().chain(&self.emissive).map(|image| image.name.as_str())
    }

    pub(crate) fn slides(&self) -> bool {
        self.texture.iter().chain(&self.emissive).any(|image| image.slide.is_some())
    }

    pub(crate) fn bind(&self, textures: &HashMap<String, Texture>, time: f64) -> Option<Gloss> {
        let mut surface = self.base.clone();
        if let Some(image) = &self.texture {
            surface.texture = Some(image.bind(textures, time)?);
        }
        if let Some(image) = &self.emissive {
            surface.glow = Some(image.bind(textures, time)?);
        }
        Some(surface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DocumentScene, NoPhysics, Rest, Trust};
    use loom_compiler::{Options, libraries::Libraries};
    use loom_runtime::{binary::DecodeProfile, document::decode, session::Session};

    fn image(map: &str) -> Image {
        let libraries = Libraries::standard();
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let source = format!(
            r##"Scene3D(linear: true) {{ Mesh(.plane).material(.gloss("#ffffff", texture: ["asset": "a", {map}])) }}"##
        );
        let bytes = loom_compiler::compile(&source, &options).unwrap().document.encoded().unwrap();
        let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
        let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        let root = DocumentScene::containers(&session, 0, None, 1)[0];
        let mut scene = DocumentScene::new(Trust::App);
        scene.frame_session(&session, 1, root, 0., [40.; 2], &mut NoPhysics, &mut Rest).unwrap();
        scene.driver.picture.gloss.pop_first().unwrap().1.texture.unwrap()
    }

    fn slide(fields: &str) -> Option<Slide> {
        image(&format!(r#""slide": {fields}"#)).slide
    }

    #[test]
    fn a_picture_slides_by_itself() {
        let near = |found: f32, expected: f32| assert!((found - expected).abs() <= 1e-5, "{found} is not {expected}");
        let shine = slide(r#"["by": [-1.6, 0.8], "wait": 0.6, "span": 0.9, "every": 3, "power": 2]"#).unwrap();
        assert_eq!(shine.offset(0.5), [0.; 2]);
        near(shine.offset(1.05)[0], -1.2);
        assert_eq!(shine.offset(2.9), [-1.6, 0.8]);
        assert_eq!(shine.offset(3.1), [0.; 2]);
        let sway = slide(r#"["by": [-1.6, 0.8], "span": 4, "back": true, "from": 2]"#).unwrap();
        near(sway.offset(0.)[0], -0.8);
        near(sway.offset(2.)[0], -1.6);
        near(sway.offset(4.)[1], 0.4);
    }

    #[test]
    fn a_slide_survives_hostile_values() {
        let fields = r#"["by": "x", "wait": "nan", "span": 0, "every": "-inf", "power": 1000000000.0, "from": "inf"]"#;
        let hostile = slide(fields).unwrap();
        assert_eq!(hostile.offset(1e9), [0.; 2]);
        assert_eq!([hostile.wait, hostile.span, hostile.every, hostile.from], [0., 0.01, 0., 0.]);
        assert_eq!((hostile.power, hostile.back), (10., false));
        assert!(slide(r#""left""#).is_none());
    }

    #[test]
    fn a_picture_wraps_and_is_filtered_as_its_record_says() {
        let pixels = [[255, 0, 0, 255], [0, 255, 0, 255]].repeat(2).concat();
        let textures = HashMap::from([("a".to_owned(), Texture::sprite(2, 2, pixels).unwrap())]);
        let sampler = |wrap: &str, filter: &str| {
            let map = image(&format!(r#""wrap": "{wrap}", "filter": "{filter}""#)).bind(&textures, 0.).unwrap();
            move |u: f32| map.texture.sample_lod([u, 0.5], 0., map.wrap, map.filter, false)
        };
        let (red, green, both) = ([1., 0., 0., 1.], [0., 1., 0., 1.], [0.5, 0.5, 0., 1.]);
        for (wrap, colors) in [
            ("clamp", [red, red, both, green, green]),
            ("repeat", [red, both, both, both, red]),
            ("mirror", [green, red, both, green, green]),
            ("zero", [[0.; 4], [0.5, 0., 0., 0.5], both, [0., 0.5, 0., 0.5], [0.; 4]]),
        ] {
            let sample = sampler(wrap, "linear");
            assert_eq!([-0.75, 0., 0.5, 1., 1.25].map(&sample), colors, "{wrap}");
            for u in [f32::NAN, f32::INFINITY, -f32::MAX, f32::MAX] {
                assert!(sample(u).into_iter().all(|v| v <= 1.), "{wrap} {u}");
            }
        }
        let sharp = sampler("clamp", "nearest");
        assert_eq!([sharp(0.49), sharp(0.51)], [red, green]);
    }

    #[test]
    fn a_picture_name_keeps_its_first_200_characters() {
        for whole in [
            format!("cafe\u{301}-{}", "e\u{301}".repeat(150)),
            "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}".repeat(40),
            "\u{e1c}\u{e49}\u{e32}".repeat(70),
            "\u{1f1eb}\u{1f1f7}".repeat(101),
            "x".repeat(200),
            "bo\u{302}is".to_owned(),
        ] {
            assert_eq!(kept(&whole), whole);
        }
        for (name, scalars, bytes) in [
            (format!("{}e\u{301}tail", "x".repeat(199)), 201, 202),
            (format!("{}\u{1f44d}\u{1f3fd}tail", "x".repeat(198)), 201, 207),
            ("\u{e9}".repeat(201), 200, 400),
            ("x".repeat(201), 200, 200),
        ] {
            let cut = kept(&name);
            assert_eq!((cut.chars().count(), cut.len()), (scalars, bytes));
            assert!(name.starts_with(&cut));
        }
    }
}
