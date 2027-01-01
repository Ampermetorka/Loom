use super::theme::{Ink, Theme};
use crate::layout::style::{Align, Input};
use crate::model::Value;
use crate::values::{DYNAMIC, Result, Values};

const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub offset: [f64; 2],
    pub scale: [f64; 3],
    pub rotation: f64,
    pub flips: bool,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            offset: [0.0; 2],
            scale: [1.0; 3],
            rotation: 0.0,
            flips: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub radius: f64,
    pub border: f64,
    pub opacity: f64,
    pub depth: f64,
    pub background: Ink,
    pub foreground: Ink,
    pub tint: Ink,
    pub border_ink: Ink,
    pub vector: u32,
    pub align: Align,
    pub clips: bool,
    pub corners: bool,
    pub natural: bool,
    pub insets: bool,
    pub masks: bool,
    pub has_state: bool,
    pub groups_transform: bool,
    pub separate_plane: bool,
    pub is_disabled: bool,
}

impl Paint {
    const DEFAULT: Self = Self {
        radius: 0.0,
        border: 0.0,
        opacity: 1.0,
        depth: 0.0,
        background: Ink::NONE,
        foreground: Ink::NONE,
        tint: Ink::NONE,
        border_ink: Ink::NONE,
        vector: NONE,
        align: Align::Start,
        clips: false,
        corners: false,
        natural: false,
        insets: false,
        masks: false,
        has_state: false,
        groups_transform: false,
        separate_plane: false,
        is_disabled: false,
    };
}

impl Default for Paint {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Default)]
pub(crate) struct Paints {
    slots: Vec<u32>,
    custom: Vec<(Paint, u32)>,
}

impl Paints {
    pub(crate) fn len(&self) -> usize {
        self.slots.len()
    }

    pub(crate) fn reserve_exact(&mut self, additional: usize) {
        self.slots.reserve_exact(additional);
    }

    #[cfg(test)]
    pub(crate) fn capacity(&self) -> usize {
        self.slots.capacity()
    }

    pub(crate) fn capacity_bytes(&self) -> usize {
        self.slots.capacity() * size_of::<u32>() + self.custom.capacity() * size_of::<(Paint, u32)>()
    }

    pub(crate) fn clear(&mut self) {
        self.slots.clear();
        self.custom.clear();
    }

    pub(crate) fn get(&self, index: usize) -> Option<&Paint> {
        let &slot = self.slots.get(index)?;
        Some(if slot == NONE { &Paint::DEFAULT } else { &self.custom[slot as usize].0 })
    }

    pub(crate) fn push(&mut self, paint: Paint) {
        self.slots.push(NONE);
        self.set(self.slots.len() - 1, paint);
    }

    pub(crate) fn set(&mut self, index: usize, paint: Paint) {
        let slot = self.slots[index];
        if paint == Paint::DEFAULT && paint.radius.to_bits() | paint.border.to_bits() | paint.depth.to_bits() == 0 {
            if slot != NONE {
                self.custom.swap_remove(slot as usize);
                if let Some(&(_, moved)) = self.custom.get(slot as usize) {
                    self.slots[moved as usize] = slot;
                }
                self.slots[index] = NONE;
            }
        } else if slot == NONE {
            self.slots[index] = self.custom.len() as u32;
            self.custom.push((paint, index as u32));
        } else {
            self.custom[slot as usize].0 = paint;
        }
    }
}

impl std::ops::Index<usize> for Paints {
    type Output = Paint;

    fn index(&self, index: usize) -> &Paint {
        self.get(index).unwrap()
    }
}

#[cfg(test)]
impl std::ops::IndexMut<usize> for Paints {
    fn index_mut(&mut self, index: usize) -> &mut Paint {
        if self.slots[index] == NONE {
            self.slots[index] = self.custom.len() as u32;
            self.custom.push((Paint::DEFAULT, index as u32));
        }
        &mut self.custom[self.slots[index] as usize].0
    }
}

#[test]
fn default_paints_share_storage_while_custom_paints_move_and_change() {
    let mut paints = Paints::default();
    paints.reserve_exact(1024);
    for _ in 0..1024 {
        paints.push(Paint::default());
    }
    assert_eq!(paints.custom.capacity(), 0);
    assert!(paints.get(1024).is_none());
    let masked = Paint { masks: true, ..Paint::default() };
    let faded = Paint { opacity: 0.5, ..Paint::default() };
    paints.set(18, masked);
    paints.set(777, faded);
    paints.set(18, Paint::default());
    assert_eq!(paints[777], faded);
    paints.set(777, masked);
    assert_eq!(paints[18], Paint::default());
    assert_eq!(paints[777], masked);
    assert_eq!(paints.custom.len(), 1);
    paints.set(777, Paint::default());
    assert!(paints.custom.is_empty());
    paints.set(18, Paint { depth: -0.0, ..Paint::default() });
    assert!(paints[18].depth.is_sign_negative());
    paints.clear();
    paints.push(faded);
    assert_eq!(paints[0], faded);
    assert_eq!(paints.custom.len(), 1);
    assert!(paints.get(18).is_none());
}

pub(crate) mod key {
    pub const BACKGROUND: u16 = 17;
    pub const FOREGROUND: u16 = 18;
    pub const CORNER_RADIUS: u16 = 19;
    pub const BORDER_COLOR: u16 = 20;
    pub const BORDER_WIDTH: u16 = 21;
    pub const OPACITY: u16 = 22;
    pub const TEXT_ALIGN: u16 = 28;
    pub const ABOVE_NATIVES: u16 = 201;
    pub const BELOW_NATIVES: u16 = 237;
    pub const CLIP: u16 = 42;
    pub const OFFSET_X: u16 = 44;
    pub const OFFSET_Y: u16 = 45;
    pub const SCALE: u16 = 46;
    pub const ROTATION: u16 = 47;
    pub const TINT: u16 = 50;
    pub const DISABLED: u16 = 58;
    pub const CORNERS: u16 = 109;
    pub const SVG: u16 = 112;
    pub const SCALE_X: u16 = 146;
    pub const SCALE_Y: u16 = 147;
    pub const Z_INDEX: u16 = 174;
    pub const FLIPS: u16 = 258;
}

fn or(value: f64, default: f64) -> f64 {
    if value.is_nan() { default } else { value }
}

pub(crate) type ConstInks = crate::hashing::Map<crate::model::StringId, [Ink; 2]>;

fn cached_ink(
    theme: &mut Theme,
    cache: &mut ConstInks,
    values: Values<'_>,
    raw: Value,
    clears: bool,
) -> Result<Ink> {
    let Value::String(id) = raw else {
        return Ok(Ink::NONE);
    };
    if id.0 >= DYNAMIC {
        return Ok(theme.ink(values.string(id)?, clears));
    }
    let at = clears as usize;
    if let Some(pair) = cache.get(&id)
        && pair[at] != Ink::UNSET
    {
        return Ok(pair[at]);
    }
    let ink = theme.ink(values.string(id)?, clears);
    cache.entry(id).or_insert([Ink::UNSET; 2])[at] = ink;
    Ok(ink)
}

#[test]
fn a_sparse_color_keeps_both_clear_modes_and_never_caches_dynamic_text() {
    use crate::binary::Constants;
    use crate::model::StringId;
    use crate::values::Arena;

    let mut texts = vec!["unrelated"; 4096];
    texts.push("clear");
    let constants = Constants::of_texts(&texts);
    let mut arena = Arena::default();
    let dynamic = arena.push_text("#00ff00").unwrap();
    let values = Values { constants: &constants, arena: &arena };
    let mut theme = Theme::standard(false);
    let mut cache = ConstInks::default();
    let color = Value::String(StringId(4096));
    for clears in [true, false, false, true] {
        let ink = cached_ink(&mut theme, &mut cache, values, color, clears).unwrap();
        assert_eq!(ink, theme.ink("clear", clears));
    }
    let green = cached_ink(&mut theme, &mut cache, values, dynamic, false).unwrap();
    assert_eq!(green, theme.ink("#00ff00", false));
    let missing = Value::String(StringId(4097));
    assert!(cached_ink(&mut theme, &mut cache, values, missing, false).is_err());
    assert_eq!(cache.len(), 1);
    assert!(cache.capacity() < 4096);

    cache.clear();
    theme.forget_inks();
    theme.ink("#ff0000", false);
    let fresh = cached_ink(&mut theme, &mut cache, values, color, true).unwrap();
    assert_eq!(theme.rgba(fresh), [0.; 4]);
}


impl Paint {
    #[inline(always)]
    pub(crate) fn has_color(key: u16) -> bool {
        matches!(
            key,
            key::BACKGROUND | key::FOREGROUND | key::TINT | key::BORDER_COLOR
        )
    }

    #[inline(always)]
    pub(crate) fn has(key: u16) -> bool {
        matches!(
            key,
            key::CORNER_RADIUS
                | key::BORDER_WIDTH
                | key::OPACITY
                | key::Z_INDEX
                | super::effects::key::BACKFACE
                | key::TEXT_ALIGN
                | key::ABOVE_NATIVES | key::BELOW_NATIVES
                | key::CLIP
                | key::DISABLED
                | key::CORNERS
                | key::SVG
        )
    }

    #[inline(always)]
    pub(crate) fn apply_color(
        &mut self,
        theme: &mut Theme,
        cache: &mut ConstInks,
        values: Values<'_>,
        key: u16,
        raw: Value,
    ) -> Result<bool> {
        match key {
            key::BACKGROUND => self.background = cached_ink(theme, cache, values, raw, false)?,
            key::FOREGROUND => self.foreground = cached_ink(theme, cache, values, raw, true)?,
            key::TINT => self.tint = cached_ink(theme, cache, values, raw, false)?,
            key::BORDER_COLOR => self.border_ink = cached_ink(theme, cache, values, raw, true)?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(crate) fn apply(&mut self, key: u16, value: Input<'_>) {
        match key {
            key::CORNER_RADIUS => self.radius = or(value.finite(), 0.0),
            key::BORDER_WIDTH => self.border = or(value.finite(), 0.0),
            // Core Animation shows an opacity above 1 as 1; the display list refuses it.
            key::OPACITY => self.opacity = or(value.finite(), 1.0).clamp(0.0, 1.0),
            super::effects::key::BACKFACE => self.groups_transform = true,
            key::Z_INDEX => {
                self.groups_transform = true;
                self.depth = or(value.double().unwrap_or(0.0), -1000.0).clamp(-1000.0, 1000.0);
            }
            key::TEXT_ALIGN => {
                self.natural = value.text() == Some("natural");
                self.align = Align::text(value.text().unwrap_or(""));
            }
            key::ABOVE_NATIVES | key::BELOW_NATIVES => self.separate_plane = true,
            key::CLIP => self.clips = value.truthy(),
            key::DISABLED => self.is_disabled = value.truthy(),
            key::CORNERS => self.corners = !matches!(value, Input::Null),
            key::SVG => {
                let index = value.int().and_then(|i| u32::try_from(i).ok());
                self.vector = index.unwrap_or(NONE);
            }
            _ => {}
        }
    }

    pub(crate) fn apply_effects(&mut self, effects: Option<&super::effects::Effects>) {
        if let Some(effects) = effects {
            self.masks = effects.is_mask;
            if effects.segments().as_deref().is_some_and(|segments| segments.disabled) {
                self.opacity *= super::segments::DISABLED_OPACITY;
            }
        }
    }
}

impl Pose {
    pub(crate) fn apply(&mut self, key: u16, value: Input<'_>) {
        let number = value.finite();
        match key {
            key::OFFSET_X => self.offset[0] = or(number, 0.0),
            key::OFFSET_Y => self.offset[1] = or(number, 0.0),
            key::SCALE => self.scale[0] = or(number, 1.0),
            key::SCALE_X => self.scale[1] = or(number, 1.0),
            key::SCALE_Y => self.scale[2] = or(number, 1.0),
            key::ROTATION => self.rotation = or(number, 0.0),
            key::FLIPS => self.flips = value.truthy(),
            _ => {}
        }
    }

    pub(crate) fn is_still(&self) -> bool {
        let still = Self::default();
        let bits = |pose: &Self| {
            let [x, y] = pose.offset.map(f64::to_bits);
            let [all, across, down] = pose.scale.map(f64::to_bits);
            [x, y, all, across, down, pose.rotation.to_bits()]
        };
        !self.flips && bits(self) == bits(&still)
    }

    pub(crate) fn keep_equal_signs(&mut self, prior: Self) -> bool {
        let mut kept = false;
        let mut keep = |value: &mut f64, old: f64| {
            if *value == old && value.to_bits() != old.to_bits() {
                *value = old;
                kept = true;
            }
        };
        keep(&mut self.offset[0], prior.offset[0]);
        keep(&mut self.offset[1], prior.offset[1]);
        keep(&mut self.scale[0], prior.scale[0]);
        keep(&mut self.scale[1], prior.scale[1]);
        keep(&mut self.scale[2], prior.scale[2]);
        keep(&mut self.rotation, prior.rotation);
        kept
    }

    pub(crate) fn is_distorted(&self, mirrored: bool) -> bool {
        self.rotation != 0.0 || self.scale != [1.0; 3] || self.flips && mirrored
    }

    pub(crate) fn has(key: u16) -> bool {
        matches!(key, key::OFFSET_X..=key::ROTATION | key::SCALE_X | key::SCALE_Y | key::FLIPS)
    }
}
