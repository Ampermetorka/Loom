use std::mem::swap;
use std::ops::Range;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::admission::MAX_CONTACTS;
use crate::blocks::BLOCK;
use crate::box_tree::BoxTree;
use crate::contacts::Block;
use crate::crew::{Shift, Work};
use crate::joints::Joint;
use crate::math::Aabb;
use crate::pair_map::{PairMap, pair_key};
use crate::physics_buffer::empty;
use crate::physics_world::body_flags::{BULLET, DYNAMIC, KINEMATIC};
use crate::polygons::Polygons;
use crate::quad_tree::QuadTree;
use crate::shared_state::SharedState;
use crate::touches::{Contacts, Touch};
use crate::types::{BodySim, Contact, Shape, shape_flags};
use crate::world::{Bodies, World, should_collide};

const SHAPES: usize = 32;
const SWEEPS: usize = 16;
const MAX_STATES_PER_SWEEP: usize = 4;
const MANY_FAST: usize = 64;
const MANY_SHAPES: usize = 256;
const MANY_CONTACTS: usize = 1024;
const MANY_MOVES: usize = 8;

const SEARCH: u32 = 0;
const UPDATE: u32 = 1;
const SWEEP: u32 = 2;
const SWEEP_STATIC: u32 = 3;

#[derive(Debug, Default)]
struct Search {
    found: Vec<(i32, i32)>,
    stack: Vec<i32>,
}

#[derive(Debug, Default)]
struct Update {
    contacts: Vec<Contact>,
    touches: Vec<Touch>,
    results: Vec<u8>,
}

#[derive(Debug)]
pub(crate) struct Contacting {
    pub states: Vec<SharedState>,
    pub sims: Vec<BodySim>,
    pub shapes: Vec<Shape>,
    pub polygons: Polygons,
    pub joints: Vec<Joint>,
    pub contacts: Contacts,
    pub pairs: PairMap,
    pub static_tree: BoxTree,
    pub dynamic_tree: BoxTree,
    moves: Vec<i32>,
    fast: Vec<i32>,
    quad_tree: QuadTree,
    uses_quads: bool,
    searches: Vec<Mutex<Search>>,
    updates: Vec<Mutex<Update>>,
    growing_tree: Mutex<BoxTree>,
    pub sweeps: Vec<AtomicU32>,
}

impl Default for Contacting {
    fn default() -> Self {
        Self {
            states: Vec::new(),
            sims: Vec::new(),
            shapes: Vec::new(),
            polygons: Polygons::default(),
            joints: Vec::new(),
            contacts: Contacts::default(),
            pairs: PairMap::with_capacity(0),
            static_tree: BoxTree::default(),
            dynamic_tree: BoxTree::default(),
            moves: Vec::new(),
            fast: Vec::new(),
            quad_tree: QuadTree::default(),
            uses_quads: false,
            searches: Vec::new(),
            updates: Vec::new(),
            growing_tree: Mutex::default(),
            sweeps: Vec::new(),
        }
    }
}

fn open<T>(cell: &mut Mutex<T>) -> &mut T {
    cell.get_mut().unwrap_or_else(PoisonError::into_inner)
}

impl Contacting {
    pub fn bytes(&self) -> usize {
        let searches = self.searches.iter().map(|cell| {
            let cell = cell.lock().unwrap_or_else(PoisonError::into_inner);
            cell.found.capacity() * size_of::<(i32, i32)>() + cell.stack.capacity() * 4
        });
        let updates = self.updates.iter().map(|cell| {
            let cell = cell.lock().unwrap_or_else(PoisonError::into_inner);
            cell.results.capacity()
        });
        searches.sum::<usize>()
            + updates.sum::<usize>()
            + self.searches.capacity() * size_of::<Mutex<Search>>()
            + self.updates.capacity() * size_of::<Mutex<Update>>()
            + self.quad_tree.bytes()
    }

    pub fn bodies(&self) -> Bodies<'_> {
        Bodies { states: &self.states, sims: &self.sims, shapes: &self.shapes, polygons: &self.polygons }
    }

    pub fn swept(&self, k: usize) -> f32 {
        f32::from_bits(self.sweeps[k].load(Ordering::Relaxed))
    }

    fn swap_blocks(&mut self) {
        for (cell, (contacts, touches)) in self.updates.iter_mut().zip(self.contacts.blocks_mut()) {
            swap(&mut open(cell).contacts, contacts);
            swap(&mut open(cell).touches, touches);
        }
    }

    fn search(&self, part: usize, Search { found, stack }: &mut Search) {
        for &s in self.moves.iter().skip(part * SHAPES).take(SHAPES) {
            let shape = &self.shapes[s as usize];
            if !shape.has(shape_flags::ALIVE) {
                continue;
            }
            let Aabb { lower, upper } = shape.fat;
            let is_found_back = !shape.in_static_tree && !(lower.x + lower.y + upper.x + upper.y).is_nan();
            let mut candidate = |t: i32| {
                if t == s {
                    return;
                }
                let other = &self.shapes[t as usize];
                if is_found_back
                    && !other.in_static_tree
                    && other.has(shape_flags::MOVED)
                    && other.has(shape_flags::ALIVE)
                    && other.move_index < shape.move_index
                {
                    return;
                }
                if self.pairs.find(pair_key(s, t)) == -1
                    && should_collide(shape, other, &self.sims, &self.joints)
                    && found.len() < MAX_CONTACTS
                {
                    found.push((s, t));
                }
            };
            if self.uses_quads {
                self.quad_tree.visit(shape.fat, stack, &mut candidate);
            } else {
                self.dynamic_tree.visit(shape.fat, &mut candidate);
            }
            if !shape.in_static_tree && !self.sims[shape.body as usize].is_static() {
                self.static_tree.visit(shape.fat, &mut candidate);
            }
        }
    }

    fn update(&self, Update { contacts, touches, results }: &mut Update) {
        self.bodies().update_block(Block { contacts, touches }, results);
    }
}

impl Work for Contacting {
    fn parts(&self, task: u32) -> (Range<usize>, bool) {
        let parts = match task {
            SEARCH => self.moves.len().div_ceil(SHAPES),
            UPDATE => 1 + self.contacts.len().div_ceil(BLOCK),
            _ => self.fast.len().div_ceil(SWEEPS),
        };
        (0..parts, true)
    }

    fn run(&self, task: u32, part: usize) {
        match task {
            SEARCH => self.search(part, &mut self.searches[part].lock().unwrap_or_else(PoisonError::into_inner)),
            UPDATE if part == 0 => self.growing_tree.lock().unwrap_or_else(PoisonError::into_inner).rebuild(),
            UPDATE => self.update(&mut self.updates[part - 1].lock().unwrap_or_else(PoisonError::into_inner)),
            _ => {
                for (&body, sweep) in self.fast.iter().zip(&self.sweeps).skip(part * SWEEPS).take(SWEEPS) {
                    sweep.store(self.sweep(body, task != SWEEP_STATIC).to_bits(), Ordering::Relaxed);
                }
            }
        }
    }
}

impl World {
    fn lend(&mut self) -> &mut Contacting {
        let work = Shift::work_mut(&mut self.contacting);
        swap(&mut work.states, &mut self.states);
        swap(&mut work.sims, &mut self.sims);
        swap(&mut work.shapes, &mut self.shapes);
        swap(&mut work.polygons, &mut self.polygons);
        swap(&mut work.joints, &mut self.joints);
        swap(&mut work.contacts, &mut self.contacts);
        swap(&mut work.pairs, &mut self.pairs);
        swap(&mut work.static_tree, &mut self.static_tree);
        swap(&mut work.dynamic_tree, &mut self.dynamic_tree);
        swap(&mut work.moves, &mut self.moves);
        swap(&mut work.fast, &mut self.fast);
        work
    }

    pub(crate) fn find_pairs(&mut self) {
        let count = self.moves.len();
        let workers = if count < MANY_SHAPES { 1 } else { self.def.workers as usize };
        let many = count * MANY_MOVES > self.dynamic_tree.leaf_count();
        let work = self.lend();
        work.uses_quads = many && work.quad_tree.build(&work.dynamic_tree);
        let parts = count.div_ceil(SHAPES);
        if work.searches.len() < parts {
            work.searches.resize_with(parts, Mutex::default);
        }
        Shift::run(&mut self.contacting, workers, parts, |shift| shift.stage(SEARCH));
        self.lend();
        let work = Shift::work_mut(&mut self.contacting);
        for cell in &mut work.searches[..parts] {
            let found = &mut open(cell).found;
            let left = MAX_CONTACTS - self.found_pairs.len();
            self.found_pairs.extend(&found[..found.len().min(left)]);
            empty(found);
        }
    }

    pub(crate) fn update_contacts_and_tree(&mut self) {
        let workers = if self.contacts.len() < MANY_CONTACTS { 1 } else { self.def.workers as usize };
        let blocks = self.contacts.len().div_ceil(BLOCK);
        let work = self.lend();
        if work.updates.len() < blocks {
            work.updates.resize_with(blocks, Mutex::default);
        }
        work.swap_blocks();
        swap(&mut work.dynamic_tree, open(&mut work.growing_tree));
        Shift::run(&mut self.contacting, workers, blocks + 1, |shift| shift.stage(UPDATE));
        let work = Shift::work_mut(&mut self.contacting);
        work.swap_blocks();
        swap(&mut work.dynamic_tree, open(&mut work.growing_tree));
        self.lend();
        let work = Shift::work_mut(&mut self.contacting);
        self.results.clear();
        for cell in &mut work.updates[..blocks] {
            self.results.extend_from_slice(&open(cell).results);
        }
    }

    pub(crate) fn sweep_fast(&mut self) {
        let count = self.fast.len();
        let workers = if count < MANY_FAST { 1 } else { self.def.workers as usize };
        let work = self.lend();
        if work.sweeps.len() < count {
            work.sweeps.resize_with(count, AtomicU32::default);
        }
        let only_bullets = work.states.len() <= MAX_STATES_PER_SWEEP * count
            && work.states.iter().all(|state| {
                let flags = state.flags();
                flags & KINEMATIC == 0 && (flags & DYNAMIC == 0 || flags & BULLET != 0)
            });
        let task = if only_bullets { SWEEP_STATIC } else { SWEEP };
        Shift::run(&mut self.contacting, workers, count.div_ceil(SWEEPS), |shift| shift.stage(task));
        self.lend();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::geometry::Geometry;
    use crate::math::V2;
    use crate::types::{BodyDef, BodyType, ShapeDef};

    fn balls(count: usize) -> World {
        let mut world = World::default();
        for i in 0..count {
            let position = V2::new(i as f32 * 10.0, 0.0);
            let body = world.create_body(&BodyDef { kind: BodyType::Dynamic, position, ..BodyDef::default() });
            world.add_shape(body, &Geometry::Circle { center: V2::ZERO, radius: 1.0 }, &ShapeDef::default());
        }
        world
    }

    #[test]
    fn two_moved_shapes_are_reported_once_by_the_first_searched() {
        let mut world = balls(3);
        world.update_pairs();
        for body in [2, 0, 1] {
            world.set_transform(body, V2::new(5.0 + body as f32 * 0.1, 0.0), 0.0);
        }
        world.find_pairs();
        world.found_pairs.sort_unstable();
        assert_eq!(world.found_pairs, [(0, 1), (2, 0), (2, 1)]);
    }

    #[test]
    fn a_shape_with_a_broken_box_keeps_its_pairs() {
        let mut world = balls(8);
        world.sims[7].c.x = f32::NAN;
        world.update_body_aabbs(7, 0.0);
        world.find_pairs();
        let pairs: BTreeSet<_> = world.found_pairs.iter().map(|&(s, t)| (s.min(t), s.max(t))).collect();
        assert!(pairs.into_iter().eq((0..7).map(|other| (other, 7))));
    }
}
