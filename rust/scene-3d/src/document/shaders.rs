pub(crate) mod fills;
pub(crate) mod pictures;
use super::*;
use loom_motion::Curve;
use loom_raster_3d::{SpriteLayer, metal};
use loom_runtime::{display::{ShaderTexture, TextureSource, read_textures}, model::TableRange};
use loom_shader_program::{Kind, Machine, PlacedLayer, Placement, Program, Target, Value as Input};
use std::sync::{Arc, OnceLock};

fn convert(values: Values<'_>, v: Value, depth: usize) -> Option<Input<'_>> {
    if depth > 64 {
        return None;
    }
    Some(match v {
        Value::Null => Input::Null,
        Value::Bool(b) => Input::Bool(b),
        Value::Int(n) => Input::Int(n),
        Value::Double(n) => Input::Double(n),
        Value::String(id) => Input::String(values.string(id).ok()?),
        Value::List(id) => Input::List(
            values
                .list(id)
                .ok()?
                .iter()
                .map(|v| convert(values, *v, depth + 1))
                .collect::<Option<_>>()?,
        ),
        Value::Record(id) => {
            let (keys, items) = values.record(id).ok()?;
            Input::Record(
                keys.iter()
                    .zip(items)
                    .map(|(key, v)| {
                        Some((values.string(*key).ok()?, convert(values, *v, depth + 1)?))
                    })
                    .collect::<Option<_>>()?,
            )
        }
        Value::Spans(_) => return None,
    })
}

enum Source {
    Checked(Vec<(String, Arc<Program>)>),
    Own(Vec<String>, String),
}

pub(crate) struct Shaders {
    source: Source,
    made: OnceLock<Option<Arc<metal::Program>>>,
}
impl Shaders {
    pub(crate) fn program(&self) -> Option<&Arc<metal::Program>> {
        self.made.get_or_init(|| self.make()).as_ref()
    }

    fn make(&self) -> Option<Arc<metal::Program>> {
        let (names, text): (Vec<&str>, _) = match &self.source {
            Source::Own(names, text) => (names.iter().map(String::as_str).collect(), text.clone()),
            Source::Checked(programs) => {
                let sources = programs.iter().map(|(name, program)| program.metal_source(name).ok());
                let names = programs.iter().map(|(name, _)| name.as_str()).collect();
                (names, sources.collect::<Option<Vec<_>>>()?.join("\n"))
            }
        };
        match names[..] {
            [name] => metal::Program::material(name, text),
            [paint, place] => metal::Program::sprites(place, paint, text),
            _ => None,
        }
    }
}

type Inputs = ([Option<ShaderTexture>; 2], [Option<metal::Numbers>; 2]);

#[derive(Default)]
pub(super) struct Programs {
    table: Option<Value>,
    pub(super) materials: HashMap<String, Arc<material::Executor>>,
    compiled: HashMap<String, Arc<Program>>,
    sprites: HashMap<String, Option<Arc<Machine<8>>>>,
    shaders: HashMap<Vec<String>, Option<Arc<Shaders>>>,
    is_app: bool,
    textures: Vec<(TableRange, Inputs)>,
}
impl Programs {
    pub(super) fn begin(&mut self, values: Values<'_>, meta: Option<Value>, trust: Trust) {
        self.is_app = trust == Trust::App;
        self.shaders.clear();
        self.table = Record::new(values, meta.unwrap_or(Value::Null)).get("shaders");
        self.compiled.clear();
        self.materials.clear();
        self.sprites.clear();
        self.textures.clear();
    }
    pub(super) fn textures(&mut self, values: Values<'_>, list: Value, trust: Trust) -> Inputs {
        let known = match list {
            Value::List(range) if range.is_constant() => Some(range),
            _ => None,
        };
        if let Some((_, pair)) = self.textures.iter().find(|(range, _)| Some(*range) == known) {
            return pair.clone();
        }
        let (textures, _, _) = read_textures(values, list, trust == Trust::App).unwrap_or_default();
        let numbers = textures.each_ref().map(|texture| match &texture.as_ref()?.source {
            TextureSource::Numbers { width, height, values } => metal::Numbers::new([*width as usize, *height as usize], values.clone()).ok(),
            _ => None,
        });
        let pair = (textures, numbers);
        self.textures.extend(known.map(|range| (range, pair.clone())));
        pair
    }
    pub(super) fn lookup(
        &mut self,
        values: Values<'_>,
        name: &str,
        kind: Kind,
    ) -> Option<Arc<Program>> {
        if name.is_empty() || name.len() > 200 {
            return None;
        }
        if let Some(p) = self.compiled.get(name) {
            return (p.kind == kind).then(|| Arc::clone(p));
        }
        let info = Record::new(values, Record::new(values, self.table?).get(name)?);
        let value = convert(values, info.get("program")?, 0)?;
        let program = Program::from_value(&value).ok()?;
        if program.kind != kind {
            return None;
        }
        let program = Arc::new(program);
        self.compiled.insert(name.to_owned(), program.clone());
        Some(program)
    }
    pub(super) fn shaders(&mut self, values: Values<'_>, wanted: &[(&str, Kind)]) -> Option<Arc<Shaders>> {
        let names: Vec<String> = wanted.iter().map(|(name, _)| (*name).to_owned()).collect();
        if let Some(known) = self.shaders.get(&names) {
            return known.clone();
        }
        let checked: Option<Vec<_>> =
            wanted.iter().map(|&(name, kind)| Some((name.to_owned(), self.lookup(values, name, kind)?))).collect();
        let source = checked.map(Source::Checked).or_else(|| {
            let text = self.own(values, wanted).filter(|_| self.is_app)?;
            Some(Source::Own(names.clone(), text))
        });
        let shaders = source.map(|source| Arc::new(Shaders { source, made: OnceLock::new() }));
        self.shaders.insert(names, shaders.clone());
        shaders
    }

    fn own(&self, values: Values<'_>, wanted: &[(&str, Kind)]) -> Option<String> {
        let table = Record::new(values, self.table?);
        let entry = |name: &str| Some(Record::new(values, table.get(name)?));
        if !wanted.iter().all(|&(name, kind)| entry(name).is_some_and(|r| r.text("kind") == Some(kind.name()))) {
            return None;
        }
        let Value::Record(id) = self.table? else { return None };
        let (keys, _) = values.record(id).ok()?;
        let mut names = keys.iter().map(|key| values.string(*key).ok()).collect::<Option<Vec<_>>>()?;
        names.sort_unstable();
        let sources: Option<Vec<&str>> = names.into_iter().map(|name| entry(name)?.text("source")).collect();
        Some(sources?.join("\n"))
    }

    fn sprite(
        &mut self,
        values: Values<'_>,
        name: &str,
        kind: Kind,
    ) -> Option<Option<Arc<Machine<8>>>> {
        let program = self.lookup(values, name, kind)?;
        if let Some(machine) = self.sprites.get(name) {
            return Some(machine.clone());
        }
        let machine = Machine::without_steps(&program).ok().map(Arc::new);
        self.sprites.insert(name.to_owned(), machine.clone());
        Some(machine)
    }
}

pub(super) fn arguments(r: Record<'_>) -> [V4; 8] {
    let mut out = [[0.; 4]; 8];
    for (arg, &v) in out.iter_mut().zip(r.list("args").unwrap_or_default()) {
        match v {
            Value::List(id) => {
                if let Ok(items) = r.values.list(id) {
                    for (x, v) in arg.iter_mut().zip(items) {
                        *x = r.number(Some(*v), 0.);
                    }
                }
            }
            Value::String(_) => *arg = r.color(Some(v), 0).to_le_bytes().map(|n| n as f32 / 255.),
            _ => arg[0] = r.number(Some(v), 0.),
        }
    }
    out
}

struct Slide {
    from: [V4; 8],
    start: Option<f64>,
    duration: f64,
    curve: Option<Curve>,
}

pub(crate) struct Sprites {
    order: usize,
    count: usize,
    front: bool,
    names: [String; 2],
    args: [V4; 8],
    shown: [V4; 8],
    slide: Option<Slide>,
    fragment: Option<Arc<Machine<8>>>,
    placer: Option<Arc<Machine<8>>>,
    shaders: Arc<Shaders>,
}
impl Sprites {
    pub(super) fn read(
        order: usize,
        r: Record<'_>,
        programs: &mut Programs,
        trust: Trust,
        previous: Option<Self>,
        animation: (f64, Option<Curve>),
    ) -> Option<Self> {
        let count =
            r.float("instances", 0.)
                .clamp(0., if trust == Trust::App { 16384. } else { 512. }) as usize;
        let names = [r.text("name")?, r.text("place")?];
        let shaders = programs.shaders(r.values, &[(names[0], Kind::Instance), (names[1], Kind::Place)])?;
        let fragment = programs.sprite(r.values, names[0], Kind::Instance).flatten();
        let placer = programs.sprite(r.values, names[1], Kind::Place).flatten();
        let front = r.text("depth") != Some("back");
        let args = arguments(r);
        let (shown, slide) = previous
            .filter(|old| old.names == names && old.count == count && old.front == front)
            .map_or((args, None), |old| {
                if old.args == args {
                    (old.shown, old.slide)
                } else if animation.0 > 0. {
                    let (duration, curve) = crate::tree::pace(animation.0, animation.1);
                    (old.shown, Some(Slide { from: old.shown, start: None, duration, curve }))
                } else {
                    (args, None)
                }
            });
        Some(Self {
            order,
            count,
            front,
            names: names.map(str::to_owned),
            args,
            shown,
            slide,
            fragment,
            placer,
            shaders,
        })
    }

    pub(crate) fn program(&self) -> Option<&Arc<metal::Program>> {
        self.shaders.program()
    }

    pub(crate) fn step(&mut self, time: f64) -> bool {
        let Some(slide) = &mut self.slide else { return false };
        let elapsed = time - *slide.start.get_or_insert(time);
        let Some(k) = crate::tree::eased(elapsed, slide.duration, slide.curve) else {
            self.shown = self.args;
            self.slide = None;
            return false;
        };
        for ((shown, from), to) in self.shown.iter_mut().zip(slide.from).zip(self.args) {
            *shown = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * k);
        }
        true
    }
}

pub(crate) fn draw(
    sprites: &HashMap<u64, Sprites>,
    snapshot: &Snapshot<'_>,
    scene: &mut loom_raster_3d::Scene,
    size: [f32; 2],
    dimensions: Option<[usize; 2]>,
    lists: bool,
) {
    let detail = &mut scene.detail;
    detail.sprites.clear();
    detail.sprites_behind = None;
    detail.sprites_in_front = None;
    if sprites.is_empty() || scene.view.ascii {
        return;
    }
    let [width, height] = dimensions.unwrap_or_else(|| size.map(|s| (s as usize).clamp(1, 1024)));
    if !lists && (width > 2048 || height > 2048) {
        return;
    }
    let mut ordered: Vec<_> = sprites.iter().collect();
    ordered.sort_unstable_by_key(|(_, s)| s.order);
    let mut layers: [Option<PlacedLayer>; 2] = [None, None];
    for (&key, s) in ordered.into_iter().take(8) {
        if s.count == 0
            || !snapshot
                .authored(key)
                .and_then(|id| snapshot.get(id))
                .is_some_and(|n| n.shown)
        {
            continue;
        }
        if lists {
            if let Some(program) = s.program() {
                let [w, h] = [width, height].map(|side| side as f32);
                let scale = (w / size[0].max(1.)).min(h / size[1].max(1.));
                let mut numbers = [0.; 40];
                numbers[..4].copy_from_slice(&[size[0], size[1], (detail.time % 3600.) as f32, scale]);
                numbers[4..36].copy_from_slice(s.shown.as_flattened());
                numbers[36..].copy_from_slice(&[scale, scale, w, h]);
                detail.sprites.push(metal::Sprites { program: program.clone(), numbers, count: s.count, is_front: s.front });
            }
            continue;
        }
        let Some(mut fragment) = s.fragment.as_deref().cloned() else {
            continue;
        };
        let Some(mut placer) = s.placer.as_deref().cloned() else {
            continue;
        };
        let layer = &mut layers[usize::from(s.front)];
        if layer.is_none() {
            *layer = PlacedLayer::new(width, height);
        }
        if let Some(layer) = layer {
            Placement {
                width,
                height,
                size,
                time: (detail.time % 3600.) as f32,
                arguments: &s.shown,
                count: s.count,
            }
            .draw(
                &mut fragment,
                &mut placer,
                Target::Layer(layer),
                &mut |_, _, _| [0.; 4],
            );
        }
    }
    let [back, front] = layers.map(|layer| {
        layer.map(|l| {
            let mut entries = Vec::new();
            l.for_each_pixel(|i, p| entries.push((i as u32, p)));
            SpriteLayer::Sparse(entries.into())
        })
    });
    detail.sprites_behind = back;
    detail.sprites_in_front = front;
}

#[test]
fn a_changed_layer_of_sprites_keeps_its_compiled_shaders() {
    let source = r#"
shader spark """
LOOM_INSTANCE(spark) { return half4(instance.args); }
"""
shader seat """
LOOM_PLACE(seat) { return float4x4(float4(1), u.args[0], float4(0), float4(0)); }
"""
Scene3D() { Sprites3D("spark", instances: 1, place: "seat") }
"#;
    let libraries = loom_compiler::libraries::Libraries::standard();
    let options = loom_compiler::Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let compiled = loom_compiler::compile(source, &options).unwrap_or_else(|e| panic!("{e:?}"));
    let bytes = compiled.document.encoded().unwrap();
    let document =
        loom_runtime::document::decode(&bytes, loom_runtime::binary::DecodeProfile::Bundled)
            .unwrap();
    let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
    let (values, meta) = (session.values(), session.document().meta);
    let mut programs = Programs::default();
    programs.begin(values, meta, Trust::App);
    let mut machine = |name, kind| {
        programs
            .sprite(values, name, kind)
            .map(|machine| machine.unwrap())
    };
    let (spark, seat) = (
        machine("spark", Kind::Instance).unwrap(),
        machine("seat", Kind::Place).unwrap(),
    );
    assert!(Arc::ptr_eq(
        &spark,
        &machine("spark", Kind::Instance).unwrap()
    ));
    assert!(Arc::ptr_eq(&seat, &machine("seat", Kind::Place).unwrap()));
    assert!(machine("spark", Kind::Place).is_none());
    assert!(machine("other", Kind::Instance).is_none());
    programs.begin(values, meta, Trust::App);
    let again = programs
        .sprite(values, "spark", Kind::Instance)
        .unwrap()
        .unwrap();
    assert!(!Arc::ptr_eq(&spark, &again));
}
