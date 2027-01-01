use super::*;
use crate::document::Instruction;
use crate::vm::IMAGE_SIZE;
use std::cell::RefCell;

#[derive(Clone, Copy)]
struct Read {
    instance: u32,
    property: usize,
    expression: ExprId,
    local: usize,
    group: u32,
    keys: [u8; 2],
    prefix: usize,
    depth: usize,
    flat: bool,
}

#[derive(Clone, Copy)]
struct Prefix {
    work: usize,
    held: [Value; 4],
}

const UNSHARED: u32 = u32::MAX;
const SHARED_VALUES: u8 = 8;

pub(super) struct Plan {
    pub owner: u32,
    captures: Vec<usize>,
    reads: Vec<Read>,
    groups: usize,
    kept: RefCell<Kept>,
}

#[derive(Default)]
struct Kept {
    shared: Shared,
    prefixes: Vec<Option<Prefix>>,
    spare: Vec<(u32, usize, Value)>,
}

#[derive(Clone, Copy)]
struct Memo {
    previous: u32,
    keys: [Value; 2],
    result: Value,
    work: usize,
}

#[derive(Default)]
struct Shared {
    heads: Vec<(u32, u8)>,
    memo: Vec<Memo>,
    #[cfg(test)]
    compared: usize,
}

impl Shared {
    fn clear(&mut self, groups: usize) {
        self.memo.clear();
        self.heads.clear();
        self.heads.resize(groups, (u32::MAX, 0));
    }

    fn find(&mut self, group: u32, keys: [Value; 2]) -> Option<Memo> {
        let mut at = self.heads[group as usize].0;
        while at != u32::MAX {
            #[cfg(test)]
            {
                self.compared += 1;
            }
            let entry = self.memo[at as usize];
            if same(entry.keys[0], keys[0]) && same(entry.keys[1], keys[1]) {
                return Some(entry);
            }
            at = entry.previous;
        }
        None
    }

    fn keep(&mut self, group: u32, keys: [Value; 2], result: Value, work: usize) {
        let (head, count) = &mut self.heads[group as usize];
        if *count < SHARED_VALUES {
            self.memo.push(Memo {
                previous: *head,
                keys,
                result,
                work,
            });
            *head = self.memo.len() as u32 - 1;
            *count += 1;
        }
    }
}

fn same(a: Value, b: Value) -> bool {
    match (a, b) {
        (Value::Double(a), Value::Double(b)) => a.to_bits() == b.to_bits(),
        (Value::Double(_), _) | (_, Value::Double(_)) => false,
        _ => a == b,
    }
}

fn flat_suffix(code: &[Instruction], from: usize, mut depth: usize) -> bool {
    for op in &code[from..] {
        match *op {
            Instruction::Push(_) | Instruction::Local(_) => depth += 1,
            Instruction::Unary(k) if k != 0 && depth >= 1 => {}
            Instruction::Binary(k) if k <= 4 && depth >= 2 => depth -= 1,
            _ => return false,
        }
        if depth > 12 {
            return false;
        }
    }
    depth >= 1
}

fn static_prefix(
    code: &[Instruction],
    position: u8,
    environment: Option<&crate::environment::Environment<'_>>,
) -> (usize, usize) {
    let mut depth = 0usize;
    let mut best = (0, 0);
    for (at, op) in code.iter().enumerate() {
        match *op {
            Instruction::Push(_) => depth += 1,
            Instruction::Local(i) if i != position => depth += 1,
            Instruction::Unary(_) if depth >= 1 => {}
            Instruction::Binary(_) if depth >= 2 => depth -= 1,
            Instruction::Call(call, n)
                if call != IMAGE_SIZE
                    && depth >= n as usize
                    && !environment.is_some_and(|env| env.handles(call)) =>
            {
                depth = depth - n as usize + 1
            }
            _ => break,
        }
        if (1..=4).contains(&depth) {
            best = (at + 1, depth);
        }
    }
    if best.0 >= 3 { best } else { (0, 0) }
}

pub(super) struct Update {
    plan: Option<Plan>,
    value: Value,
    properties: Vec<(u32, usize, Value)>,
}

impl Plan {
    fn build(turn: &mut Turn<'_, '_>, tree: &FrameState, owner: u32) -> Result<Option<Self>> {
        let doc = turn.doc;
        let source = &tree.instances[owner as usize];
        let position = doc
            .tree
            .node(source.node)
            .ok_or(Error::InvalidReference)?
            .locals;
        let mut plan = Self {
            owner,
            captures: Vec::new(),
            reads: Vec::new(),
            groups: 0,
            kept: RefCell::default(),
        };
        let mut distinct: crate::hashing::Map<(u32, [u8; 2]), u32> = crate::hashing::Map::default();
        for (index, item) in tree.instances.iter().enumerate().skip(owner as usize + 1) {
            if item.parent.is_none_or(|p| p < owner) {
                break;
            }
            if item.locals.count <= u32::from(position) {
                return Ok(None);
            }
            turn.budget.charge(1)?;
            let local = item.locals.start as usize + position as usize;
            plan.captures.push(local);
            if item.properties.count == 0 {
                continue;
            }
            let node = doc.tree.node(item.node).ok_or(Error::InvalidReference)?;
            if matches!(node.kind, 16 | 28) && node.locals <= position {
                return Ok(None);
            }
            let props = node
                .properties
                .slice(&doc.tree.properties)
                .ok_or(Error::InvalidReference)?;
            for (offset, p) in props.iter().enumerate() {
                let PropertyValue::Expression(expression) = p.value else {
                    continue;
                };
                let code = doc
                    .program
                    .expressions
                    .get(expression.0 as usize)
                    .and_then(|r| r.slice(&doc.program.instructions))
                    .ok_or(Error::InvalidReference)?;
                turn.budget.charge(code.len())?;
                let mut uses = false;
                let mut independent = true;
                let mut shareable = true;
                let mut keys = [u8::MAX; 2];
                for op in code {
                    match *op {
                        Instruction::Each(..) => return Ok(None),
                        Instruction::Local(i) if i == position => uses = true,
                        Instruction::Local(u8::MAX) => shareable = false,
                        Instruction::Local(i) => {
                            if !keys.contains(&i) {
                                match keys.iter().position(|&k| k == u8::MAX) {
                                    Some(free) => keys[free] = i,
                                    None => shareable = false,
                                }
                            }
                        }
                        Instruction::Frame(_) | Instruction::Store(_) => shareable = false,
                        Instruction::Call(call, _)
                            if call == IMAGE_SIZE
                                || turn
                                    .hosts
                                    .environment
                                    .as_deref()
                                    .is_some_and(|env| env.handles(call)) =>
                        {
                            shareable = false
                        }
                        Instruction::Apply(..) | Instruction::Host(..) | Instruction::Slot(_) => {
                            independent = false
                        }
                        _ => (),
                    }
                }
                if !uses {
                    continue;
                }
                if !independent || node.kind == 28 || matches!(p.key, 39 | 40 | 276 | 290) {
                    return Ok(None);
                }
                let group = if shareable {
                    let next = distinct.len() as u32;
                    *distinct.entry((expression.0, keys)).or_insert(next)
                } else {
                    UNSHARED
                };
                let (prefix, depth) =
                    static_prefix(code, position, turn.hosts.environment.as_deref());
                let flat = flat_suffix(code, prefix, depth);
                plan.reads.push(Read {
                    instance: index as u32,
                    property: item.properties.start as usize + offset,
                    expression,
                    local,
                    group,
                    keys,
                    prefix,
                    depth,
                    flat,
                });
            }
        }
        plan.groups = distinct.len();
        plan.kept.get_mut().prefixes = vec![None; plan.reads.len()];
        Ok(Some(plan))
    }

    pub(super) fn stage(
        turn: &mut Turn<'_, '_>,
        tree: &FrameState,
        owner: u32,
        value: Value,
    ) -> Result<Option<Update>> {
        let known = tree.local_plan.as_ref().filter(|p| p.owner == owner);
        let built = match known {
            Some(_) => None,
            None => Self::build(turn, tree, owner)?,
        };
        let Some(plan) = known.or(built.as_ref()) else {
            return Ok(None);
        };
        let properties = plan.properties(turn, tree, value)?;
        Ok(properties.map(|properties| Update {
            plan: built,
            value,
            properties,
        }))
    }

    fn properties(
        &self,
        turn: &mut Turn<'_, '_>,
        tree: &FrameState,
        value: Value,
    ) -> Result<Option<Vec<(u32, usize, Value)>>> {
        turn.budget.charge(self.captures.len())?;
        let kept = &mut *self.kept.borrow_mut();
        kept.shared.clear(self.groups);
        let mut properties = std::mem::take(&mut kept.spare);
        properties.clear();
        let result = self.evaluate(turn, tree, value, kept, &mut properties);
        if matches!(result, Ok(true)) {
            return Ok(Some(properties));
        }
        kept.spare = properties;
        result.map(|_| None)
    }

    fn resume(
        turn: &mut Turn<'_, '_>,
        read: Read,
        scope: &[Value],
        prefix: &mut Option<Prefix>,
    ) -> Result<Value> {
        let mut values = [Value::Null; 4];
        let mut count = 0;
        if read.prefix > 0 {
            if let Some(kept) = prefix {
                turn.budget.charge(kept.work)?;
                values = kept.held;
                count = read.depth;
            } else {
                let before = turn.budget.left();
                count = match turn.eval_prefix(read.expression, scope, read.prefix, &mut values) {
                    Ok(count) => count,
                    Err(error) => return turn.over_limit(error),
                };
                let plain = values[..count].iter().all(|v| {
                    matches!(
                        v,
                        Value::Int(_) | Value::Double(_) | Value::Bool(_) | Value::Null
                    )
                });
                if plain {
                    let work = before - turn.budget.left();
                    *prefix = Some(Prefix { work, held: values });
                }
            }
        }
        if read.flat
            && let Some(value) = Self::flat(turn, read, scope, &values[..count])?
        {
            return Ok(value);
        }
        turn.eval_resume(read.expression, scope, read.prefix, &values[..count])
    }

    fn flat(
        turn: &mut Turn<'_, '_>,
        read: Read,
        locals: &[Value],
        held: &[Value],
    ) -> Result<Option<Value>> {
        let doc = turn.doc;
        let code = doc
            .program
            .expressions
            .get(read.expression.0 as usize)
            .and_then(|r| r.slice(&doc.program.instructions))
            .ok_or(Error::InvalidReference)?;
        let mut stack = [Value::Null; 16];
        stack[..held.len()].copy_from_slice(held);
        let mut top = held.len();
        let numeric = |v: Value| matches!(v, Value::Int(_) | Value::Double(_));
        for op in &code[read.prefix..] {
            match *op {
                Instruction::Push(v) => {
                    stack[top] = v;
                    top += 1;
                }
                Instruction::Local(i) => {
                    stack[top] = locals.get(i as usize).copied().unwrap_or(Value::Null);
                    top += 1;
                }
                Instruction::Unary(_) => {
                    stack[top - 1] = match stack[top - 1] {
                        Value::Int(i) if i != i64::MIN => Value::Int(-i),
                        Value::Double(d) => Value::Double(-d),
                        _ => return Ok(None),
                    };
                }
                Instruction::Binary(k) => {
                    let (a, b) = (stack[top - 2], stack[top - 1]);
                    if !numeric(a) || !numeric(b) {
                        return Ok(None);
                    }
                    let Ok(result) =
                        crate::operations::binary(&doc.constants, &mut turn.state.arena, k, a, b)
                    else {
                        return Ok(None);
                    };
                    top -= 1;
                    stack[top - 1] = result;
                }
                _ => return Ok(None),
            }
        }
        turn.budget.charge(code.len() - read.prefix)?;
        Ok(Some(stack[top - 1]))
    }

    fn evaluate(
        &self,
        turn: &mut Turn<'_, '_>,
        tree: &FrameState,
        value: Value,
        kept: &mut Kept,
        properties: &mut Vec<(u32, usize, Value)>,
    ) -> Result<bool> {
        let mut scope = Vec::new();
        for (read, prefix) in self.reads.iter().zip(&mut kept.prefixes) {
            let locals = tree.instances[read.instance as usize].locals;
            let held = locals.slice(&tree.locals).ok_or(Error::InvalidReference)?;
            let sharing = read.group != UNSHARED;
            let keys = read.keys.map(|at| {
                let key = held.get(at as usize).filter(|_| sharing);
                key.copied().unwrap_or(Value::Null)
            });
            let found = sharing
                .then(|| kept.shared.find(read.group, keys))
                .flatten();
            let next = match found {
                Some(entry) => {
                    turn.budget.charge(entry.work)?;
                    entry.result
                }
                None => {
                    let before = turn.budget.left();
                    scope.clear();
                    scope.extend_from_slice(held);
                    scope[read.local - locals.start as usize] = value;
                    turn.state.reads.clear();
                    let next = if read.prefix > 0 || read.flat {
                        Self::resume(turn, *read, &scope, prefix)?
                    } else {
                        turn.eval(read.expression, &scope)?
                    };
                    if !turn.state.reads.is_empty() {
                        return Ok(false);
                    }
                    if sharing {
                        let work = before - turn.budget.left();
                        kept.shared.keep(read.group, keys, next, work);
                    }
                    next
                }
            };
            let prior = tree.properties[read.property];
            if prior.key == 38 && turn.values().truth(prior.value)? != turn.values().truth(next)? {
                return Ok(false);
            }
            if prior.value != next {
                properties.push((read.instance, read.property, next));
            }
        }
        Ok(true)
    }
}

impl Update {
    pub(super) fn apply(
        self,
        plan: &mut Option<Plan>,
        locals: &mut [Value],
        properties: &mut [EvaluatedProperty],
        changed: &mut Vec<u32>,
    ) {
        if self.plan.is_some() {
            *plan = self.plan;
        }
        let Some(plan) = plan else { return };
        for &at in &plan.captures {
            locals[at] = self.value;
        }
        let mut list = self.properties;
        for (instance, at, value) in list.drain(..) {
            properties[at].value = value;
            changed.push(instance);
        }
        plan.kept.get_mut().spare = list;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binary::StateSlot;
    use crate::document::Program;
    use crate::environment::{Answer, Environment, Fact};
    use Instruction::*;

    const LIST: usize = 3;

    fn document(tile: Vec<Instruction>, items: Value) -> Document<'static> {
        let range = |start, count| TableRange { start, count };
        let node = |kind, locals, properties, children| Node {
            kind,
            locals,
            properties,
            children,
        };
        let property = |key, value| Property { key, value };
        Document {
            title: StringId(0),
            slots: [Value::Int(0), items]
                .map(|initial| StateSlot {
                    name: StringId(0),
                    initial,
                })
                .to_vec(),
            functions: Vec::new(),
            constants: Default::default(),
            program: Program {
                expressions: vec![range(0, tile.len() as u32)],
                instructions: tile,
                ..Default::default()
            },
            tree: NodeTable {
                nodes: vec![
                    node(1, 0, range(0, 0), range(0, 1)),
                    node(28, 0, range(0, 1), range(1, 1)),
                    node(13, 1, range(0, 0), range(2, 1)),
                    node(16, 1, range(1, 1), range(3, 1)),
                    node(1, 3, range(2, 1), range(0, 0)),
                ],
                children: (1..5).map(NodeId).collect(),
                properties: vec![
                    property(39, PropertyValue::Binding(SlotId(0))),
                    property(39, PropertyValue::Binding(SlotId(1))),
                    property(200, PropertyValue::Expression(ExprId(0))),
                ],
            },
            root: NodeId(0),
            handlers: Vec::new(),
            sources: Vec::new(),
            meta: None,
        }
    }

    fn item_times_hundred() -> Vec<Instruction> {
        let times = [Local(1), Push(Value::Int(100)), Binary(2)];
        times.into_iter().chain([Local(0), Binary(0)]).collect()
    }

    fn open(tile: Vec<Instruction>, rows: i64) -> Session<'static> {
        let mut session = Session::open(document(tile, Value::Int(rows)), Trust::App).unwrap();
        show(&mut session, 0..rows.min(10) as u32);
        session
    }

    fn show(session: &mut Session<'static>, rows: std::ops::Range<u32>) {
        let list = session.instances()[LIST].identity;
        session.step(&[Event::Rows(list, rows)]).unwrap();
    }

    fn scroll(session: &mut Session<'static>, offset: i64) -> Vec<Value> {
        session
            .step(&[Event::Set(SlotId(0), Input::Int(offset))])
            .unwrap();
        assert!(session.frame.local_plan.is_some());
        let tiles = session.properties().iter().filter(|p| p.key == 200);
        tiles.map(|p| p.value).collect()
    }

    fn ints(values: impl IntoIterator<Item = i64>) -> Vec<Value> {
        values.into_iter().map(Value::Int).collect()
    }

    #[test]
    fn a_tile_shows_its_new_data_after_the_next_scroll() {
        let mut document = document(item_times_hundred(), Value::Null);
        document.tree.nodes[2].kind = 1;
        let initial = [Input::Int(1), Input::Int(2)];
        let initial = [(SlotId(1), Input::List(&initial))];
        let mut session = Session::open_with_state(document, Trust::App, &initial).unwrap();
        assert_eq!(scroll(&mut session, 5), ints([105, 205]));
        let changed = [Input::Int(3), Input::Int(4)];
        session
            .step(&[Event::Set(SlotId(1), Input::List(&changed))])
            .unwrap();
        assert_eq!(scroll(&mut session, 6), ints([306, 406]));
    }

    #[test]
    fn a_row_that_takes_the_place_of_another_has_its_own_values() {
        let mut session = open(item_times_hundred(), 100);
        show(&mut session, 0..3);
        assert_eq!(scroll(&mut session, 5), ints([5, 105, 205]));
        show(&mut session, 40..43);
        assert_eq!(scroll(&mut session, 6), ints([4006, 4106, 4206]));
    }

    #[test]
    fn a_tile_whose_kept_start_is_over_the_step_limit_is_nil() {
        let steps = (0..2_000_000).flat_map(|_| [Push(Value::Int(1)), Binary(0)]);
        let tile = std::iter::once(Local(1)).chain(steps).chain([Local(0), Binary(0)]).collect();
        let mut session = open(tile, 2);
        assert_eq!(scroll(&mut session, 5), [Value::Null; 2]);
    }

    #[test]
    fn a_new_environment_is_read_after_the_next_scroll() {
        let tile = vec![
            Local(1),
            Push(Value::Int(1)),
            Call(40, 2),
            Local(0),
            Binary(0),
        ];
        let mut session = open(tile, 1);
        assert_eq!(scroll(&mut session, 5), ints([5]));
        const ASKED: &[Input<'static>] = &[Input::Int(0), Input::Int(1)];
        let facts = [Fact {
            opcode: 40,
            arguments: ASKED,
            answer: Answer::Value(Input::Int(700)),
        }];
        let environment = Environment::new(&[], &facts).unwrap();
        session.refresh_environment(environment).unwrap();
        assert_eq!(scroll(&mut session, 6), ints([706]));
    }

    #[test]
    fn tiles_with_values_of_their_own_compare_in_line_with_their_number() {
        let tile = vec![
            Local(2),
            Push(Value::Int(1)),
            Binary(0),
            Local(0),
            Binary(0),
        ];
        let rows = 4000;
        let mut session = open(tile, rows);
        show(&mut session, 0..rows as u32);
        assert_eq!(scroll(&mut session, 5), ints(6..rows + 6));
        let plan = session.frame.local_plan.as_ref().unwrap();
        let shared = &plan.kept.borrow().shared;
        let limit = rows as usize * usize::from(SHARED_VALUES);
        assert!(shared.compared <= limit, "{}", shared.compared);
        assert_eq!(shared.memo.len(), usize::from(SHARED_VALUES));
    }

    #[test]
    fn kept_and_shared_values_count_as_the_work_they_stand_for() {
        let document = document(item_times_hundred(), Value::Null);
        let initial = [7, 7, 7, 8].map(Input::Int);
        let initial = [(SlotId(1), Input::List(&initial))];
        let mut session = Session::open_with_state(document, Trust::App, &initial).unwrap();
        show(&mut session, 0..4);
        scroll(&mut session, 5);
        let mut next = FrameState::default();
        session.frame.trade_values(&mut next);
        let mut turn = Turn {
            ids: Identities::new(1),
            windows: HashMap::new(),
            animation_ms: 0,
            action_steps: 0,
            handler_depth: 0,
            exclusive: None,
            prior: None,
            target: None,
            observed: None,
            before: None,
            patched: None,
            doc: &session.document,
            hosts: &session.hosts,
            trust: session.trust,
            state: &mut next,
            budget: Budget::frame(),
        };
        for offset in [6, 7] {
            let before = turn.budget.left();
            let update = Plan::stage(&mut turn, &session.frame, 1, Value::Int(offset)).unwrap();
            assert!(update.is_some());
            let captured = session.frame.local_plan.as_ref().unwrap().captures.len();
            assert_eq!(before - turn.budget.left(), captured + 4 * 5);
        }
    }

    #[test]
    fn the_flat_loop_negates_whole_numbers_and_fractions() {
        let whole = vec![Local(0), Unary(1), Local(1), Binary(0)];
        let mut session = open(whole, 3);
        assert_eq!(scroll(&mut session, 5), ints([-5, -4, -3]));
        let half = Push(Value::Double(0.5));
        let part = vec![Local(0), half, Binary(0), Unary(1), Local(1), Binary(0)];
        let mut session = open(part, 3);
        let expected = [-5.5, -4.5, -3.5].map(Value::Double);
        assert_eq!(scroll(&mut session, 5), expected);
    }

    #[test]
    fn the_prefix_stops_before_the_first_read_of_the_moving_local() {
        let code = [
            Push(Value::Int(3)),
            Local(1),
            Binary(2),
            Local(0),
            Binary(0),
        ];
        assert_eq!(static_prefix(&code, 0, None), (3, 1));
        assert!(flat_suffix(&code, 3, 1));
    }

    #[test]
    fn a_prefix_with_a_jump_or_too_short_is_not_kept() {
        let jump = [Push(Value::Int(1)), Push(Value::Int(2)), Binary(0), Jump(5)];
        assert_eq!(static_prefix(&jump, 0, None), (3, 1));
        let short = [Push(Value::Int(1)), Local(0), Binary(0)];
        assert_eq!(static_prefix(&short, 0, None).0, 0);
        assert!(!flat_suffix(&jump, 0, 0));
    }

    #[test]
    fn comparisons_and_text_are_left_to_the_machine() {
        let code = [Local(0), Push(Value::Int(1)), Binary(7)];
        assert!(!flat_suffix(&code, 0, 0));
        let negate = [Local(0), Unary(0)];
        assert!(!flat_suffix(&negate, 0, 0));
    }
}
