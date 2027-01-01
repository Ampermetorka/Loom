use super::{Codegen, PRELUDE_BASE};
use super::repair::{Hoist, Shared};
use crate::syntax::{ArgValue, Expr, FileAst, Location, PureFunction, View};
use crate::{BinaryOp, Builtin, CompileError, EachOp, NodeKind, UnaryOp};
use std::collections::{HashMap, HashSet};

const UNKNOWN: u64 = 1 << 63;
const LIMIT: usize = 32;
const TEXT_LIMIT: usize = 200;

#[derive(Default, Clone)]
struct Seen<'a> {
    levels: u64,
    list: Option<i32>,
    searched: HashSet<i32>,
    repeats: Vec<(&'a str, Location, bool)>,
}

impl<'a> Seen<'a> {
    fn unknown() -> Self {
        Self { levels: UNKNOWN, ..Self::default() }
    }
    fn plus(mut self, other: Self) -> Self {
        self.levels |= other.levels;
        self.list = None;
        if self.searched.len() + other.searched.len() <= LIMIT && self.repeats.len() + other.repeats.len() <= LIMIT {
            self.searched.extend(other.searched);
            self.repeats.extend(other.repeats);
        }
        self
    }
}

#[derive(Clone)]
struct Pass<'a> {
    list: i32,
    level: u64,
    items: &'a Expr,
    kind: &'a str,
    loc: Location,
    inner: HashSet<&'a str>,
}

struct Scans<'a, 'b> {
    file: &'a FileAst,
    codegen: &'a Codegen<'b>,
    states: HashSet<&'a str>,
    functions: HashMap<&'a str, &'a PureFunction>,
    summaries: HashMap<&'a str, Seen<'a>>,
    running: Vec<&'a PureFunction>,
    scope: HashMap<&'a str, (u64, Option<i32>)>,
    pass: Option<Pass<'a>>,
    level: u64,
    depth: usize,
    lists: HashMap<(i32, &'a str), i32>,
    last_list: i32,
    warnings: Vec<CompileError>,
    lambdas: HashSet<&'a str>,
    shared: Vec<(usize, Shared<'a>)>,
}

pub(super) fn warnings<'a>(file: &'a FileAst, source: &str, codegen: &'a Codegen<'_>) -> Vec<CompileError> {
    let mut scans = Scans {
        file,
        codegen,
        states: file
            .state
            .iter()
            .filter(|(name, _, _)| !file.constant_names.contains(name))
            .map(|(name, _, _)| name.as_str())
            .collect(),
        functions: HashMap::new(),
        summaries: HashMap::new(),
        running: Vec::new(),
        scope: HashMap::new(),
        pass: None,
        level: 1,
        depth: 0,
        lists: HashMap::new(),
        last_list: 0,
        warnings: Vec::new(),
        lambdas: HashSet::new(),
        shared: Vec::new(),
    };
    for f in file.functions.iter().chain(codegen.file.functions.iter().filter(|f| f.name.starts_with('@'))) {
        scans.functions.entry(&f.name).or_insert(f);
    }
    for f in &file.functions {
        scans.summary(f);
    }
    let mut components: Vec<_> = file.components.values().collect();
    components.sort_by_key(|c| c.loc.offset);
    for c in components {
        scans.scope.clear();
        for (name, _) in &c.params {
            scans.scope.insert(name, (0, None));
        }
        scans.show(&c.body);
    }
    scans.scope.clear();
    scans.show(&file.roots);
    if !codegen.charge(0) {
        return Vec::new();
    }
    if !scans.shared.is_empty() {
        let mut hoist = Hoist::new(source);
        for (index, call) in &scans.shared {
            scans.warnings[*index].fix = hoist.fix(call, &scans.shared);
        }
    }
    scans.warnings.sort_by_key(|w| (w.line, w.column));
    scans.warnings
}

impl<'a> Scans<'a, '_> {
    fn symbol(&self, name: &str, loc: Location) -> String {
        let module = match loc.offset / PRELUDE_BASE {
            0 => 0,
            origin => origin as i32 - 1,
        };
        self.codegen.symbol(name, module)
    }

    fn function(&self, name: &str, loc: Location) -> Option<&'a PureFunction> {
        self.functions.get(self.symbol(name, loc).as_str()).copied()
    }

    fn imported_constant(&self, name: &str, loc: Location) -> bool {
        self.codegen.modules.as_ref().is_some_and(|m| m.constants.contains_key(&self.symbol(name, loc)))
    }

    fn list(&mut self, path: Option<(i32, &'a str)>) -> i32 {
        if let Some(i) = path.and_then(|p| self.lists.get(&p)) {
            return *i;
        }
        self.last_list += 1;
        if let Some(p) = path {
            self.lists.insert(p, self.last_list);
        }
        self.last_list
    }

    fn enter(&mut self) -> bool {
        self.depth += 1;
        self.codegen.charge(if self.depth > 64 { 10_000_001 } else { 1 })
    }

    fn inside(
        &mut self,
        list: Option<i32>,
        items: &'a Expr,
        kind: &'a str,
        loc: Location,
        names: impl Iterator<Item = &'a str> + Clone,
        body: impl FnOnce(&mut Self),
    ) {
        let outer = (self.pass.take(), self.lambdas.clone(), self.level);
        self.level <<= 1;
        if kind != "loop" {
            self.lambdas.extend(names.clone());
        }
        self.pass = list.filter(|&i| i >= 0).map(|list| Pass {
            list,
            level: self.level,
            items,
            kind,
            loc,
            inner: self.lambdas.iter().copied().chain(names.clone()).collect(),
        });
        let mut saved = Vec::new();
        for name in names {
            let list = self.list(None);
            saved.push((name, self.scope.insert(name, (self.level, Some(list)))));
        }
        body(self);
        self.restore(saved);
        (self.pass, self.lambdas, self.level) = outer;
    }

    fn restore(&mut self, saved: Vec<(&'a str, Option<(u64, Option<i32>)>)>) {
        for (name, old) in saved.into_iter().rev() {
            if let Some(binding) = old {
                self.scope.insert(name, binding);
            } else {
                self.scope.remove(name);
            }
        }
    }

    fn summary(&mut self, f: &'a PureFunction) -> Seen<'a> {
        if let Some(known) = self.summaries.get(f.name.as_str()) {
            return known.clone();
        }
        if self.running.iter().any(|g| g.name == f.name) {
            return Seen::unknown();
        }
        let outer = (std::mem::take(&mut self.scope), self.pass.take(), self.level);
        self.running.push(f);
        self.level = 1;
        for (i, name) in f.params.iter().enumerate() {
            self.scope.insert(name, (0, Some(-1 - i as i32)));
        }
        let mut all = Seen::default();
        if let Some(bindings) = self.file.func_bindings.get(&f.name) {
            for b in bindings.iter() {
                let value = self.value(&b.value);
                self.scope.insert(&b.name, (value.levels, value.list));
                all = all.plus(value);
            }
        }
        let result = self.value(&f.body);
        let list = result.list;
        all = all.plus(result);
        all.list = list;
        all.repeats.clear();
        if f.name.starts_with('@') {
            all.searched.clear();
        }
        (self.scope, self.pass, self.level) = outer;
        self.running.pop();
        self.summaries.insert(&f.name, all.clone());
        all
    }

    fn show(&mut self, views: &'a [View]) {
        if !self.enter() {
            self.depth -= 1;
            return;
        }
        let outer = self.pass.clone();
        let mut saved = Vec::new();
        for view in views {
            match view {
                View::Local(name, expression, ..) => {
                    let value = self.report(expression);
                    saved.push((name.as_str(), self.scope.insert(name, (value.levels, value.list))));
                    if let Some(p) = &mut self.pass {
                        p.inner.insert(name);
                    }
                }
                View::Conditional(condition, yes, no) => {
                    let test = self.report(condition);
                    if self.reads_row(&test) {
                        self.pass = None;
                    }
                    if !matches!(condition,Expr::Binary(BinaryOp::Lt|BinaryOp::Le,a,b) if matches!(&**a,Expr::Call(name,..) if name=="count") && matches!(&**b,Expr::Literal(_)))
                    {
                        self.show(yes);
                    }
                    self.show(no.as_deref().unwrap_or_default());
                }
                View::ForEach { inline: false, item, index, items, key, body, loc, .. } => {
                    let list = self.report(items).list;
                    self.inside(
                        list,
                        items,
                        "loop",
                        *loc,
                        std::iter::once(item.as_str()).chain(index.as_deref()),
                        |s| {
                            if let Some(key) = key {
                                s.report(key);
                            }
                            s.show(body);
                        },
                    );
                }
                View::Call { name, args, children, modifiers, .. } => {
                    let builtin = NodeKind::named(name).is_some() && !self.file.components.contains_key(name);
                    if !builtin {
                        self.pass = None;
                    }
                    for a in args.iter().chain(modifiers.iter().flat_map(|m| &m.args)) {
                        if let ArgValue::Expr(e) = &a.value {
                            self.report(e);
                        }
                    }
                    let container = matches!(
                        name.as_str(),
                        "VStack"
                            | "HStack"
                            | "ZStack"
                            | "Group"
                            | "ScrollView"
                            | "Scroll"
                            | "List"
                            | "LazyVStack"
                            | "LazyGrid"
                            | "LazyVGrid"
                            | "HList"
                            | "LazyHStack"
                    );
                    if !container || modifiers.iter().any(|m| m.name == "hidden") {
                        self.pass = None;
                    }
                    if container || !builtin {
                        self.show(children.as_deref().unwrap_or_default());
                    }
                }
                View::ForEach { inline: true, .. } | View::Content | View::Slot(..) => {}
            }
            self.pass = outer.clone();
        }
        self.restore(saved);
        self.depth -= 1;
    }

    fn reads_row(&self, seen: &Seen<'_>) -> bool {
        self.pass.as_ref().is_some_and(|p| seen.levels >= p.level)
    }

    fn report(&mut self, expression: &'a Expr) -> Seen<'a> {
        let seen = self.value(expression);
        let Some(pass) = &self.pass else { return seen };
        if seen.repeats.is_empty() || !self.codegen.charge(0) {
            return seen;
        }
        let Some(list) = self.name(pass.items) else { return seen };
        for &(search, call, shared) in &seen.repeats {
            if self.warnings.len() >= 100 || search.len() > TEXT_LIMIT {
                continue;
            }
            if shared {
                self.shared.push((
                    self.warnings.len(),
                    Shared {
                        search,
                        offset: call.offset as usize,
                        pass: pass.loc.offset as usize,
                        inner: pass.inner.clone(),
                    },
                ));
            }
            self.warnings.push(CompileError::new(format!("{search} goes through the whole list {list} again for every item of the {} at {}:{}. Work it out once before that, or build a dictionary there with groupBy and look each item up in it (the troubleshooting topic, Search a list once)",pass.kind,pass.loc.line,pass.loc.column),call.line,call.column).linted("repeated-search"));
        }
        seen
    }

    fn values(&mut self, expressions: impl IntoIterator<Item = &'a Expr>) -> Seen<'a> {
        expressions.into_iter().fold(Seen::default(), |all, e| all.plus(self.value(e)))
    }

    fn value(&mut self, expr: &'a Expr) -> Seen<'a> {
        if !self.enter() {
            self.depth -= 1;
            return Seen::unknown();
        }
        let result = match expr {
            Expr::Literal(_) | Expr::EnumCase(_) => Seen::default(),
            Expr::Ident(name, loc) => {
                if let Some(&(levels, list)) = self.scope.get(name.as_str()) {
                    Seen { levels, list, ..Seen::default() }
                } else if self.imported_constant(name, *loc) {
                    Seen::default()
                } else if self.states.contains(name.as_str()) {
                    Seen { list: Some(self.list(Some((0, name)))), ..Seen::default() }
                } else if self.file.constant_names.contains(name) {
                    Seen::default()
                } else {
                    Seen::unknown()
                }
            }
            Expr::Interpolation(parts) | Expr::List(parts) => self.values(parts),
            Expr::Record(fields) => self.values(fields.iter().map(|(_, e)| e)),
            Expr::Unary(_, operand) => self.values([&**operand]),
            Expr::Binary(op, left, right) => {
                let first = self.value(left);
                let mut second = self.value(right);
                if matches!(op, BinaryOp::And | BinaryOp::Or | BinaryOp::Coalesce) && self.reads_row(&first) {
                    second.repeats.clear();
                }
                let list = first.list;
                let mut value = first.plus(second);
                if *op == BinaryOp::Coalesce {
                    value.list = list;
                }
                value
            }
            Expr::Ternary(condition, yes, no) => {
                let test = self.value(condition);
                let mut branches = self.value(yes).plus(self.value(no));
                if self.reads_row(&test) {
                    branches.repeats.clear();
                }
                test.plus(branches)
            }
            Expr::Field(base, name, _)
                if matches!(&**base, Expr::Ident(alias, loc) if !self.scope.contains_key(alias.as_str())
                    && self.imported_constant(&format!("{alias}.{name}"), *loc)) =>
            {
                Seen::default()
            }
            Expr::Field(base, name, _) => {
                let mut seen = self.value(base);
                seen.list = seen.list.filter(|&i| i >= 0).map(|i| self.list(Some((i, name))));
                seen
            }
            Expr::Index(base, position) => self.values([&**base, &**position]),
            Expr::Call(name, args, loc) => {
                let mut seen = if self.scope.contains_key(name.as_str()) {
                    Seen::unknown().plus(self.values(args))
                } else {
                    self.call(name, args, *loc)
                };
                if let Some(pass) = &self.pass
                    && seen.levels < pass.level
                    && seen.searched.contains(&pass.list)
                    && (self.function(name, *loc).is_some() || seen.repeats.is_empty())
                {
                    seen.repeats = vec![(name, *loc, true)];
                }
                seen
            }
            Expr::Binding(..) | Expr::Lambda(..) | Expr::Await { .. } => Seen::unknown(),
        };
        self.depth -= 1;
        result
    }

    fn call(&mut self, name: &'a str, args: &'a [Expr], loc: Location) -> Seen<'a> {
        if EachOp::named(name).is_some()
            && args.len() > 1
            && let Some(Expr::Lambda(params, body, _)) = args.last()
        {
            return self.each(name, args, params, body, loc);
        }
        let mut given = Vec::with_capacity(args.len());
        let mut seen = Seen::default();
        for arg in args {
            let value = self.value(arg);
            given.push(value.list);
            seen = seen.plus(value);
        }
        let Some(function) = self.function(name, loc) else {
            if Builtin::named(name).is_none() && EachOp::named(name).is_none()
                || matches!(name, "random" | "uuid" | "relativeDate")
            {
                seen.levels |= UNKNOWN;
            }
            if matches!(name, "sort" | "reverse" | "sortBy" | "map") {
                seen.list = given.first().copied().flatten();
            }
            return seen;
        };
        let inside = self.summary(function);
        let outside =
            |list: i32| if list > 0 { Some(list) } else { given.get((-1 - list) as usize).copied().flatten() };
        seen = seen.plus(Seen {
            levels: inside.levels,
            searched: inside.searched.into_iter().filter_map(outside).collect(),
            ..Seen::default()
        });
        seen.list = inside.list.and_then(outside);
        seen
    }

    fn each(
        &mut self,
        name: &'a str,
        args: &'a [Expr],
        params: &'a [String],
        body: &'a Expr,
        loc: Location,
    ) -> Seen<'a> {
        let input = self.value(&args[0]);
        let list = input.list;
        let mut seen = self.values(&args[1..args.len() - 1]).plus(input);
        let mut result = Seen::default();
        self.inside(list, &args[0], name, loc, params.iter().map(String::as_str), |s| result = s.report(body));
        result.searched.extend(list);
        seen = seen.plus(Seen {
            levels: result.levels & !(self.level << 1),
            searched: result.searched,
            ..Seen::default()
        });
        if matches!(name, "map" | "sortBy") {
            seen.list = list;
        }
        if name == "filter"
            && list.is_some()
            && leaves_out(body)
            && self.running.last().is_none_or(|f| f.params.is_empty())
        {
            let id = self.list(None);
            seen.list = Some(id);
            seen.searched.insert(id);
        }
        if self.pass.as_ref().is_some_and(|p| list == Some(p.list))
            && matches!(name, "filter" | "any" | "count" | "len" | "first" | "find")
            && params.len() == 1
            && seen.levels & UNKNOWN == 0
            && self.looks_up(body, &params[0])
        {
            seen.repeats = vec![(name, loc, false)];
        }
        seen
    }

    fn looks_up(&mut self, test: &'a Expr, item: &str) -> bool {
        if !self.codegen.charge(0) {
            return false;
        }
        let Expr::Binary(op, left, right) = test else { return false };
        if *op == BinaryOp::And {
            return self.looks_up(left, item) || self.looks_up(right, item);
        }
        let (Some(first), Some(second)) = (root(left), root(right)) else { return false };
        if *op != BinaryOp::Eq || (first == item) == (second == item) {
            return false;
        }
        let seen = self.value(if first == item { right } else { left });
        self.reads_row(&seen)
    }

    fn name(&self, items: &Expr) -> Option<String> {
        let name = match items {
            Expr::Binary(BinaryOp::Coalesce, items, _) => return self.name(items),
            Expr::Call(function, args, loc) if self.function(function, *loc).is_none() => {
                return self.name(args.first()?);
            }
            Expr::Call(function, ..) if function.len() <= TEXT_LIMIT => format!("{function}()"),
            Expr::Field(base, field, _) if field.len() <= TEXT_LIMIT => format!("{}.{field}", self.name(base)?),
            Expr::Ident(name, _) if name.len() <= TEXT_LIMIT => name.clone(),
            _ => return None,
        };
        (name.len() <= TEXT_LIMIT).then_some(name)
    }
}

fn root(mut expr: &Expr) -> Option<&str> {
    while let Expr::Field(base, ..) = expr {
        expr = base;
    }
    if let Expr::Ident(name, _) = expr { Some(name) } else { None }
}

fn leaves_out(test: &Expr) -> bool {
    match test {
        Expr::Binary(BinaryOp::And, a, b) => leaves_out(a) && leaves_out(b),
        Expr::Binary(BinaryOp::Ne, ..) => true,
        Expr::Unary(UnaryOp::Not, e) => matches!(&**e, Expr::Call(..) | Expr::Field(..)),
        _ => false,
    }
}

#[test]
fn repeated_scans_and_utf16_edits_match_swift() {
    use crate::{Options, Trust, Value, compile_with_performance_checks, libraries::Libraries};
    use std::fmt::Write;
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let mut count = 0;
    for line in include_str!("../../tests/fixtures/scans.jsonl").lines() {
        let Some(Value::List(pair)) = crate::json::parse(line) else { panic!("invalid comparison") };
        let source = format!(
            "state items = []\nstate others = []\nstate me = 1\nstate open = false\n{}",
            pair[0].as_str().unwrap()
        );
        let compiled = compile_with_performance_checks(&source, &options).unwrap_or_else(|e| panic!("{source}: {e}"));
        let mut messages = Vec::new();
        let mut places = HashSet::new();
        for warning in compiled.warnings.into_iter().filter(|w| w.message.contains("goes through the whole list ")) {
            assert!(!warning.strict);
            assert!(places.insert((warning.line, warning.column)));
            let mut message = warning.to_string();
            if let Some(fix) = warning.fix {
                for edit in fix.0 {
                    write!(&mut message, "\n{} {} -> {}", edit.offset, edit.old, edit.new).unwrap();
                }
            }
            messages.push(message);
        }
        assert_eq!(messages.join("\n"), pair[1].as_str().unwrap(), "{source}");
        count += 1;
    }
    assert_eq!(count, 100);
}
