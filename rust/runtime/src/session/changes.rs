use super::*;

pub(super) struct Watch {
    pub instance: u32,
    pub property: usize,
    pub action: ActionId,
    pub dependency: Option<SlotId>,
}

type Prior = HashMap<(InstanceId, usize), Value>;

pub(super) fn identical(values: Values<'_>, a: Value, b: Value, remaining: &mut usize) -> Option<bool> {
    *remaining = remaining.checked_sub(1)?;
    Some(match (a, b) {
        (Value::Double(x), Value::Double(y)) => x.to_bits() == y.to_bits(),
        (Value::String(x), Value::String(y)) if x != y => {
            let (x, y) = (values.string(x).ok()?, values.string(y).ok()?);
            if x.len() != y.len() {
                return Some(false);
            }
            *remaining = remaining.checked_sub(x.len())?;
            x == y
        }
        (Value::List(x), Value::List(y)) if x != y => {
            let (x, y) = (values.list(x).ok()?, values.list(y).ok()?);
            x.len() == y.len() && all_identical(values, x, y, remaining)?
        }
        (Value::Record(x), Value::Record(y)) if x != y => {
            let (x, y) = (values.record(x).ok()?, values.record(y).ok()?);
            x.0 == y.0 && all_identical(values, x.1, y.1, remaining)?
        }
        _ => a == b,
    })
}

fn all_identical(
    values: Values<'_>,
    a: &[Value],
    b: &[Value],
    remaining: &mut usize,
) -> Option<bool> {
    let shared = Value::shared_records(a.iter(), b.iter()).min(*remaining);
    *remaining -= shared;
    for (&a, &b) in a[shared..].iter().zip(&b[shared..]) {
        if !identical(values, a, b, remaining)? {
            return Some(false);
        }
    }
    Some(true)
}

pub(super) fn same_property(
    values: Values<'_>,
    a: &EvaluatedProperty,
    b: &EvaluatedProperty,
    remaining: &mut usize,
) -> bool {
    a.key == b.key
        && a.binding == b.binding
        && a.action == b.action
        && identical(values, a.value, b.value, remaining).unwrap_or(false)
}

impl FrameState {
    pub(super) fn compare_tree(
        &mut self,
        prior: &mut Self,
        constants: &crate::binary::Constants<'_>,
        fresh: u64,
        places: &mut HashMap<InstanceId, usize>,
    ) {
        let values = Values {
            constants,
            arena: &self.arena,
        };
        let mut remaining = crate::values::STRING_BYTES;
        let mut changed = prior.changed.take().unwrap_or_default();
        changed.clear();
        let mut same_shape = self.instances.len() == prior.instances.len()
            && self.properties.len() == prior.properties.len();
        let mut next = 0;
        let mut index = 0;
        let mut kept = self.kept.iter().peekable();
        while let Some(current) = self.instances.get(index) {
            if let Some(rows) = kept.next_if(|rows| rows.start == index) {
                debug_assert!((0..rows.count).all(|at| {
                    let (new, old) = (&self.instances[index + at], &prior.instances[rows.from + at]);
                    let new = (new.identity, new.properties.slice(&self.properties).unwrap());
                    let old = (old.identity, old.properties.slice(&prior.properties).unwrap());
                    let mut same = new.1.iter().zip(old.1).map(|(a, b)| same_property(values, a, b, &mut usize::MAX.clone()));
                    new.0 == old.0 && new.1.len() == old.1.len() && same.all(|same| same)
                }));
                same_shape &= rows.from == index;
                index += rows.count;
                next = rows.from + rows.count;
                continue;
            }
            index += 1;
            let mut old = prior.instances.get(next);
            if old.is_none_or(|old| old.identity != current.identity) {
                same_shape = false;
                if current.identity.0 >= fresh {
                    continue;
                }
                if places.is_empty() {
                    let rest = prior.instances.iter().enumerate().skip(next);
                    places.extend(rest.map(|(at, old)| (old.identity, at)));
                }
                let Some(&at) = places.get(&current.identity) else {
                    return;
                };
                next = at;
                old = prior.instances.get(at);
            }
            let Some(old) = old else { return };
            next += 1;
            if current.node != old.node
                || current.kind != old.kind
                || current.properties.count != old.properties.count
            {
                return;
            }
            same_shape &= current.parent == old.parent && current.row_index == old.row_index;
            if current.properties.count == 0 {
                continue;
            }
            let (Some(a), Some(b)) = (
                current.properties.slice(&self.properties),
                old.properties.slice(&prior.properties),
            ) else {
                return;
            };
            if !a
                .iter()
                .zip(b)
                .all(|(x, y)| same_property(values, x, y, &mut remaining))
            {
                changed.push(index as u32 - 1);
            }
        }
        if same_shape {
            self.changed = Some(changed);
        } else {
            self.altered = Some(changed);
        }
    }

    fn observed(&self) -> Prior {
        self.watches
            .iter()
            .map(|w| {
                let i = &self.instances[w.instance as usize];
                (
                    (i.identity, w.property - i.properties.start as usize),
                    self.properties[w.property].value,
                )
            })
            .collect()
    }
}

impl Turn<'_, '_> {
    pub(super) fn changes(
        &mut self,
        previous: &FrameState,
        values: Option<Values<'_>>,
    ) -> Result<()> {
        if previous.watches.is_empty() || self.state.watches.is_empty() {
            return Ok(());
        }
        let mut prior = previous.observed();
        for pass in 0..8 {
            let mut batch = Vec::new();
            for watch in &self.state.watches {
                self.budget.charge(1)?;
                let i = &self.state.instances[watch.instance as usize];
                let key = (i.identity, watch.property - i.properties.start as usize);
                let Some(&old) = prior.get(&key) else {
                    continue;
                };
                let old = if pass == 0
                    && let Some(values) = values
                {
                    values.transfer(old, &mut self.state.arena, 0)?
                } else {
                    old
                };
                let new = self.state.properties[watch.property].value;
                if std::mem::discriminant(&old) != std::mem::discriminant(&new)
                    || !self.values().equivalent(old, new)?
                {
                    batch.push((watch.dependency, watch.instance, watch.action, new, old));
                }
            }
            if batch.is_empty() {
                break;
            }
            batch.sort_by_key(|(s, ..)| s.map(|s| s.0));
            let written = self.state.written.len();
            for (_, index, action, new, old) in batch {
                let instance = &self.state.instances[index as usize];
                self.target = Some(instance.identity);
                let mut locals = instance
                    .locals
                    .slice(&self.state.locals)
                    .ok_or(Error::InvalidReference)?
                    .to_vec();
                locals.extend_from_slice(&[new, old]);
                self.action(action, &mut locals, 0)?;
            }
            self.target = None;
            if !self.state.subscriptions.is_empty() {
                let subscriptions = std::mem::take(&mut self.state.subscriptions);
                self.sources(None, 0, Some((&subscriptions, None)))?;
            }
            if self.trust == Trust::App && self.update_tree(written) {
                break;
            }
            prior = self.state.observed();
            self.ids = Identities::resume(self.ids.next(), &self.state.instances, self.values(), None)?;
            self.prior = None;
            self.before = None;
            self.windows = self
                .state
                .lists
                .drain()
                .map(|(id, l)| (id, l.window.carried(l.count, l.items)))
                .collect();
            self.state.watches.clear();
            self.state.instances.clear();
            self.state.kept.clear();
            for order in self.state.orders.values_mut() {
                order.seen = false;
            }
            self.state.locals.clear();
            self.state.properties.clear();
            self.state.dependencies = Default::default();
            self.build_page()?;
        }
        Ok(())
    }

    fn update_tree(&mut self, written: usize) -> bool {
        let mut tree = std::mem::take(&mut *self.state);
        tree.trade_values(self.state);
        self.state.written = tree.written[written..].to_vec();
        let update = self.update_written(&tree);
        tree.trade_values(self.state);
        *self.state = tree;
        let Some(update) = update else { return false };
        self.state.apply(update, &self.doc.constants);
        self.state.changed = None;
        true
    }
}

#[test]
fn rows_that_are_passed_over_count_against_the_limit() {
    let (constants, mut arena) = (crate::binary::Constants::default(), Arena::default());
    let Value::String(id) = arena.push_text("id").unwrap() else {
        unreachable!()
    };
    let [shared, old, new] =
        [1, 2, 2].map(|n| arena.record(&constants, &[id], &[Value::Int(n)]).unwrap());
    assert_ne!(old, new);
    let [old, new] = [old, new].map(|last| arena.list(&[shared, shared, shared, last]).unwrap());
    let values = Values {
        constants: &constants,
        arena: &arena,
    };
    for limit in 0..9 {
        let mut remaining = limit;
        let same = identical(values, old, new, &mut remaining);
        let expected = (limit >= 6).then_some(true);
        assert_eq!((same, remaining), (expected, limit.saturating_sub(6)));
    }
}
