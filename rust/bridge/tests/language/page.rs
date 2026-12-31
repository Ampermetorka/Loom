use loom_compiler::{
    CompileError, Compiled, Document, ModuleSource, NodeKind, Options, Prelude, PropKey, Record, Resolver, SourceMap, ThemeVocabulary, Value,
    libraries::{Libraries, Library},
};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    environment::Environment,
    host::{Binding, Effect, Kind},
    model::{self, SlotId, Trust},
    session::{Event, Input, Session},
    values::Values,
};

pub fn declared(modules: &[&str]) -> Libraries {
    let mut libraries = Libraries::standard();
    for module in modules {
        libraries.declare(Library::from_json(module).unwrap());
    }
    libraries
}

pub fn options(libraries: &Libraries) -> Options<'_> {
    Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    }
}

pub fn compiled(source: &str, libraries: &Libraries) -> Result<Compiled, String> {
    loom_compiler::compile(source, &options(libraries)).map_err(|error| error.message)
}

pub fn compile(source: &str) -> Document {
    compiled(source, &Libraries::standard()).unwrap().document
}

pub fn refusal(source: &str) -> String {
    compiled(source, &Libraries::standard()).err().expect("compiled")
}

pub fn built(source: &str, prelude: Option<&str>, modules: &[(&str, &str)]) -> Result<(Compiled, SourceMap), CompileError> {
    built_with(source, prelude, modules, &Libraries::standard())
}

pub fn built_with(source: &str, prelude: Option<&str>, modules: &[(&str, &str)], libraries: &Libraries) -> Result<(Compiled, SourceMap), CompileError> {
    let prelude = prelude.map(|prelude| Prelude::parse(prelude).unwrap());
    let find: Resolver<'_> = &|path, _| {
        let found = modules.iter().find(|(id, _)| *id == path).ok_or("missing module")?;
        Ok(ModuleSource { id: path.into(), text: found.1.into() })
    };
    let options = Options { prelude: prelude.as_ref(), resolver: Some(find), lints: true, ..options(libraries) };
    let compiled = loom_compiler::compile(source, &options)?;
    let (with_symbols, map) = loom_compiler::compile_with_source_map(source, &options, None, false)?;
    assert_eq!(compiled.document.nodes.len(), with_symbols.document.nodes.len());
    Ok((Compiled { document: compiled.document, ..with_symbols }, map))
}

pub fn themed(source: &str, modules: &[(&str, &str)], theme: Option<&ThemeVocabulary>) -> Result<Compiled, CompileError> {
    let find: Resolver<'_> = &|path, _| {
        let found = modules.iter().find(|(id, _)| *id == path).ok_or("missing module")?;
        Ok(ModuleSource { id: path.into(), text: found.1.into() })
    };
    let libraries = Libraries::standard();
    let options = Options { resolver: Some(find), lints: true, ..options(&libraries) };
    match theme {
        Some(theme) => loom_compiler::compile_with_theme(source, &options, theme, false),
        None => loom_compiler::compile(source, &options),
    }
}

pub fn list<T: Into<Value>>(items: impl IntoIterator<Item = T>) -> Value {
    Value::list(items.into_iter().map(Into::into).collect())
}

pub fn record<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Record(Record::from_pairs(fields.map(|(key, value)| (key.into(), value))))
}

pub fn input(value: &Value) -> Input<'static> {
    match value {
        Value::Null => Input::Null,
        Value::Bool(b) => Input::Bool(*b),
        Value::Int(n) => Input::Int(*n),
        Value::Double(d) => Input::Double(*d),
        Value::String(text) => Input::Text(text.to_string().leak()),
        Value::List(items) => Input::List(items.iter().map(input).collect::<Vec<_>>().leak()),
        Value::Record(fields) => Input::Record(fields.iter().map(|(key, value)| (&*key.to_string().leak(), input(value))).collect::<Vec<_>>().leak()),
        other => panic!("{other:?}"),
    }
}

pub fn read(values: Values<'_>, value: model::Value) -> Value {
    match value {
        model::Value::Null => Value::Null,
        model::Value::Bool(b) => Value::Bool(b),
        model::Value::Int(n) => Value::Int(n),
        model::Value::Double(d) => Value::Double(d),
        model::Value::String(id) => values.string(id).unwrap().into(),
        model::Value::List(range) => list(values.list(range).unwrap().iter().map(|&value| read(values, value))),
        model::Value::Record(id) => {
            let (keys, items) = values.record(id).unwrap();
            Value::Record(Record::from_pairs(keys.iter().zip(items).map(|(&key, &value)| (values.string(key).unwrap().into(), read(values, value)))))
        }
        other => panic!("{other:?}"),
    }
}

#[derive(Clone, Debug)]
pub struct Call {
    pub request: u64,
    pub branch: u8,
    pub name: String,
    pub arguments: Vec<Value>,
}

pub struct Page {
    pub session: Session<'static>,
}

impl Page {
    pub fn new(source: &str) -> Self {
        Self::of(&compile(source))
    }

    pub fn trusted(source: &str) -> Self {
        Self::open(&compile(source), Trust::App, &[], &[], Environment::default())
    }

    pub fn of(document: &Document) -> Self {
        Self::open(document, Trust::Untrusted, &[], &[], Environment::default())
    }

    pub fn open(document: &Document, trust: Trust, state: &[(&str, Value)], bindings: &[Binding<'static>], environment: Environment<'static>) -> Self {
        let bytes = document.encoded().unwrap().leak();
        let slot = |name: &str| SlotId(document.state.iter().position(|slot| &*slot.name == name).unwrap() as u32);
        let state: Vec<_> = state.iter().map(|(name, value)| (slot(name), input(value))).collect();
        let session = if trust == Trust::App {
            Session::open_with_environment(decode(bytes, DecodeProfile::Bundled).unwrap(), trust, &state, bindings, environment).unwrap()
        } else {
            Session::open_restricted_with_environment(bytes, trust, &state, bindings, environment).unwrap()
        };
        Self { session }
    }

    fn slot(&self, name: &str) -> SlotId {
        let document = self.session.document();
        SlotId(document.slots.iter().position(|slot| document.constants.string(slot.name) == Some(name)).unwrap() as u32)
    }

    pub fn has_slot(&self, name: &str) -> bool {
        let document = self.session.document();
        document.slots.iter().any(|slot| document.constants.string(slot.name) == Some(name))
    }

    pub fn set(&mut self, name: &str, value: impl Into<Value>) {
        let slot = self.slot(name);
        self.session.step(&[Event::Set(slot, input(&value.into()))]).unwrap();
    }

    pub fn value(&self, name: &str) -> Value {
        read(self.session.values(), self.session.state()[self.slot(name).0 as usize])
    }

    pub fn handle(&mut self, name: &str, arguments: &[Value]) {
        let arguments: Vec<_> = arguments.iter().map(input).collect();
        self.session.step(&[Event::Handler(name, &arguments)]).unwrap();
    }

    pub fn property(&self, instance: usize, key: PropKey) -> Option<Value> {
        let instance = self.session.instances()[instance];
        let properties = instance.properties.slice(self.session.properties()).unwrap();
        let found = properties.iter().rev().find(|property| property.key == key as u16 && property.action.is_none())?;
        Some(read(self.session.values(), found.value))
    }

    pub fn kinds(&self, kind: NodeKind) -> Vec<usize> {
        (0..self.session.instances().len()).filter(|&at| self.session.instances()[at].kind == kind as u8).collect()
    }

    pub fn texts(&self) -> Vec<String> {
        self.kinds(NodeKind::Text).into_iter().map(|at| self.property(at, PropKey::Text).unwrap_or(Value::Null).text()).collect()
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        (0..self.session.instances().len()).find(|&at| self.property(at, PropKey::Id).is_some_and(|value| value.text() == id))
    }

    pub fn act(&mut self, id: &str, key: PropKey, arguments: &[Value]) {
        let instance = self.find(id).unwrap_or_else(|| panic!("no element {id}")) as u32;
        let arguments: Vec<_> = arguments.iter().map(input).collect();
        self.session.step(&[Event::ActivateWith { instance, property: key as u16, arguments: &arguments }]).unwrap();
    }

    pub fn tap(&mut self, id: &str) {
        let instance = self.find(id).unwrap_or_else(|| panic!("no element {id}")) as u32;
        self.session.step(&[Event::Activate { instance, property: PropKey::OnTap as u16 }]).unwrap();
    }

    pub fn clock(&mut self, now: f64) {
        self.session.step(&[Event::Clock(now)]).unwrap();
    }

    pub fn calls(&self) -> Vec<Call> {
        let (session, document) = (&self.session, self.session.document());
        let started = session.effects().iter().filter_map(|effect| match effect {
            Effect::Await { request, branch, function, args, .. } => {
                let name = document.constants.string(document.functions[*function as usize]).unwrap();
                let arguments = args.iter().map(|&value| read(session.values(), value)).collect();
                Some(Call { request: *request, branch: *branch, name: name.into(), arguments })
            }
            _ => None,
        });
        started.collect()
    }

    pub fn call(&self) -> Call {
        let mut calls = self.calls();
        assert_eq!(calls.len(), 1);
        calls.remove(0)
    }

    pub fn cancelled(&self) -> Vec<u64> {
        self.session.effects().iter().filter_map(|effect| if let Effect::CancelAwait { request, .. } = effect { Some(*request) } else { None }).collect()
    }

    pub fn answer(&mut self, call: &Call, answer: Result<Value, Value>) {
        let answer = answer.as_ref().map(input).map_err(input);
        self.session.step(&[Event::Reply { request: call.request, branch: call.branch, answer }]).unwrap();
    }

    pub fn reply(&mut self, call: &Call, value: impl Into<Value>) {
        self.answer(call, Ok(value.into()));
    }

    pub fn waiting(&self) -> usize {
        self.session.pending_awaits().len()
    }

    pub fn performed(&self) -> Vec<(String, Vec<Value>)> {
        let (session, document) = (&self.session, self.session.document());
        let done = session.effects().iter().filter_map(|effect| match effect {
            Effect::Action { function, args, .. } => {
                let name = document.constants.string(document.functions[*function as usize]).unwrap();
                Some((name.into(), args.iter().map(|&value| read(session.values(), value)).collect()))
            }
            _ => None,
        });
        done.collect()
    }

    pub fn emitted(&self) -> Vec<(String, Vec<Value>)> {
        let values = self.session.values();
        self.session
            .effects()
            .iter()
            .filter_map(|effect| match effect {
                Effect::Emit { name, args, .. } => Some((values.string(*name).unwrap().into(), args.iter().map(|&value| read(values, value)).collect())),
                _ => None,
            })
            .collect()
    }
}

pub fn texts(source: &str) -> Vec<String> {
    Page::new(source).texts()
}

pub fn binding(name: &'static str, kind: Kind, access: Trust, arguments: [u8; 2]) -> Binding<'static> {
    Binding { name, kind, access, min_arguments: arguments[0], max_arguments: arguments[1], replies: &[] }
}

pub fn compiled_with_symbols(source: &str, symbols: bool) -> Compiled {
    let libraries = Libraries::standard();
    if symbols { loom_compiler::compile_with_source_map(source, &options(&libraries), None, false).unwrap().0 } else { compiled(source, &libraries).unwrap() }
}

pub fn mapped(source: &str) -> Document {
    compiled_with_symbols(source, true).document
}
