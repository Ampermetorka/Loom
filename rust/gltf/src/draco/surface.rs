use super::*;

pub(super) struct Surface {
    pub t: Arc<Corners>,
    pub split: bool,
    pub corners: Vec<u32>,
    pub entries: Vec<u32>,
}
impl Surface {
    #[inline]
    pub fn entry(&self, c: u32) -> usize {
        self.entries[self.t.vertex(c)] as usize
    }
    pub fn spread(&self, points: &[u32], entries: &mut [u32]) {
        for (&p, &v) in points.iter().zip(&self.t.vertices) {
            entries[p as usize] = self.entries[v as usize]
        }
    }
    pub fn new(t: Arc<Corners>, by_degree: bool, split: bool) -> Self {
        let mut seen = vec![false; t.vertices.len() / 3];
        let mut degrees = vec![false; t.first.len()];
        let mut entries = vec![NONE; t.first.len()];
        let mut corners = Vec::with_capacity(t.first.len());
        let mut visit = |entries: &mut [u32], c: u32| {
            let entry = &mut entries[t.vertex(c)];
            let fresh = *entry == NONE;
            if fresh {
                *entry = corners.len() as u32;
                corners.push(c)
            }
            fresh
        };
        let mut stacks = [Vec::new(), Vec::new(), Vec::new()];
        for face in 0..seen.len() {
            if seen[face] {
                continue;
            }
            let start = (face * 3) as u32;
            visit(&mut entries, next(start));
            visit(&mut entries, prev(start));
            if by_degree {
                visit(&mut entries, start);
            }
            stacks[0].push(start);
            let mut best = 0;
            while let Some(mut c) = (best..3).find_map(|k| stacks[k].pop().inspect(|_| best = k)) {
                while !visited(&seen, c) {
                    seen[c as usize / 3] = true;
                    let r = t.opposite(next(c));
                    let l = t.opposite(prev(c));
                    let fresh = visit(&mut entries, c);
                    if !by_degree {
                        if fresh && !t.open(c) {
                            c = r;
                            continue;
                        }
                        if visited(&seen, r) {
                            c = l
                        } else {
                            if !visited(&seen, l) {
                                stacks[0].push(l)
                            }
                            c = r
                        }
                        continue;
                    }
                    let mut priority = |corner| {
                        let v = t.vertex(corner);
                        if entries[v] != NONE {
                            0
                        } else if degrees[v] {
                            1
                        } else {
                            degrees[v] = true;
                            2
                        }
                    };
                    let done = visited(&seen, r);
                    if !visited(&seen, l) {
                        let p = priority(l);
                        if done && p <= best {
                            c = l;
                            continue;
                        }
                        stacks[p].push(l);
                        best = best.min(p)
                    }
                    if done {
                        break;
                    }
                    let p = priority(r);
                    if p <= best {
                        c = r;
                        continue;
                    }
                    stacks[p].push(r);
                    break;
                }
            }
        }
        Self {
            t,
            split,
            corners,
            entries,
        }
    }
}
fn visited(seen: &[bool], c: u32) -> bool {
    c == NONE || seen[c as usize / 3]
}
