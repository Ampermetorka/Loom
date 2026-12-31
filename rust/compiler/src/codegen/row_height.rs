use super::{Codegen, CompileError, FunctionKind};
use crate::{ActionOp, BinaryOp, Instr, Node, NodeKind as K, PropKey as P, PropValue, Source, StateSlot, Value};
use std::collections::{HashMap, HashSet};

#[derive(PartialEq)]
enum Loading<'a> {
    Slot(i32),
    Item(i32, &'a [Instr]),
}

fn constrained(node: &Node, fixed: bool) -> bool {
    node.props.iter().any(|p| match p.key {
        P::Height => !fixed,
        P::MinHeight
        | P::MaxHeight
        | P::Grow
        | P::Aspect
        | P::Hidden
        | P::Animation
        | P::Transition
        | P::Padding
        | P::PaddingV
        | P::PaddingTop
        | P::PaddingBottom
        | P::Margin
        | P::MarginV
        | P::MarginTop
        | P::MarginBottom => true,
        _ => false,
    })
}

fn fixed_height(node: &Node) -> Option<f64> {
    if node.kind.is_transparent() || constrained(node, true) {
        return None;
    }
    let PropValue::Constant(value) = node.prop(P::Height)? else { return None };
    value.as_finite_double().filter(|h| *h > 0. && *h <= 4096.)
}

fn height_warning(before: f64, after: f64, file: Option<String>, line: u32, column: u32) -> CompileError {
    let (before, after) = (crate::number::description(before), crate::number::description(after));
    let mut warning = CompileError::new(
        format!(
            "This list row changes height from {before} to {after} points when its appearance request returns a non-nil value, which can move the surrounding rows while scrolling. Reserve the same height before and after the request with a frame on the row, and show the loading content inside it (loom docs troubleshooting)."
        ),
        line,
        column,
    );
    warning.file = file;
    warning.linted("row-height")
}

impl Codegen<'_> {
    fn loading_test(&self, index: i32, state: &[StateSlot], bound: &HashSet<i32>) -> Option<(Loading<'_>, bool)> {
        let code = &self.exprs[index as usize].code;
        if !(3..=6).contains(&code.len()) {
            return None;
        }
        let (Instr::Binary(op @ (BinaryOp::Eq | BinaryOp::Ne)), operands) = code.split_last()? else { return None };
        let read = if let [Instr::Push(Value::Null), rest @ ..] = operands {
            rest
        } else if let [rest @ .., Instr::Push(Value::Null)] = operands {
            rest
        } else {
            return None;
        };
        let [Instr::Slot(slot), rest @ ..] = read else { return None };
        let initial = &state.get(*slot as usize)?.initial;
        if bound.contains(slot) {
            return None;
        }
        let target = match rest {
            [] if *initial == Value::Null => Loading::Slot(*slot),
            [key @ .., Instr::Index]
                if initial.as_record().is_some_and(|r| r.is_empty())
                    && matches!(
                        key,
                        [Instr::Local(_) | Instr::LocalField(..)] | [Instr::Local(_), Instr::Field(_)]
                    ) =>
            {
                Loading::Item(*slot, key)
            }
            _ => return None,
        };
        Some((target, *op == BinaryOp::Eq))
    }

    fn sets_result(
        &self,
        appearance: Option<&PropValue>,
        target: &Loading<'_>,
        state: &[StateSlot],
        bound: &HashSet<i32>,
    ) -> bool {
        let Some(PropValue::Action(i)) = appearance else { return false };
        let mut ops = self.actions[*i as usize].ops.as_slice();
        if let [ActionOp::IfElse { cond, then, otherwise }] = ops
            && let Some((test, missing)) = self.loading_test(*cond, state, bound)
            && test == *target
        {
            let (run, skip) = if missing { (then, otherwise) } else { (otherwise, then) };
            if !skip.is_empty() {
                return false;
            }
            ops = run;
        }
        let captured = match (ops, target) {
            ([ActionOp::SetLocal { index, expr }, _], Loading::Item(_, key))
                if self.exprs[*expr as usize].code == *key =>
            {
                Some(*index)
            }
            ([_], _) => None,
            _ => return false,
        };
        let Some(ActionOp::AwaitHost { function, site, .. }) = ops.last() else { return false };
        if site.result_local < 0 || site.resume < 0 {
            return false;
        }
        let result = self
            .libraries
            .function_of_kind(&self.functions[*function as usize], FunctionKind::Async)
            .and_then(|f| f.return_type.as_deref());
        if matches!(result, None | Some("nil" | "void")) {
            return false;
        }
        let continuation = &self.actions[site.resume as usize].ops;
        let result_local = [Instr::Local(site.result_local)];
        match (target, continuation.as_slice()) {
            (Loading::Slot(slot), [ActionOp::Set { slot: dest, expr }]) => {
                slot == dest && self.exprs[*expr as usize].code == result_local
            }
            (Loading::Item(slot, key), [ActionOp::SetIndex { slot: dest, index, expr }]) => {
                let index = &self.exprs[*index as usize].code;
                slot == dest
                    && self.exprs[*expr as usize].code == result_local
                    && captured.map_or_else(|| index == key, |local| *index == [Instr::Local(local)])
            }
            _ => false,
        }
    }

    fn late_height(&self, node: &Node, state: &[StateSlot], bound: &HashSet<i32>) -> Option<(f64, f64, i32)> {
        let items = node.prop(P::Items)?;
        if matches!(items, PropValue::Constant(v) if v.as_list().is_some_and(|l| l.is_empty()) || v.as_record().is_some_and(|r| r.is_empty()))
        {
            return None;
        }
        let [first] = node.children.as_slice() else { return None };
        let row = &self.nodes[*first as usize];
        let (conditional, appear) = if row.kind == K::Conditional {
            (row, None)
        } else {
            if !matches!(row.kind, K::Vstack | K::Zstack) || constrained(row, false) {
                return None;
            }
            let [child] = row.children.as_slice() else { return None };
            (&self.nodes[*child as usize], row.prop(P::OnAppear))
        };
        if conditional.kind != K::Conditional {
            return None;
        }
        let [yes, no] = conditional.children.as_slice() else { return None };
        let PropValue::Expr(condition) = conditional.prop(P::Condition)? else { return None };
        let (target, missing) = self.loading_test(*condition, state, bound)?;
        let child = |i: i32| {
            let group = &self.nodes[i as usize];
            if group.kind != K::Group {
                return None;
            }
            let [child] = group.children.as_slice() else { return None };
            Some(*child)
        };
        let (yes, no) = (child(*yes)?, child(*no)?);
        let (before, after) = if missing { (yes, no) } else { (no, yes) };
        let placeholder = &self.nodes[before as usize];
        let heights = (fixed_height(placeholder)?, fixed_height(&self.nodes[after as usize])?);
        ((heights.0 - heights.1).abs() >= 2.
            && (self.sets_result(appear, &target, state, bound)
                || self.sets_result(placeholder.prop(P::OnAppear), &target, state, bound)))
        .then_some((heights.0, heights.1, before))
    }

    pub(super) fn warn_about_rows(
        &mut self,
        root: i32,
        written: &HashSet<i32>,
        growing: Option<&HashSet<String>>,
        state: &[StateSlot],
        sources: &[Source],
    ) {
        let bound: HashSet<_> = sources.iter().map(|s| s.slot).collect();
        let mut pending = vec![(root, None::<i32>)];
        let mut eager = HashSet::new();
        let mut heights = HashSet::new();
        let mut effects = Vec::new();
        let mut fallback = HashMap::new();
        while let Some((index, parent)) = pending.pop() {
            let node = &self.nodes[index as usize];
            if node.kind == K::ForEach {
                let parent_node = parent.map(|i| &self.nodes[i as usize]);
                let warning = self.dynamic_repeat_warnings.get(&index);
                if let Some(warning) = warning
                    && self.constant_repeat_slots.get(&index).is_none_or(|s| written.contains(s))
                {
                    if parent_node.is_some_and(|p| matches!(p.kind, K::List | K::Hlist)) {
                        self.row_effects(&node.children, &mut effects);
                    } else if !self.func_bounded_repeats.contains(&index) {
                        let place =
                            format!("{}:{}:{}", warning.file.as_deref().unwrap_or(""), warning.line, warning.column);
                        if growing.is_none_or(|set| set.contains(&place)) && eager.insert(place) {
                            self.warnings.push(warning.clone());
                        }
                    }
                }
                if self.performance_checks
                    && parent_node.is_some_and(|p| {
                        p.kind == K::List && p.prop(P::Columns).is_none() && p.prop(P::MinCellWidth).is_none()
                    })
                    && let Some((before, after, placeholder)) = self.late_height(node, state, &bound)
                {
                    if let Some(site) = warning {
                        if heights.insert((site.file.clone(), site.line, site.column)) {
                            self.warnings.push(height_warning(
                                before,
                                after,
                                site.file.clone(),
                                site.line,
                                site.column,
                            ));
                        }
                    } else {
                        fallback.insert(placeholder, (before, after));
                    }
                }
            }
            let container = if node.kind.is_transparent() { parent } else { Some(index) };
            pending.extend(node.children.iter().rev().map(|&child| (child, container)));
        }
        self.warn_at_node_sites(effects, "row-effect");
        if fallback.is_empty() {
            return;
        }
        let Some(sites) = &self.view_sites else { return };
        for index in &self.repeated.sites {
            let Some(&(before, after)) = fallback.get(index) else { continue };
            let Some(site) = sites.symbols.node_sites.get(index) else { continue };
            let file = if site.file.as_deref() == self.source_id {
                None
            } else if let Some(name) = &site.file
                && self.modules.as_ref().is_some_and(|g| g.sources.values().any(|f| f == name.as_ref()))
            {
                Some(name.to_string())
            } else {
                continue;
            };
            if heights.insert((file.clone(), site.line, site.column)) {
                self.warnings.push(height_warning(before, after, file, site.line, site.column));
            }
        }
    }
}
