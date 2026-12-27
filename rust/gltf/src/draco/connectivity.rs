use super::*;
use std::collections::BTreeMap;

pub(super) const NONE: u32 = u32::MAX;
pub(super) fn next(c: u32) -> u32 {
    if c == NONE {
        NONE
    } else if c % 3 == 2 {
        c - 2
    } else {
        c + 1
    }
}
pub(super) fn prev(c: u32) -> u32 {
    if c == NONE {
        NONE
    } else if c % 3 == 0 {
        c + 2
    } else {
        c - 1
    }
}
#[derive(Clone)]
pub(super) struct Corners {
    pub vertices: Vec<u32>,
    opposites: Vec<u32>,
    pub first: Vec<u32>,
}
impl Corners {
    pub fn opposite(&self, c: u32) -> u32 {
        if c == NONE {
            NONE
        } else {
            self.opposites[c as usize]
        }
    }
    pub fn vertex(&self, c: u32) -> usize {
        self.vertices[c as usize] as usize
    }
    pub fn left(&self, c: u32) -> u32 {
        next(self.opposite(next(c)))
    }
    pub fn right(&self, c: u32) -> u32 {
        prev(self.opposite(prev(c)))
    }
    pub fn open(&self, c: u32) -> bool {
        self.left(self.first[self.vertex(c)]) == NONE
    }
    fn check(&self) -> Result<()> {
        let mut reached = 0;
        for (v, &start) in self.first.iter().enumerate() {
            let mut c = start;
            while c != NONE {
                if self.vertex(c) != v || reached >= self.vertices.len() {
                    return Err(damaged());
                }
                reached += 1;
                c = self.right(c);
                if c == start {
                    break;
                }
            }
        }
        if reached != self.vertices.len() {
            return Err(damaged());
        }
        Ok(())
    }
    fn edges(&self) -> Vec<u32> {
        let mut edges = vec![0; self.vertices.len() / 2];
        let mut count = 0;
        for (i, &opp) in self.opposites.iter().enumerate() {
            if let Some(edge) = edges.get_mut(count) {
                *edge = i as u32
            }
            count += usize::from(opp != NONE && opp as usize > i)
        }
        edges.truncate(count);
        edges
    }
    fn split(&self, edges: &[u32], flags: &mut Flags<'_>, torn: &mut [bool]) -> Option<Self> {
        let mut table = None;
        for &edge in edges {
            if flags.next() {
                let opp = self.opposites[edge as usize];
                let t = table.get_or_insert_with(|| self.clone());
                t.opposites[edge as usize] = NONE;
                t.opposites[opp as usize] = NONE;
                for c in [edge, opp] {
                    torn[self.vertex(next(c))] = true;
                    torn[self.vertex(prev(c))] = true
                }
            }
        }
        let mut t = table?;
        t.first.clear();
        let mut whole = vec![NONE; self.first.len()];
        for (old, &start) in self.first.iter().enumerate() {
            if start == NONE {
                continue;
            }
            let v = t.first.len();
            t.first.push(start);
            if !torn[old] {
                whole[old] = v as u32;
                continue;
            }
            let mut c = start;
            loop {
                if c != start && t.opposite(next(c)) == NONE {
                    t.first.push(c)
                }
                t.vertices[c as usize] = (t.first.len() - 1) as u32;
                c = self.right(c);
                if c == NONE || c == start {
                    break;
                }
            }
            if c != NONE && t.first.len() > v + 1 && t.opposite(next(start)) != NONE {
                c = t.first.pop()?;
                t.first[v] = c;
                while c != start {
                    t.vertices[c as usize] = v as u32;
                    c = self.right(c)
                }
            }
        }
        renumber(&mut t.vertices, &self.vertices, &whole);
        Some(t)
    }
    fn join(&mut self, a: u32, b: u32) -> Result<()> {
        if a == b || self.opposite(a) != NONE || self.opposite(b) != NONE {
            return Err(damaged());
        }
        self.opposites[a as usize] = b;
        self.opposites[b as usize] = a;
        Ok(())
    }
    fn place(&mut self, c: u32, side: u32, v: usize) {
        self.vertices[c as usize] = v as u32;
        if self.opposites[side as usize] == NONE {
            self.first[v] = c
        }
    }
}
fn renumber(places: &mut [u32], vertices: &[u32], whole: &[u32]) {
    for (place, &v) in places.iter_mut().zip(vertices) {
        let new = whole[v as usize];
        if new != NONE {
            *place = new
        }
    }
}
pub(super) struct Connectivity {
    pub corners: Arc<Corners>,
    pub tables: Vec<Option<Arc<Corners>>>,
    pub points: Result<Vec<u32>>,
}
struct Builder {
    t: Corners,
    holes: Vec<bool>,
    active: Vec<u32>,
    used: usize,
    work: usize,
    isolated: Vec<usize>,
}
impl Connectivity {
    pub fn read(r: &mut Reader<'_>, faces: usize, points: usize, max: usize) -> Result<Self> {
        let kind = r.byte()?;
        if kind != 0 && kind != 2 {
            return Err(Unsupported(format!(
                "Draco connectivity {kind} is not supported"
            )));
        }
        let vertices = r.count()?;
        if r.count()? != faces {
            return Err(mismatch());
        }
        let tables = r.byte()?;
        let size = faces.checked_mul(3).ok_or_else(damaged)?;
        if tables.saturating_mul(size) > max {
            return Err(LimitExceeded("Draco seams exceed the read budget".into()));
        }
        let steps = r.count()?;
        let splits = r.count()?;
        if steps > faces || splits > steps || vertices > size {
            return Err(damaged());
        }
        let cap = vertices.checked_add(splits).ok_or_else(damaged)?;
        if cap >= NONE as usize || size >= NONE as usize {
            return Err(damaged());
        }
        let mut b = Builder {
            t: Corners {
                vertices: vec![NONE; size],
                opposites: vec![NONE; size],
                first: vec![NONE; cap],
            },
            holes: vec![true; cap],
            active: Vec::new(),
            used: 0,
            work: faces.saturating_mul(256).saturating_add(4096),
            isolated: Vec::new(),
        };
        let count = r.count()?;
        if count > steps {
            return Err(damaged());
        }
        let mut pending = Vec::new();
        let mut last = 0usize;
        for _ in 0..count {
            last = last.checked_add(r.count()?).ok_or_else(damaged)?;
            let distance = r.count()?;
            if distance > last || last >= steps {
                return Err(damaged());
            }
            pending.push((last, last - distance, false))
        }
        for split in &mut pending {
            split.2 = r.bits(1)? == 1
        }
        r.align()?;
        let mut symbols = if kind == 0 {
            let len = r.count()?;
            Some(Reader::new(r.take(len)?))
        } else {
            None
        };
        let mut starts = r.flags()?;
        let mut seams = (0..tables).map(|_| r.flags()).collect::<Result<Vec<_>>>()?;
        let mut valences = Vec::new();
        let mut contexts = Vec::new();
        if kind == 2 {
            valences.resize(cap, 0u32);
            let mut left = steps;
            for _ in 0..6 {
                let n = r.count()?;
                left = left.checked_sub(n).ok_or_else(damaged)?;
                contexts.push(r.symbols(n, 1)?)
            }
        }
        let mut context: Option<usize> = None;
        let mut parked: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
        for i in 0..steps {
            let step = if let Some(bits) = &mut symbols {
                if bits.bits(1)? == 0 {
                    0
                } else {
                    1 | (bits.bits(2)? << 1)
                }
            } else if let Some(k) = context {
                let code = contexts[k].pop().ok_or_else(damaged)?;
                *[0, 1, 3, 5, 7].get(code as usize).ok_or_else(damaged)?
            } else {
                7
            };
            let c = (i * 3) as u32;
            let due = parked.first_entry().filter(|entry| *entry.key() == i);
            let merged = b.add(step, c, due.map(|entry| entry.remove()))?;
            if kind == 2 {
                let [tip, n, p] = [c, c + 1, c + 2].map(|k| b.t.vertex(k));
                if let Some(lost) = merged {
                    valences[tip] = valences[tip].saturating_add(valences[lost])
                }
                for (v, amount) in [
                    (
                        tip,
                        match step {
                            0 | 1 => 0,
                            7 => 2,
                            _ => 1,
                        },
                    ),
                    (n, if matches!(step, 3 | 7) { 2 } else { 1 }),
                    (p, if matches!(step, 5 | 7) { 2 } else { 1 }),
                ] {
                    valences[v] = valences[v].saturating_add(amount)
                }
                context = Some(valences[n].clamp(2, 7) as usize - 2);
            }
            if step <= 1 {
                continue;
            }
            while let Some(&(source, dest, right)) = pending.last() {
                if source != steps - i - 1 {
                    break;
                }
                pending.pop();
                let top = b.top()?;
                let target = steps - dest - 1;
                if target <= i {
                    return Err(damaged());
                }
                parked
                    .entry(target)
                    .or_default()
                    .push(if right { next(top) } else { prev(top) });
            }
        }
        if !pending.is_empty() {
            return Err(damaged());
        }
        b.close(&mut starts, steps, faces)?;
        if tables == 0 {
            b.fill()
        }
        b.t.check()?;
        let mut torn = vec![false; b.t.first.len()];
        let edges = if tables > 0 { b.t.edges() } else { Vec::new() };
        let tables: Vec<_> = seams
            .iter_mut()
            .map(|flags| b.t.split(&edges, flags, &mut torn).map(Arc::new))
            .collect();
        let indices = b.points(&tables, &torn, points);
        Ok(Self {
            corners: Arc::new(b.t),
            tables,
            points: indices,
        })
    }
}
impl Builder {
    fn top(&self) -> Result<u32> {
        self.active.last().copied().ok_or_else(damaged)
    }
    fn alloc(&mut self) -> Result<usize> {
        if self.used >= self.t.first.len() {
            return Err(damaged());
        }
        self.used += 1;
        Ok(self.used - 1)
    }
    fn spend(&mut self) -> Result<()> {
        if self.work <= 1 {
            return Err(LimitExceeded("Draco connectivity is too complex".into()));
        }
        self.work -= 1;
        Ok(())
    }
    fn edge(&mut self, c: u32, turn: fn(u32) -> u32) -> Result<u32> {
        let mut e = turn(c);
        while self.t.opposite(e) != NONE {
            self.spend()?;
            e = turn(self.t.opposite(e))
        }
        Ok(e)
    }
    fn add(&mut self, step: u32, c: u32, parked: Option<Vec<u32>>) -> Result<Option<usize>> {
        let mut merged = None;
        let [tip, n, p] = match step {
            0 => {
                let a = self.top()?;
                let b = self.edge(a, prev)?;
                self.t.join(a, c + 1)?;
                self.t.join(b, c + 2)?;
                let v = self.t.vertex(next(a));
                self.holes[v] = false;
                [v, self.t.vertex(next(b)), self.t.vertex(prev(a))]
            }
            1 => {
                let b = self.active.pop().ok_or_else(damaged)?;
                if let Some(list) = parked {
                    self.active.extend(list)
                }
                let a = self.top()?;
                self.t.join(a, c + 2)?;
                self.t.join(b, c + 1)?;
                let v = self.t.vertex(prev(a));
                let lost = self.t.vertex(next(b));
                if lost == v {
                    return Err(damaged());
                }
                merged = Some(lost);
                [v, self.t.vertex(next(a)), self.t.vertex(prev(b))]
            }
            5 => {
                let a = self.top()?;
                self.t.join(c + 2, a)?;
                [
                    self.t.vertex(prev(a)),
                    self.t.vertex(next(a)),
                    self.alloc()?,
                ]
            }
            3 => {
                let a = self.top()?;
                self.t.join(c + 1, a)?;
                [
                    self.t.vertex(next(a)),
                    self.alloc()?,
                    self.t.vertex(prev(a)),
                ]
            }
            _ => {
                self.active.push(c);
                [self.alloc()?, self.alloc()?, self.alloc()?]
            }
        };
        self.t.place(c, c + 1, tip);
        self.t.place(c + 1, c + 2, n);
        self.t.place(c + 2, c, p);
        *self.active.last_mut().ok_or_else(damaged)? = c;
        if let Some(lost) = merged {
            let mut turned = next(self.t.opposite(c + 1));
            while turned != NONE {
                self.spend()?;
                self.t.place(turned, next(turned), tip);
                turned = self.t.left(turned)
            }
            self.t.first[lost] = NONE;
            self.isolated.push(lost)
        }
        Ok(merged)
    }
    fn close(&mut self, starts: &mut Flags<'_>, mut face: usize, faces: usize) -> Result<()> {
        while let Some(a) = self.active.pop() {
            if !starts.next() {
                continue;
            }
            if face >= faces {
                return Err(damaged());
            }
            let b = self.edge(a, prev)?;
            let d = self.edge(a, next)?;
            let c = (face * 3) as u32;
            self.t.join(c, a)?;
            self.t.join(c + 1, b)?;
            self.t.join(c + 2, d)?;
            for (i, side) in [b, d, a].into_iter().enumerate() {
                let v = self.t.vertex(next(side));
                let corner = c + i as u32;
                self.t.place(corner, next(corner), v);
                self.holes[v] = false;
            }
            face += 1
        }
        if face != faces {
            return Err(damaged());
        }
        Ok(())
    }
    fn fill(&mut self) {
        if self.isolated.is_empty() {
            return;
        }
        let mut count = self.t.first.len();
        let mut places: Vec<_> = (0..count as u32).collect();
        let mut owners = places.clone();
        for &empty in &self.isolated {
            while count > 0 && self.t.first[count - 1] == NONE {
                count -= 1
            }
            if empty + 1 >= count {
                continue;
            }
            count -= 1;
            owners[empty] = owners[count];
            places[owners[count] as usize] = empty as u32;
            self.t.first[empty] = self.t.first[count];
            self.t.first[count] = NONE;
            self.holes.swap(empty, count)
        }
        for v in &mut self.t.vertices {
            *v = places[*v as usize]
        }
    }
    fn points(
        &self,
        tables: &[Option<Arc<Corners>>],
        torn: &[bool],
        expected: usize,
    ) -> Result<Vec<u32>> {
        let mut count = 0;
        let split: Vec<_> = tables.iter().flatten().collect();
        let mut points = vec![0; self.t.vertices.len()];
        let mut whole = vec![NONE; self.t.first.len()];
        for (v, &first) in self.t.first.iter().enumerate() {
            if first == NONE {
                continue;
            }
            if !torn[v] {
                whole[v] = count;
                count += 1;
                continue;
            }
            let mut start = first;
            if !self.holes[v] {
                'search: for t in &split {
                    let mut c = self.t.right(start);
                    while c != NONE && c != start {
                        if t.vertex(c) != t.vertex(start) {
                            start = c;
                            break 'search;
                        }
                        c = self.t.right(c);
                    }
                }
            }
            let mut c = start;
            let mut previous = start;
            count += 1;
            loop {
                if split.iter().any(|t| t.vertex(c) != t.vertex(previous)) {
                    count += 1
                }
                points[c as usize] = count - 1;
                previous = c;
                c = self.t.right(c);
                if c == NONE || c == start {
                    break;
                }
            }
        }
        if count as usize != expected {
            return Err(mismatch());
        }
        renumber(&mut points, &self.t.vertices, &whole);
        Ok(points)
    }
}
