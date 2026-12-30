use super::{Element, Record, Value, particles::Alphabet};
use crate::{Snapshot, model::material_key};
use loom_raster_3d::GlyphMaterial;
use std::collections::BTreeMap;

const MOST_STYLES: usize = 128;

struct Style {
    material: Option<String>,
    letters: GlyphMaterial,
    slot: Option<usize>,
}

pub(crate) struct Letters {
    order: usize,
    styles: Vec<Style>,
}

impl Letters {
    pub(crate) fn slot(&self, material: Option<&str>) -> Option<usize> {
        let named = self.styles.iter().skip(1).find(|style| style.material.as_deref() == material);
        named.or(self.styles.first())?.slot
    }
}

#[derive(Default)]
pub(crate) struct Lettering {
    nodes: BTreeMap<u64, Letters>,
    has_changed: bool,
    ways: BTreeMap<u64, Way>,
}

#[derive(Default)]
struct Way {
    place: Option<[f32; 3]>,
    speed: f32,
    turn: f32,
}

impl Lettering {
    pub(super) fn retain(&mut self, keep: impl Fn(u64) -> bool) {
        self.nodes.retain(|&key, _| keep(key));
        self.ways.retain(|&key, _| keep(key));
    }

    pub(super) fn remove(&mut self, key: u64) {
        self.nodes.remove(&key);
    }

    pub(super) fn read(&mut self, element: Element, node: Record<'_>, water: bool, table: &mut Vec<char>) {
        let (values, material) = (node.values, node.get("material").unwrap_or(Value::Null));
        let mut alphabet = Alphabet { table: std::mem::take(table), dropped: 0, extended: true };
        let (letters, named) = alphabet.styles(values, material, water);
        *table = alphabet.table;
        let alphabets = Record::new(values, material).get("alphabets").unwrap_or(Value::Null);
        let names = Record::new(values, alphabets).fields.0;
        let mut styles = vec![Style { material: None, letters, slot: None }];
        let mut next = 0;
        for (i, (name, end, letters)) in named.into_iter().enumerate() {
            if i == next {
                next = end;
                let name = values.string(names[name]).unwrap_or_default();
                styles.push(Style { material: Some(material_key(name)), letters, slot: None });
            }
        }
        self.nodes.insert(element.key, Letters { order: element.index, styles });
        self.has_changed = true;
    }

    pub(crate) fn settle(&mut self, table: &mut Vec<GlyphMaterial>, moved: &mut Vec<u64>) {
        if !std::mem::take(&mut self.has_changed) {
            return;
        }
        table.clear();
        let mut nodes: Vec<_> = self.nodes.iter_mut().collect();
        nodes.sort_unstable_by_key(|(_, letters)| letters.order);
        for (&key, letters) in nodes {
            for style in &mut letters.styles {
                let known = table.iter().position(|known| *known == style.letters);
                let slot = known.or((table.len() < MOST_STYLES).then_some(table.len()));
                if slot == Some(table.len()) {
                    table.push(style.letters.clone());
                }
                if std::mem::replace(&mut style.slot, slot) != slot {
                    moved.push(key);
                }
            }
        }
    }

    pub(crate) fn go(&mut self, snapshot: &Snapshot<'_>, dt: f32, stir: impl Fn(u64) -> f32, moved: &mut Vec<u64>) {
        if !(dt > 0.) {
            return;
        }
        let follows = |node: &Letters| node.styles.iter().any(|style| style.letters.live.motion > 0.);
        for (&key, _) in self.nodes.iter().filter(|(_, node)| follows(node)) {
            let Some(node) = snapshot.authored(key).and_then(|id| snapshot.get(id)) else { continue };
            let place: [f32; 3] = std::array::from_fn(|i| node.world[3][i]);
            let way = self.ways.entry(key).or_default();
            let gone = way.place.replace(place).map_or(0., |old| {
                place.iter().zip(old).map(|(new, old)| (new - old) * (new - old)).sum::<f32>().sqrt() / dt
            });
            let speed = (gone + stir(key)).min(12.);
            way.speed += (speed - way.speed) * (dt * 8.).min(1.);
            let turn = (way.turn + way.speed * dt) % 32.;
            if turn.is_finite() && turn != way.turn {
                way.turn = turn;
                moved.push(key);
            }
        }
    }

    pub(crate) fn turn(&self, key: u64) -> f32 {
        self.ways.get(&key).map_or(0., |way| way.turn)
    }

    pub(crate) fn get(&self, key: u64) -> Option<&Letters> {
        self.nodes.get(&key)
    }

    pub(crate) fn moves(&self, snapshot: &Snapshot<'_>) -> bool {
        self.nodes.iter().any(|(&key, node)| {
            node.styles.iter().any(|style| style.letters.water || style.letters.live.rate > 0.)
                && snapshot.authored(key).and_then(|id| snapshot.get(id)).is_some_and(|node| node.shown)
        })
    }
}
