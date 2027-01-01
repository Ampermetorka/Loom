use super::modules::ModuleGraph;
use crate::{
    BinaryOp, Value,
    syntax::{ArgValue, Expr, FileAst, PureFunction, View},
};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

const LIMIT: usize = 20_000;
type Scope<'a> = Rc<HashMap<&'a str, bool>>;

struct Analysis<'a> {
    file: &'a FileAst,
    modules: Option<&'a ModuleGraph>,
    words: HashSet<String>,
    functions: HashMap<&'a str, &'a PureFunction>,
    scope: Scope<'a>,
    arguments: HashMap<(&'a str, &'a str), bool>,
    loops: HashSet<String>,
    steps: usize,
    module: i32,
}

pub(super) fn places(file: &FileAst, modules: Option<&ModuleGraph>, words: &[Value]) -> HashSet<String> {
    let mut functions = HashMap::new();
    for function in &file.functions {
        functions.entry(function.name.as_str()).or_insert(function);
    }
    let mut analysis = Analysis {
        file,
        modules,
        words: words.iter().map(Value::text).collect(),
        functions,
        scope: Scope::default(),
        arguments: HashMap::new(),
        loops: HashSet::new(),
        steps: 0,
        module: 0,
    };
    for _ in 0..3 {
        analysis.loops.clear();
        analysis.show(&file.roots);
        for (name, component) in &file.components {
            analysis.scope = Rc::new(
                component
                    .params
                    .iter()
                    .map(|(p, _)| {
                        let grows = analysis
                            .arguments
                            .get(&(name.as_str(), p.as_str()))
                            .copied()
                            .unwrap_or_else(|| analysis.grows(p));
                        (p.as_str(), grows)
                    })
                    .collect(),
            );
            analysis.module = modules.and_then(|m| m.origins.get(name)).copied().unwrap_or(0);
            analysis.show(&component.body);
            analysis.scope = Scope::default();
            analysis.module = 0;
        }
    }
    analysis.loops
}

enum Work<'a> {
    Value(&'a Expr),
    Union,
    Field(bool),
    Enter(String, &'a str, &'a PureFunction, usize),
    Bind(&'a str),
    Leave(String, &'a str, Scope<'a>, i32),
}

impl<'a> Analysis<'a> {
    fn grows(&self, name: &str) -> bool {
        let last = name.char_indices().rfind(|(_, c)| c.is_uppercase()).map_or(0, |(i, _)| i);
        self.words.contains(&name[last..].to_lowercase())
    }

    fn linked(&self, name: &str) -> String {
        self.modules.map_or_else(|| name.to_owned(), |m| m.symbol(name, self.module))
    }

    fn show(&mut self, views: &'a [View]) {
        let outer = self.scope.clone();
        self.steps += views.len();
        for view in views {
            if self.steps >= LIMIT {
                break;
            }
            match view {
                View::Local(name, value, ..) => {
                    let grows = self.value(value).unwrap_or_else(|| self.grows(name));
                    Rc::make_mut(&mut self.scope).insert(name, grows);
                }
                View::Conditional(_, yes, no) => {
                    self.show(yes);
                    if let Some(no) = no {
                        self.show(no);
                    }
                }
                View::ForEach { inline: false, item, index, items, body, loc, .. } => {
                    if self.value(items) == Some(true) {
                        let file =
                            self.modules.and_then(|m| m.sources.get(&self.module)).map(String::as_str).unwrap_or("");
                        self.loops.insert(format!("{file}:{}:{}", loc.line, loc.column));
                    }
                    let around = self.scope.clone();
                    let scope = Rc::make_mut(&mut self.scope);
                    scope.insert(item, false);
                    if let Some(index) = index {
                        scope.insert(index, false);
                    }
                    self.show(body);
                    self.scope = around;
                }
                View::Call { name, args, children, .. } => {
                    let name = self.linked(name);
                    if let Some((name, component)) = self.file.components.get_key_value(&name) {
                        for (index, arg) in args.iter().enumerate() {
                            if let ArgValue::Expr(value) = &arg.value
                                && let Some(param) =
                                    arg.label.as_deref().or_else(|| component.params.get(index).map(|p| p.0.as_str()))
                            {
                                let grows = self.value(value).unwrap_or_else(|| self.grows(param));
                                *self.arguments.entry((name.as_str(), param)).or_default() |= grows;
                            }
                        }
                    }
                    if let Some(children) = children {
                        self.show(children);
                    }
                }
                View::Slot(_, params, body, _) => {
                    let around = self.scope.clone();
                    for param in params {
                        if let Expr::Ident(name, _) = param {
                            Rc::make_mut(&mut self.scope).insert(name, false);
                        }
                    }
                    if let Some(body) = body {
                        self.show(body);
                    }
                    self.scope = around;
                }
                View::ForEach { .. } | View::Content => {}
            }
        }
        self.scope = outer;
    }

    fn imported_constant(&self, name: &str) -> bool {
        self.modules.is_some_and(|m| m.constants.contains_key(&self.linked(name)))
    }

    fn constant(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Literal(_) => true,
            Expr::Ident(name, _) => self.file.constant_names.contains(name) || self.imported_constant(name),
            Expr::Field(base, name, _) => {
                matches!(&**base, Expr::Ident(alias, _) if self.imported_constant(&format!("{alias}.{name}")))
            }
            Expr::Call(name, args, _) if name == "min" => args.iter().any(|a| self.constant(a)),
            _ => false,
        }
    }

    fn value(&mut self, expr: &'a Expr) -> Option<bool> {
        let mut pending = vec![Work::Value(expr)];
        let mut results: Vec<Option<bool>> = Vec::new();
        let mut active = HashSet::new();
        while let Some(next) = pending.pop() {
            match next {
                Work::Value(expr) => {
                    self.steps += 1;
                    if self.steps >= LIMIT {
                        results.push(Some(false));
                        continue;
                    }
                    let result = match expr {
                        Expr::Ident(name, _) => {
                            Some(self.scope.get(name.as_str()).copied().unwrap_or_else(|| self.grows(name)))
                        }
                        Expr::Field(base, name, _) => {
                            let grows = self.grows(name);
                            if matches!(
                                name.as_str(),
                                "items" | "rows" | "list" | "entries" | "values" | "all" | "results" | "visible"
                            ) {
                                pending.extend([Work::Field(grows), Work::Value(base)]);
                                continue;
                            }
                            Some(grows)
                        }
                        Expr::Ternary(_, a, b) | Expr::Binary(BinaryOp::Add | BinaryOp::Coalesce, a, b) => {
                            pending.extend([Work::Union, Work::Value(b), Work::Value(a)]);
                            continue;
                        }
                        Expr::Literal(_) | Expr::List(_) | Expr::Record(_) => Some(false),
                        Expr::Call(name, args, _) => {
                            if name == "range"
                                || name == "slice"
                                    && args.len() == 3
                                    && !matches!(&args[2],Expr::Call(n, ..) if n=="count")
                                    && (!matches!(&args[1], Expr::Literal(_)) || self.constant(&args[2]))
                            {
                                Some(false)
                            } else {
                                let callee = self.linked(name);
                                if let Some(&function) = self.functions.get(callee.as_str())
                                    && active.insert(callee.clone())
                                {
                                    pending.push(Work::Enter(callee, name, function, args.len()));
                                    pending.extend(args.iter().rev().map(Work::Value));
                                    continue;
                                }
                                if matches!(
                                    name.as_str(),
                                    "filter"
                                        | "sortBy"
                                        | "sort"
                                        | "map"
                                        | "reverse"
                                        | "unique"
                                        | "slice"
                                        | "chunk"
                                        | "keys"
                                        | "groupBy"
                                        | "flatten"
                                ) && let Some(first) = args.first()
                                {
                                    pending.push(Work::Value(first));
                                    continue;
                                }
                                None
                            }
                        }
                        _ => None,
                    };
                    results.push(result);
                }
                Work::Field(grows) => {
                    let base = results.pop().flatten().unwrap_or(false);
                    results.push(Some(base || grows));
                }
                Work::Union => {
                    let b = results.pop().flatten().unwrap_or(false);
                    let a = results.pop().flatten().unwrap_or(false);
                    results.push(Some(a || b));
                }
                Work::Enter(callee, name, function, count) => {
                    let start = results.len() - count;
                    let mut scope = HashMap::new();
                    for (param, arg) in function.params.iter().zip(&results[start..]) {
                        scope.entry(param.as_str()).or_insert(arg.unwrap_or(false));
                    }
                    results.truncate(start);
                    let old = std::mem::replace(&mut self.scope, Rc::new(scope));
                    let bindings = self.file.func_bindings.get(&callee);
                    let origin = self.modules.and_then(|m| m.origins.get(&callee)).copied().unwrap_or(0);
                    let around = std::mem::replace(&mut self.module, origin);
                    pending.push(Work::Leave(callee, name, old, around));
                    pending.push(Work::Value(&function.body));
                    for binding in bindings.into_iter().flat_map(|b| b.iter()).rev() {
                        pending.extend([Work::Bind(&binding.name), Work::Value(&binding.value)]);
                    }
                }
                Work::Bind(name) => {
                    let value = results.pop().flatten().unwrap_or_else(|| self.grows(name));
                    Rc::make_mut(&mut self.scope).insert(name, value);
                }
                Work::Leave(callee, name, old, around) => {
                    self.scope = old;
                    self.module = around;
                    active.remove(&callee);
                    let found = results.pop().flatten().unwrap_or_else(|| self.grows(name));
                    results.push(Some(found));
                }
            }
        }
        results.pop().flatten()
    }
}
