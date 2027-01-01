use std::ops::{Index, IndexMut};

use crate::blocks::{BLOCK, Blocks};
use crate::collision::{Manifold, ManifoldPoint};
use crate::math::V2;
use crate::physics_buffer::push_tight;
use crate::types::Contact;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchPoint {
    pub anchor_a: V2,
    pub anchor_b: V2,
    pub separation: f32,
    pub normal_impulse: f32,
    pub tangent_impulse: f32,
    pub max_normal_impulse: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Touch {
    pub normal: V2,
    pub points: [TouchPoint; 2],
    pub friction: f32,
    pub restitution: f32,
    pub rolling_resistance: f32,
    pub(crate) ids: [u8; 2],
    pub(crate) owner: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Found {
    pub normal: V2,
    pub points: [TouchPoint; 2],
    pub ids: [u8; 2],
    pub count: u8,
}

#[derive(Debug, Default)]
pub struct Contacts {
    list: Blocks<Contact>,
    touches: Vec<Vec<Touch>>,
}

static NOTHING: Touch = Touch {
    normal: V2::ZERO,
    points: [TouchPoint {
        anchor_a: V2::ZERO,
        anchor_b: V2::ZERO,
        separation: 0.0,
        normal_impulse: 0.0,
        tangent_impulse: 0.0,
        max_normal_impulse: 0.0,
    }; 2],
    friction: 0.0,
    restitution: 0.0,
    rolling_resistance: 0.0,
    ids: [0; 2],
    owner: 0,
};

impl Found {
    pub fn new(m: &Manifold, center_a: V2, center_b: V2) -> Self {
        let mut found = Self { normal: m.normal, ..Self::default() };
        for p in [&m.p0, &m.p1].into_iter().take(m.count as usize) {
            let at = p.world_point();
            let (anchor_a, anchor_b, separation) = (at - center_a, at - center_b, p.separation);
            found.add(TouchPoint { anchor_a, anchor_b, separation, ..TouchPoint::default() }, u32::from(p.id));
        }
        found
    }

    #[inline(always)]
    pub fn add(&mut self, point: TouchPoint, id: u32) {
        let i = usize::from(self.count) & 1;
        self.points[i] = point;
        self.ids[i] = (id >> 4 | id) as u8;
        self.count += 1;
    }

    pub fn is_nothing(&self) -> bool {
        self.count == 0 && self.normal.x.to_bits() | self.normal.y.to_bits() == 0
    }
}

impl Touch {
    #[inline]
    pub fn push(&self, count: u8) -> f32 {
        let push = |k: usize| if usize::from(count) > k { self.points[k].max_normal_impulse } else { 0.0 };
        push(0) + push(1)
    }

    pub(crate) fn renew(&mut self, count: u8, found: &Found) {
        let [first, second] = self.ids;
        let [old_first, old_second] = self.points.each_ref().map(|p| (p.normal_impulse, p.tangent_impulse));
        (self.normal, self.points, self.ids) = (found.normal, found.points, found.ids);
        for (point, &id) in self.points.iter_mut().zip(&found.ids).take(usize::from(found.count)) {
            if count > 0 && first == id {
                (point.normal_impulse, point.tangent_impulse) = old_first;
            } else if count > 1 && second == id {
                (point.normal_impulse, point.tangent_impulse) = old_second;
            }
        }
    }
}

pub(crate) fn drop_touch(contacts: &mut [Contact], touches: &mut Vec<Touch>, i: usize) {
    if let Some(place) = contacts[i].place() {
        touches.swap_remove(place);
        contacts[i].set_place(None);
        if let Some(moved) = touches.get(place) {
            contacts[usize::from(moved.owner)].set_place(Some(place));
        }
    }
}

pub(crate) fn add_touch(contacts: &mut [Contact], touches: &mut Vec<Touch>, i: usize, touch: Touch) {
    contacts[i].set_place(Some(touches.len()));
    push_tight(touches, Touch { owner: i as u8, ..touch });
}

impl Contacts {
    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn bytes(&self) -> usize {
        let touches: usize = self.touches.iter().map(|block| block.capacity() * size_of::<Touch>()).sum();
        self.list.bytes() + touches + self.touches.capacity() * size_of::<Vec<Touch>>()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Contact> {
        self.list.iter()
    }

    pub fn touches(&self) -> impl Iterator<Item = (&Contact, &Touch)> {
        self.list.blocks().iter().zip(&self.touches).flat_map(|(contacts, touches)| {
            contacts.iter().map(|c| (c, c.place().map_or(&NOTHING, |place| &touches[place])))
        })
    }

    pub fn list(&self) -> &Blocks<Contact> {
        &self.list
    }

    pub(crate) fn list_mut(&mut self) -> &mut Blocks<Contact> {
        &mut self.list
    }

    #[inline]
    pub fn touch(&self, i: usize) -> &Touch {
        self.list[i].place().map_or(&NOTHING, |place| &self.touches[i / BLOCK][place])
    }

    #[inline]
    pub(crate) fn touch_mut(&mut self, i: usize) -> Option<&mut Touch> {
        self.list[i].place().map(|place| &mut self.touches[i / BLOCK][place])
    }

    pub fn manifold(&self, i: usize) -> Manifold {
        let touch = self.touch(i);
        let point = |k: usize| {
            let (p, id) = (&touch.points[k], u16::from(touch.ids[k]));
            ManifoldPoint {
                anchor_a: p.anchor_a,
                anchor_b: p.anchor_b,
                separation: p.separation,
                normal_impulse: p.normal_impulse,
                tangent_impulse: p.tangent_impulse,
                max_normal_impulse: p.max_normal_impulse,
                id: (id & 0xf0) << 4 | id & 0xf,
            }
        };
        let count = i32::from(self.list[i].points);
        Manifold { normal: touch.normal, p0: point(0), p1: point(1), count }
    }

    pub(crate) fn push(&mut self, contact: Contact, touch: Option<Touch>) {
        let i = self.list.len();
        self.list.push(contact);
        if self.touches.len() <= i / BLOCK {
            self.touches.push(Vec::new());
        }
        if let Some(touch) = touch {
            add_touch(self.list.block_mut(i / BLOCK), &mut self.touches[i / BLOCK], i % BLOCK, touch);
        }
    }

    pub(crate) fn swap_remove(&mut self, i: usize) {
        let last = self.list.len() - 1;
        let touch = self.list[last].place().map(|_| *self.touch(last));
        for i in [i, last] {
            drop_touch(self.list.block_mut(i / BLOCK), &mut self.touches[i / BLOCK], i % BLOCK);
        }
        self.list.swap_remove(i);
        if let Some(touch) = touch.filter(|_| i < last) {
            add_touch(self.list.block_mut(i / BLOCK), &mut self.touches[i / BLOCK], i % BLOCK, touch);
        }
        self.touches.truncate(last / BLOCK + 1);
    }

    pub(crate) fn forget(&mut self, i: usize) {
        drop_touch(
            self.list.block_mut(i / BLOCK),
            &mut self.touches[i / BLOCK],
            i % BLOCK,
        );
        let contact = &mut self.list[i];
        contact.points = 0;
        contact.set_place(None);
    }

    pub(crate) fn blocks_mut(&mut self) -> impl Iterator<Item = (&mut Vec<Contact>, &mut Vec<Touch>)> {
        self.list.blocks_mut().iter_mut().zip(&mut self.touches)
    }
}

impl Index<usize> for Contacts {
    type Output = Contact;

    #[inline]
    fn index(&self, i: usize) -> &Contact {
        &self.list[i]
    }
}

impl IndexMut<usize> for Contacts {
    #[inline]
    fn index_mut(&mut self, i: usize) -> &mut Contact {
        &mut self.list[i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touches_follow_their_contacts_when_others_leave() {
        let mut contacts = Contacts::default();
        let mut expected: Vec<(i32, Option<f32>)> = Vec::new();
        let mut seed = 5_u32;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % below
        };
        for shape_a in 0..5000 {
            if expected.is_empty() || next(9) < if shape_a % 2000 < 1000 { 6 } else { 3 } {
                let friction = (next(3) > 0).then_some(shape_a as f32);
                let touch = friction.map(|friction| Touch { friction, ..Touch::default() });
                contacts.push(Contact { shape_a, ..Contact::default() }, touch);
                expected.push((shape_a, friction));
            } else {
                let i = next(expected.len());
                contacts.swap_remove(i);
                expected.swap_remove(i);
            }
            if let Some(i) = (0..expected.len()).nth(next(200)).filter(|_| shape_a % 5 == 0) {
                let (block, own) = (i / BLOCK, i % BLOCK);
                drop_touch(contacts.list.block_mut(block), &mut contacts.touches[block], own);
                expected[i].1 = None;
            }
        }
        assert!(expected.len() > 2 * BLOCK);
        let kept = |i: usize| contacts.list[i].place().map(|_| contacts.touch(i).friction);
        let found: Vec<_> = (0..contacts.len()).map(|i| (contacts[i].shape_a, kept(i))).collect();
        assert_eq!(found, expected);
        assert_eq!(contacts.touches.iter().map(Vec::len).sum::<usize>(), expected.iter().flat_map(|e| e.1).count());
    }
}
