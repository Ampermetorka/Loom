use super::{Codegen, error, repair::Repair};
use crate::syntax::{Expr as Ast, Handler, Stmt};
use crate::{ActionOp, BinaryOp, Document, Expr, Instr, PropKey, PropValue, Source, Trust, Value};
use std::collections::HashSet;

impl Codegen<'_> {
    pub(super) fn lint_idle_clocks(&mut self, doc: &mut Document, source: &str) {
        if !doc.sources.iter().any(|s| runs_forever(s, doc)) {
            return;
        }
        Expr::link(&mut doc.exprs);
        let read = self.slots_read_on_screen(doc);
        let mut repair = None;
        for (declared, clock) in self.file.sources.iter().zip(&doc.sources) {
            if !runs_forever(clock, doc)
                || read.contains(&(clock.slot as usize))
                || self.file.handlers.iter().any(|h| may_follow(&declared.slot, h))
            {
                continue;
            }
            let call = &declared.call;
            let slot = &declared.slot;
            let suggestion = instead_of(call, self.trust);
            let mut warning = error(
                format!(
                    "{call} keeps waking the app for as long as the screen is open and uses its battery, but nothing on the screen reads the state {slot}. {suggestion}, with true as the condition if it is right on purpose"
                ),
                Some(declared.loc),
            );
            if self.performance_checks {
                warning.fix = repair.get_or_insert_with(|| Repair::new(source)).remove_state(
                    source,
                    slot,
                    call,
                    declared.loc.offset as usize,
                );
            }
            self.warnings.push(warning.linted("idle-clock"));
        }
    }

    fn slots_read_on_screen(&self, doc: &Document) -> HashSet<usize> {
        let mut read = Reads::default();
        for prop in doc.nodes.iter().flat_map(|n| &n.props) {
            match prop.value {
                PropValue::Expr(i) => read.expr(doc, i),
                PropValue::Binding(slot) => {
                    read.slots.insert(slot as usize);
                }
                PropValue::Action(i) => {
                    let mut action = Reads::default();
                    action.collect(doc, i);
                    read.slots.extend(action.slots);
                    if action.later || prop.key == PropKey::OnChangeOf {
                        read.emitted.extend(action.emitted);
                    }
                }
                PropValue::Constant(_) => {}
            }
        }
        for source in &doc.sources {
            read.args(doc, &source.args);
        }
        for handler in &doc.handlers {
            let mut action = Reads::default();
            action.collect(doc, handler.action);
            if action.later || &*handler.name == "openingMeta" {
                read.slots.extend(action.slots);
            }
            if action.later {
                read.emitted.extend(action.emitted);
            }
        }
        let mut seen = HashSet::new();
        while let Some(name) = read.emitted.pop() {
            if seen.insert(name)
                && let Some(handler) = doc.handlers.iter().find(|h| &*h.name == name)
            {
                read.collect(doc, handler.action);
            }
        }
        let mut values: Vec<_> = doc.meta.values().iter().collect();
        while let Some(value) = values.pop() {
            match value {
                Value::String(s) => {
                    if let Some(slot) = self.slots.get(&**s) {
                        read.slots.insert(*slot as usize);
                    }
                }
                Value::List(items) => values.extend(items.iter()),
                Value::Record(fields) => values.extend(fields.values()),
                _ => {}
            }
        }
        read.slots
    }
}

fn instead_of(call: &str, trust: Trust) -> String {
    if call == "time.tick" {
        let prefix = if trust == Trust::App {
            "For an elapsed time read time.media() in the action and remove this state. Otherwise pass"
        } else {
            "Pass"
        };
        return format!("{prefix} when the clock should run, by position: time.tick(interval, 0, 0, condition)");
    }
    let uptime = if trust == Trust::App { " (time.media() for an elapsed time)" } else { "" };
    format!(
        "If your host has a current-time function, read it in the action and remove this state{uptime}. Otherwise pass when the clock should run, by position: time.now(interval, condition)"
    )
}

fn runs_forever(source: &Source, doc: &Document) -> bool {
    match &*doc.functions[source.function as usize] {
        "time.now" => source.args.len() < 2,
        "time.tick" if source.args.len() < 4 => {
            let Some(&index) = source.args.get(1) else { return true };
            matches!(&doc.exprs[index as usize].code[..], [Instr::Push(v)] if v.as_int().unwrap_or(0) <= 0)
        }
        _ => false,
    }
}

fn may_follow(slot: &str, handler: &Handler) -> bool {
    if handler.name != "change" {
        return false;
    }
    let Some(name) = handler.params.first() else { return !handler.body.is_empty() };
    !skips(slot, &handler.body, name)
}

fn skips(slot: &str, body: &[Stmt], name: &str) -> bool {
    body.iter()
        .all(|s| matches!(s, Stmt::IfElse(cond, _, other) if rules_out(slot, cond, name) && skips(slot, other, name)))
}

fn rules_out(slot: &str, test: &Ast, name: &str) -> bool {
    let Ast::Binary(op, a, b) = test else { return false };
    match op {
        BinaryOp::And => rules_out(slot, a, name) || rules_out(slot, b, name),
        BinaryOp::Or => rules_out(slot, a, name) && rules_out(slot, b, name),
        BinaryOp::Eq => match (&**a, &**b) {
            (Ast::Ident(left, _), Ast::Literal(Value::String(other)))
            | (Ast::Literal(Value::String(other)), Ast::Ident(left, _)) => left == name && &**other != slot,
            _ => false,
        },
        _ => false,
    }
}

#[derive(Default)]
struct Reads<'a> {
    slots: HashSet<usize>,
    emitted: Vec<&'a str>,
    later: bool,
}

impl<'a> Reads<'a> {
    fn expr(&mut self, doc: &Document, index: i32) {
        if let Some(e) = doc.exprs.get(index as usize) {
            self.slots.extend(e.deps());
        }
    }

    fn args(&mut self, doc: &Document, args: &[i32]) {
        for &i in args {
            self.expr(doc, i);
        }
    }

    fn collect(&mut self, doc: &'a Document, index: i32) {
        let mut pending = vec![index];
        let mut visited = HashSet::new();
        while let Some(i) = pending.pop() {
            if visited.insert(i)
                && let Some(action) = doc.actions.get(i as usize)
            {
                self.visit(doc, &action.ops, &mut pending);
            }
        }
    }

    fn visit(&mut self, doc: &Document, ops: &'a [ActionOp], pending: &mut Vec<i32>) {
        use ActionOp::*;
        for op in ops {
            match op {
                Set { expr, .. }
                | Append { expr, .. }
                | Bind { expr }
                | CancelTimer { expr }
                | SetLocal { expr, .. }
                | Remove { index: expr, .. } => self.expr(doc, *expr),
                Toggle { .. } => {}
                Emit { name, args } => {
                    self.emitted.push(name);
                    self.args(doc, args);
                }
                Host { args, .. } => self.args(doc, args),
                SetField { index, expr, .. } | SetIndex { index, expr, .. } => {
                    self.expr(doc, *index);
                    self.expr(doc, *expr);
                }
                Animate { ops, .. } => self.visit(doc, ops, pending),
                Timer { key, delay, ops, .. } => {
                    self.later = true;
                    if let Some(i) = key {
                        self.expr(doc, *i);
                    }
                    self.expr(doc, *delay);
                    self.visit(doc, ops, pending);
                }
                IfElse { cond, then, otherwise } => {
                    self.expr(doc, *cond);
                    self.visit(doc, then, pending);
                    self.visit(doc, otherwise, pending);
                }
                Jump { action } => pending.push(*action),
                AwaitHost { site, .. } | AwaitGroup { site, .. } => {
                    self.later = true;
                    self.expr(doc, site.timeout);
                    pending.extend([site.resume, site.on_error]);
                    if let AwaitHost { args, .. } = op {
                        self.args(doc, args);
                    }
                    if let AwaitGroup { branches, .. } = op {
                        for b in branches {
                            self.args(doc, &b.args);
                        }
                    }
                }
            }
        }
    }
}
