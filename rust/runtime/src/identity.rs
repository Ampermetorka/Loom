use crate::{
    hashing::{Map, WordHasher},
    model::{NodeId, Value},
    session::Instance,
    values::{Error, Result, STATE_BYTES, Values},
};
use std::collections::{HashMap, hash_map::RandomState};
use std::hash::{BuildHasher, BuildHasherDefault, Hash, Hasher};

#[derive(Clone, Copy, Debug, Default, Hash, Eq, PartialEq)]
pub struct InstanceId(pub u64);

#[derive(Default)]
struct Prehashed(u64);

impl Hasher for Prehashed {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let _ = bytes;
        debug_assert!(false);
    }
    fn write_u64(&mut self, value: u64) {
        self.0 = value;
    }
}

struct MovedEntry {
    first: u32,
    last: u32,
    remaining: u32,
    next: u32,
}

impl MovedEntry {
    fn pop(&mut self, known: &[Known]) -> Option<u32> {
        self.remaining = self.remaining.checked_sub(1)?;
        let at = self.first;
        self.first = known[at as usize].next_same;
        Some(at)
    }
}

#[inline]
fn hash_address(
    hasher_state: &RandomState,
    parent: Option<InstanceId>,
    node: NodeId,
    row: Option<&[u8]>,
) -> u64 {
    let mut hasher = hasher_state.build_hasher();
    parent.hash(&mut hasher);
    node.hash(&mut hasher);
    row.hash(&mut hasher);
    hasher.finish()
}

fn put(out: &mut Vec<u8>, bytes: &[u8], left: &mut usize) -> Result<()> {
    *left = left
        .checked_sub(bytes.len())
        .ok_or(Error::Limit("row identity bytes"))?;
    out.extend_from_slice(bytes);
    Ok(())
}

fn sized(out: &mut Vec<u8>, bytes: &[u8], left: &mut usize) -> Result<()> {
    let size = u32::try_from(bytes.len()).map_err(|_| Error::Limit("row identity bytes"))?;
    put(out, &size.to_le_bytes(), left)?;
    put(out, bytes, left)
}

pub(crate) fn encoded(values: Values<'_>, parts: &[Value]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut left = 1 << 20;
    for &part in parts {
        encode(values, part, &mut out, &mut left, 0)?;
    }
    Ok(out)
}

fn encode(
    values: Values<'_>,
    value: Value,
    out: &mut Vec<u8>,
    left: &mut usize,
    depth: usize,
) -> Result<()> {
    if depth > 128 {
        return Err(Error::Limit("row identity depth"));
    }
    let tag = match value {
        Value::Null => 0,
        Value::Bool(false) => 1,
        Value::Bool(true) => 2,
        Value::Int(_) => 3,
        Value::Double(_) => 4,
        Value::String(_) => 5,
        Value::List(_) => 6,
        Value::Record(_) => 7,
        Value::Spans(_) => 8,
    };
    put(out, &[tag], left)?;
    match value {
        Value::Int(i) => put(out, &i.to_le_bytes(), left)?,
        Value::Double(d) => {
            if d.is_nan() {
                return Err(Error::Unsupported("NaN row identity"));
            }
            let bits = if d == 0.0 { 0 } else { d.to_bits() };
            put(out, &bits.to_le_bytes(), left)?;
        }
        Value::String(id) => sized(out, values.key(id)?.as_bytes(), left)?,
        Value::List(range) => {
            put(out, &range.count.to_le_bytes(), left)?;
            for &v in values.list(range)? {
                encode(values, v, out, left, depth + 1)?;
            }
        }
        Value::Record(id) => {
            let (keys, items) = values.record(id)?;
            put(out, &(keys.len() as u32).to_le_bytes(), left)?;
            for (&key, &v) in keys.iter().zip(items) {
                sized(out, values.key(key)?.as_bytes(), left)?;
                encode(values, v, out, left, depth + 1)?;
            }
        }
        Value::Spans(id) => {
            let spans = values.spans(id)?;
            sized(out, values.key(spans.text)?.as_bytes(), left)?;
            put(out, &[u8::from(spans.plain)], left)?;
            put(out, &(spans.runs.len() as u32).to_le_bytes(), left)?;
            for run in spans.runs {
                put(out, &run.location.to_le_bytes(), left)?;
                put(out, &run.length.to_le_bytes(), left)?;
                encode(values, run.attributes, out, left, depth + 1)?;
            }
        }
        _ => (),
    }
    Ok(())
}

struct Known {
    parent: InstanceId,
    parent_index: u32,
    node: NodeId,
    row: std::ops::Range<u32>,
    identity: InstanceId,
    origin: u32,
    next_same: u32,
}

impl Known {
    fn parent(&self) -> Option<InstanceId> {
        (self.parent_index != u32::MAX).then_some(self.parent)
    }

    fn row<'a>(&self, keys: &'a [u8]) -> Option<&'a [u8]> {
        (!self.row.is_empty()).then(|| &keys[self.row.start as usize..self.row.end as usize])
    }

    fn matches(&self, parent: Option<InstanceId>, node: NodeId, row: Option<&[u8]>, keys: &[u8]) -> bool {
        self.parent() == parent
            && self.node == node
            && self.row(keys) == row
    }
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<Known>() <= 40 && size_of::<MovedEntry>() <= 16);

struct WaitingEntry {
    start: u32,
    len: u32,
    initial: u32,
    count: u32,
    next: u32,
}

pub(crate) struct Waiting {
    key: Vec<u8>,
    arena: Vec<u8>,
    entries: Vec<WaitingEntry>,
    buckets: Map<u64, u32>,
    moved: Option<(InstanceId, NodeId)>,
}

#[inline]
fn hash_waiting_key(bytes: &[u8]) -> u64 {
    let mut hasher = WordHasher::default();
    bytes.hash(&mut hasher);
    hasher.finish()
}

pub(crate) struct Identities {
    known: Vec<Known>,
    keys: Vec<u8>,
    matched: usize,
    moved_hasher: RandomState,
    moved_buckets: HashMap<u64, u32, BuildHasherDefault<Prehashed>>,
    moved_entries: Vec<MovedEntry>,
    indexed: bool,
    next: u64,
    left: usize,
    found: Option<u32>,
}

impl Identities {
    pub(crate) fn new(next: u64) -> Self {
        Self {
            known: Vec::new(),
            keys: Vec::new(),
            matched: 0,
            moved_hasher: RandomState::new(),
            moved_buckets: HashMap::default(),
            moved_entries: Vec::new(),
            indexed: false,
            next,
            left: STATE_BYTES,
            found: None,
        }
    }

    pub(crate) fn found(&self) -> Option<usize> {
        self.found.map(|at| at as usize)
    }

    pub(crate) fn upcoming(&self) -> Option<usize> {
        (!self.indexed).then_some(self.matched).filter(|&at| at < self.known.len())
    }

    pub(crate) fn found_origin(&self) -> Option<usize> {
        self.found.map(|at| self.known[at as usize].origin as usize)
    }

    pub(crate) fn skip(&mut self, from: usize, to: usize) {
        if !self.indexed && self.matched == from + 1 {
            self.matched = to;
        }
    }

    pub(crate) fn skip_known(&mut self, from: usize, count: usize) {
        if !self.indexed && self.matched == from + 1 {
            self.matched = from + count;
        }
    }

    pub(crate) fn recycle(mut self) -> Option<Self> {
        if self.known.capacity() > 4096
            || self.keys.capacity() > 65536
            || self.moved_buckets.capacity() > 2048
            || self.moved_entries.capacity() > 2048
        {
            return None;
        }
        self.known.clear();
        self.keys.clear();
        self.moved_buckets.clear();
        self.moved_entries.clear();
        self.indexed = false;
        self.matched = 0;
        self.found = None;
        self.left = STATE_BYTES;
        Some(self)
    }

    fn remember(
        &mut self,
        item: &Instance,
        origin: u32,
        parent: Option<(u32, InstanceId)>,
        values: Values<'_>,
        left: &mut usize,
    ) -> Result<()> {
        let start = self.keys.len() as u32;
        if let Some(key) = item.row_key {
            encode(values, key, &mut self.keys, left, 0)?;
        }
        let (parent_index, parent) = parent.unwrap_or((u32::MAX, InstanceId::default()));
        self.known.push(Known {
            parent,
            parent_index,
            node: item.node,
            row: start..self.keys.len() as u32,
            identity: item.identity,
            origin,
            next_same: u32::MAX,
        });
        Ok(())
    }

    pub(crate) fn resume(
        next: u64,
        prior: &[Instance],
        values: Values<'_>,
        spare: Option<Self>,
    ) -> Result<Self> {
        let mut ids = spare.unwrap_or_else(|| Self::new(next));
        ids.next = next;
        ids.known.reserve(prior.len());
        let mut left = STATE_BYTES;
        for (origin, i) in prior.iter().enumerate() {
            let parent = i.parent.map(|p| (p, prior[p as usize].identity));
            ids.remember(i, origin as u32, parent, values, &mut left)?;
        }
        Ok(ids)
    }

    pub(crate) fn resume_ranges(
        next: u64,
        prior: &[Instance],
        ranges: &[std::ops::Range<u32>],
        values: Values<'_>,
        spare: Option<Self>,
    ) -> Result<Self> {
        let mut ids = spare.unwrap_or_else(|| Self::new(next));
        ids.next = next;
        let total: usize = ranges.iter().map(|r| (r.end - r.start) as usize).sum();
        ids.known.reserve(total);
        let mut left = STATE_BYTES;
        for range in ranges {
            let first = ids.known.len() as u32;
            for (off, i) in prior[range.start as usize..range.end as usize].iter().enumerate() {
                let parent = i.parent.map(|p| {
                    let at = p.checked_sub(range.start).map_or(0, |inside| first + inside);
                    (at, prior[p as usize].identity)
                });
                ids.remember(i, range.start + off as u32, parent, values, &mut left)?;
            }
        }
        Ok(ids)
    }

    pub(crate) fn next(&self) -> u64 {
        self.next
    }

    pub(crate) fn advance(&mut self, next: u64) {
        self.next = next;
    }

    fn build_moved(&mut self) {
        let rest = self.known.len() - self.matched;
        self.moved_buckets.reserve(rest);
        self.moved_entries.reserve(rest);
        'items: for at in self.matched..self.known.len() {
            let known = &self.known[at];
            let parent = known.parent();
            let node = known.node;
            let row = known.row(&self.keys);
            let hash = hash_address(&self.moved_hasher, parent, node, row);
            let head = self.moved_buckets.entry(hash).or_insert(u32::MAX);
            let pos = at as u32;
            let mut cur = *head;
            while cur != u32::MAX {
                let entry = &mut self.moved_entries[cur as usize];
                let last = &mut self.known[entry.last as usize];
                if last.matches(parent, node, row, &self.keys) {
                    last.next_same = pos;
                    entry.last = pos;
                    entry.remaining += 1;
                    continue 'items;
                }
                cur = entry.next;
            }
            let next = std::mem::replace(head, self.moved_entries.len() as u32);
            self.moved_entries.push(MovedEntry { first: pos, last: pos, remaining: 1, next });
        }
        self.indexed = true;
    }

    fn find_moved(&self, parent: Option<InstanceId>, node: NodeId, row: Option<&[u8]>) -> Option<usize> {
        let hash = hash_address(&self.moved_hasher, parent, node, row);
        let mut cur = self.moved_buckets.get(&hash).copied().unwrap_or(u32::MAX);
        while cur != u32::MAX {
            let idx = cur as usize;
            let entry = &self.moved_entries[idx];
            if self.known[entry.last as usize].matches(parent, node, row, &self.keys) {
                return Some(idx);
            }
            cur = entry.next;
        }
        None
    }

    pub(crate) fn waiting(&self, parent: InstanceId, node: NodeId) -> Waiting {
        let mut waiting = Waiting {
            key: Vec::new(),
            arena: Vec::new(),
            entries: Vec::new(),
            buckets: Map::default(),
            moved: None,
        };
        if self.indexed {
            waiting.moved = Some((parent, node));
            return waiting;
        }
        if let Some(list) = self.matched.checked_sub(1)
            && self.known[list].identity == parent
        {
            for known in &self.known[self.matched..] {
                if known.parent_index == u32::MAX || (known.parent_index as usize) < list {
                    break;
                }
                if known.parent_index as usize == list
                    && known.node == node
                    && let Some(row) = known.row(&self.keys)
                {
                    waiting.insert_bytes(row, 1);
                }
            }
        }
        waiting
    }

    pub(crate) fn assign(
        &mut self,
        instances: &[Instance],
        index: usize,
        values: Values<'_>,
    ) -> Result<InstanceId> {
        let item = &instances[index];
        self.assign_under(item, item.parent.map(|p| instances[p as usize].identity), values)
    }

    pub(crate) fn previous(mut self, instances: &[Instance], values: Values<'_>) -> Result<Vec<InstanceId>> {
        self.moved_buckets.clear();
        self.moved_entries.clear();
        self.indexed = false;
        self.matched = 0;
        self.left = STATE_BYTES;
        let mut ids = Vec::with_capacity(instances.len());
        for item in instances {
            let parent = item.parent.map(|p| ids[p as usize]);
            let id = self.assign_under(item, parent, values)?;
            ids.push(if self.found.is_some() { id } else { InstanceId::default() });
        }
        Ok(ids)
    }

    fn assign_under(&mut self, i: &Instance, parent: Option<InstanceId>, values: Values<'_>) -> Result<InstanceId> {
        self.found = None;
        if !self.known.is_empty() {
            let start = self.keys.len();
            if let Some(key) = i.row_key {
                encode(values, key, &mut self.keys, &mut self.left, 0)?;
            }
            let found = if !self.indexed
                && let Some(known) = self.known.get(self.matched)
                && known.matches(parent, i.node, i.row_key.map(|_| &self.keys[start..]), &self.keys)
            {
                self.matched += 1;
                Some(self.matched as u32 - 1)
            } else {
                if !self.indexed {
                    self.build_moved();
                }
                let row = i.row_key.map(|_| &self.keys[start..]);
                self.find_moved(parent, i.node, row)
                    .and_then(|idx| self.moved_entries[idx].pop(&self.known))
            };
            self.keys.truncate(start);
            if let Some(at) = found {
                self.found = Some(at);
                return Ok(self.known[at as usize].identity);
            }
        }
        let id = InstanceId(self.next);
        self.next = self
            .next
            .checked_add(1)
            .ok_or(Error::Limit("instance identities"))?;
        Ok(id)
    }
}

impl Waiting {
    fn find_entry(&self, bytes: &[u8], hash: u64) -> Option<usize> {
        let mut cur = self.buckets.get(&hash).copied().unwrap_or(u32::MAX);
        while cur != u32::MAX {
            let idx = cur as usize;
            let e = &self.entries[idx];
            let s = e.start as usize;
            if &self.arena[s..s + e.len as usize] == bytes {
                return Some(idx);
            }
            cur = e.next;
        }
        None
    }

    fn insert_bytes(&mut self, bytes: &[u8], count: u32) -> usize {
        let hash = hash_waiting_key(bytes);
        if let Some(idx) = self.find_entry(bytes, hash) {
            self.entries[idx].initial += count;
            self.entries[idx].count += count;
            return idx;
        }
        let start = self.arena.len() as u32;
        let len = bytes.len() as u32;
        self.arena.extend_from_slice(bytes);
        let head = self.buckets.get(&hash).copied().unwrap_or(u32::MAX);
        let idx = self.entries.len() as u32;
        self.entries.push(WaitingEntry {
            start,
            len,
            initial: count,
            count,
            next: head,
        });
        self.buckets.insert(hash, idx);
        idx as usize
    }

    pub(crate) fn reset(&mut self) {
        for entry in &mut self.entries {
            entry.count = entry.initial;
        }
    }

    pub(crate) fn claims(&mut self, ids: &Identities, key: Value, values: Values<'_>) -> bool {
        self.key.clear();
        let mut left = STATE_BYTES;
        if self.moved.is_none() && self.entries.is_empty()
            || encode(values, key, &mut self.key, &mut left, 0).is_err()
        {
            return false;
        }
        let hash = hash_waiting_key(&self.key);
        let idx = if let Some(idx) = self.find_entry(&self.key, hash) {
            idx
        } else if let Some((parent, node)) = self.moved {
            let count = ids
                .find_moved(Some(parent), node, Some(&self.key))
                .map_or(0, |idx| ids.moved_entries[idx].remaining);
            let row = std::mem::take(&mut self.key);
            let idx = self.insert_bytes(&row, count);
            self.key = row;
            idx
        } else {
            return false;
        };
        let entry = &mut self.entries[idx];
        if entry.count > 0 {
            entry.count -= 1;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{binary::Constants, values::Arena};
    use std::collections::VecDeque;

    fn tree(seed: &mut u64) -> Vec<Instance> {
        let mut next = |limit: u64| {
            *seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (*seed >> 33) % limit
        };
        let mut all: Vec<Instance> = Vec::new();
        let mut path: Vec<u32> = Vec::new();
        for id in 0..next(40) as u32 {
            path.truncate(if path.is_empty() {
                0
            } else {
                1 + next(path.len() as u64) as usize
            });
            all.push(Instance {
                identity: InstanceId(0),
                row_key: (next(2) == 0).then(|| Value::Int(next(4) as i64)),
                row_index: None,
                node: NodeId(next(3) as u32),
                kind: 0,
                parent: path.last().copied(),
                properties: Default::default(),
                locals: Default::default(),
            });
            path.push(id);
        }
        all
    }

    #[test]
    fn a_missing_key_is_distinct_from_null_and_empty_text_under_an_external_parent() {
        let mut arena = Arena::default();
        let empty = arena.push_text("").unwrap();
        let values = Values { constants: &Constants::default(), arena: &arena };
        let node = NodeId(3);
        let item = |id, parent, row_key| Instance {
            identity: InstanceId(id),
            row_key,
            row_index: None,
            node,
            kind: 0,
            parent,
            properties: Default::default(),
            locals: Default::default(),
        };
        let old = [
            item(0, None, None),
            item(1, Some(0), None),
            item(2, Some(0), Some(Value::Null)),
            item(3, Some(0), Some(empty)),
        ];
        let mut ids = Identities::resume_ranges(4, &old, &[1..4], values, None).unwrap();
        assert_eq!(ids.assign_under(&old[0], None, values).unwrap(), InstanceId(4));
        for at in [3, 1, 2] {
            assert_eq!(ids.assign(&old, at, values).unwrap(), old[at].identity);
            assert_eq!(ids.found_origin(), Some(at));
        }
    }

    #[test]
    fn moved_duplicates_keep_their_order_across_ranges_and_a_second_lookup() {
        let values = Values { constants: &Constants::default(), arena: &Arena::default() };
        let row = |id, key| Instance {
            identity: InstanceId(id),
            row_key: Some(Value::Int(key)),
            row_index: None,
            node: NodeId(1),
            kind: 0,
            parent: Some(0),
            properties: Default::default(),
            locals: Default::default(),
        };
        let parent = Instance { parent: None, row_key: None, ..row(1, 0) };
        let old = [parent, row(2, 1), row(3, 2), row(4, 1), row(5, 1), row(6, 1)];
        let new = [parent, row(0, 2), row(0, 1), row(0, 1), row(0, 1), row(0, 1)];
        let mut spare = None;
        for round in 0..2 {
            let mut ids = Identities::resume_ranges(7, &old, &[0..3, 4..6], values, spare).unwrap();
            for (at, origin) in [0, 2, 1, 4, 5].into_iter().enumerate() {
                let mut waiting = ids.waiting(parent.identity, NodeId(1));
                if at >= 2 {
                    for _ in at..5 {
                        assert!(waiting.claims(&ids, Value::Int(1), values));
                    }
                    assert!(!waiting.claims(&ids, Value::Int(1), values));
                }
                assert_eq!(ids.assign(&new, at, values).unwrap(), old[origin].identity);
                assert_eq!(ids.found_origin(), Some(origin));
            }
            assert_eq!(ids.assign(&new, 5, values).unwrap(), InstanceId(7));
            assert_eq!(ids.found_origin(), None);
            if round == 0 {
                spare = ids.recycle();
                assert!(spare.is_some());
            } else {
                let expected = [1, 3, 2, 5, 6, 0].map(InstanceId);
                assert_eq!(ids.previous(&new, values).unwrap(), expected);
                break;
            }
        }
    }

    #[test]
    fn a_failed_key_leaves_the_next_waiting_claim_intact() {
        let values = Values {
            constants: &Constants::default(),
            arena: &Arena::default(),
        };
        let ids = Identities::new(1);
        let mut waiting = ids.waiting(InstanceId(1), NodeId(0));
        let key = Value::Double(0.0);
        let mut row = Vec::new();
        let mut left = STATE_BYTES;
        encode(values, key, &mut row, &mut left, 0).unwrap();
        waiting.insert_bytes(&row, 2);
        assert!(waiting.claims(&ids, key, values));
        assert!(!waiting.claims(&ids, Value::Double(f64::NAN), values));
        assert!(waiting.claims(&ids, Value::Double(-0.0), values));
        assert!(!waiting.claims(&ids, key, values));
    }

    #[test]
    fn elements_keep_the_identity_of_the_first_waiting_one_at_their_place() {
        type Place = (Option<u64>, u32, Option<i64>);
        let place = |all: &[Instance], i: usize| -> Place {
            let row = all[i].row_key.map(|key| match key {
                Value::Int(key) => key,
                _ => unreachable!(),
            });
            (
                all[i].parent.map(|p| all[p as usize].identity.0),
                all[i].node.0,
                row,
            )
        };
        let constants = Constants::default();
        let arena = Arena::default();
        let values = Values {
            constants: &constants,
            arena: &arena,
        };
        let mut seed = 7;
        let mut kept = 0;
        let mut spare = None;
        for round in 0..4000 {
            let mut old = tree(&mut seed);
            let mut fresh = Identities::new(1);
            for i in 0..old.len() {
                old[i].identity = fresh.assign(&old, i, values).unwrap();
            }
            let mut new = tree(&mut seed);
            if round % 2 == 0 {
                let from = new.len().min(old.len()) / 2;
                new = old.clone();
                new.truncate(old.len() - from);
                new.iter_mut()
                    .skip(from)
                    .step_by(5)
                    .for_each(|i| i.row_key = Some(Value::Int(1)));
            }
            let mut waiting: HashMap<Place, VecDeque<u64>> = HashMap::new();
            for i in 0..old.len() {
                waiting
                    .entry(place(&old, i))
                    .or_default()
                    .push_back(old[i].identity.0);
            }
            let mut ids = Identities::resume(fresh.next(), &old, values, spare).unwrap();
            let mut next = fresh.next();
            for i in 0..new.len() {
                new[i].identity = InstanceId(0);
                let found = waiting
                    .get_mut(&place(&new, i))
                    .and_then(VecDeque::pop_front);
                kept += usize::from(found.is_some());
                let wanted = found.unwrap_or_else(|| {
                    next += 1;
                    next - 1
                });
                new[i].identity = ids.assign(&new, i, values).unwrap();
                assert_eq!(new[i].identity.0, wanted);
                for node in 0..3 {
                    let mut rows = ids.waiting(new[i].identity, NodeId(node));
                    let mut used = [0; 4];
                    for key in [0, 1, 1, 2, 3, 3, 3] {
                        let at = (Some(wanted), node, Some(key));
                        let left = waiting.get(&at).map_or(0, VecDeque::len);
                        let used = &mut used[key as usize];
                        let claimed = rows.claims(&ids, Value::Int(key), values);
                        assert_eq!(claimed, *used < left);
                        *used += usize::from(claimed);
                    }
                }
            }
            assert_eq!(ids.next(), next);
            spare = ids.recycle();
        }
        assert!(kept > 10000);
    }
}
