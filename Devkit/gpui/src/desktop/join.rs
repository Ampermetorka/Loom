use gpui::{BackdropEffect, EffectBinding, EffectBlend, EffectStep, EffectTarget};
use std::rc::Rc;

pub(super) fn join(effect: &mut BackdropEffect) {
    let (start, end) = match effect.steps.as_slice() {
        [EffectStep::Draw { fragment: "keep_frag", target: EffectTarget::Texture { .. }, .. }, ..,
            EffectStep::Draw { fragment: "mix_frag", target: EffectTarget::Frame, .. }] => (1, effect.steps.len() - 1),
        _ => (0, effect.steps.len()),
    };
    let first = start + effect.steps[start..end]
        .iter()
        .take_while(|s| matches!(s, EffectStep::Compute { .. }))
        .count();
    let (through, tail) = effect.steps.split_at_mut(end);
    let Some((body, overlays)) = through[first..].split_first_mut() else {
        return;
    };
    let EffectStep::Draw {
        fragment: name,
        bindings: glass,
        target: EffectTarget::Frame,
        area,
        vertices,
        blend: EffectBlend::SourceOver,
        ..
    } = body
    else {
        return;
    };
    if *name != "glass_frag" {
        return;
    }
    let [
        EffectBinding::Texture(_),
        _,
        EffectBinding::Uniform(u),
        _,
        EffectBinding::Image(field),
        EffectBinding::Uniform(q),
    ] = glass.as_slice()
    else {
        return;
    };
    let overlay = |step: &EffectStep, expected: &str| {
        let EffectStep::Draw {
            fragment,
            bindings,
            target: EffectTarget::Frame,
            area: next,
            vertices: range,
            blend: EffectBlend::Replace,
            ..
        } = step
        else {
            return None;
        };
        let [
            EffectBinding::Frame,
            _,
            EffectBinding::Uniform(v),
            values,
            EffectBinding::Image(other),
            EffectBinding::Uniform(r),
        ] = bindings.as_slice()
        else {
            return None;
        };
        (*fragment == expected
            && area == next
            && vertices == range
            && u == v
            && q == r
            && Rc::ptr_eq(field, other))
        .then(|| values.clone())
    };
    let (rim, tint) = match overlays {
        [rim] => (rim, None),
        [tint, rim] => {
            let Some(values) = overlay(tint, "tint_frag") else {
                return;
            };
            (rim, Some(values))
        }
        _ => return,
    };
    let Some(values) = overlay(rim, "rim_frag") else {
        return;
    };
    if let Some(binding) = &tint && !matches!(binding, EffectBinding::Uniform(v) if v.len() == 52 && v[51] == 0.) {
        return;
    }
    if start != 0 {
        let (Some(tint), [_, EffectStep::Draw { fragment, bindings, .. }]) = (tint, overlays) else {
            return;
        };
        let [EffectStep::Draw { bindings: mix, area: last, blend: EffectBlend::Replace, .. }] = tail else {
            return;
        };
        if last != area || !matches!(mix.as_slice(), [EffectBinding::Frame, EffectBinding::Texture(_), EffectBinding::Uniform(v)] if v.len() == 4) {
            return;
        }
        bindings.push(tint);
        bindings.extend(mix.drain(1..));
        *fragment = "tinted_rim_frag";
        effect.steps.pop();
        effect.steps.remove(first + 1);
        return;
    }
    glass[3] = values;
    glass.push(EffectBinding::FramePixel);
    glass.push(tint.unwrap_or_else(|| EffectBinding::Uniform(Rc::new([0.; 52]))));
    *name = "glass_rim_frag";
    effect.steps.truncate(first + 1);
}

pub(super) fn reveal(effect: &BackdropEffect, share: f32) -> Option<BackdropEffect> {
    let mut steps = effect.steps.clone();
    let bindings = steps.iter_mut().find_map(|step| match step {
        EffectStep::Draw { fragment: "glass_rim_frag", bindings, .. } => Some(bindings),
        _ => None,
    })?;
    let EffectBinding::Uniform(values) = bindings.last_mut()? else { return None };
    *Rc::make_mut(values).get_mut(51)? = 1. - share;
    Some(BackdropEffect { bounds: effect.bounds, textures: effect.textures.clone(), steps })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_frame_draw_for_the_body_and_rim() {
        let mut effect = super::super::lens_sample().unwrap();
        join(&mut effect);
        assert_eq!(
            effect
                .steps
                .iter()
                .filter(|s| s.target() == EffectTarget::Frame)
                .count(),
            1
        );
        let Some(EffectStep::Draw {
            fragment: "glass_rim_frag",
            bindings,
            ..
        }) = effect.steps.last()
        else {
            panic!()
        };
        assert!(matches!(bindings.as_slice(), [.., EffectBinding::FramePixel, EffectBinding::Uniform(v)] if v.as_ref() == [0.; 52]));
    }
}
