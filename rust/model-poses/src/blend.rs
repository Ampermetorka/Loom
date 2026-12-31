use loom_terrain_particles::rig::LocalPose;
use loom_terrain_particles::rig_math::{
    IDENTITY, Quat, Vec3, dot4, fused, inverse_quat, mul_quat, slerp_from_identity, unit_quat,
};

#[inline(always)]
pub(crate) fn mix3(a: Vec3, b: Vec3, u: f32) -> Vec3 {
    [
        fused(u, b[0] - a[0], a[0]),
        fused(u, b[1] - a[1], a[1]),
        fused(u, b[2] - a[2], a[2]),
    ]
}

#[inline(always)]
pub(crate) fn mix4(a: Quat, b: Quat, u: f32) -> Quat {
    [
        fused(u, b[0] - a[0], a[0]),
        fused(u, b[1] - a[1], a[1]),
        fused(u, b[2] - a[2], a[2]),
        fused(u, b[3] - a[3], a[3]),
    ]
}

#[inline]
pub(crate) fn arc_between(a: Quat, b: Quat) -> (f32, f32) {
    let raw = dot4(a, b);
    let neg = raw < 0.0;
    let dot = if neg { -raw } else { raw };
    if dot > 0.9995 {
        return (if neg { -1.0 } else { 1.0 }, 0.0);
    }
    if dot.is_nan() {
        return (0.0, -1.0);
    }
    let whole = f64::from(dot.min(1.0)).acos() as f32;
    let sine = whole.sin();
    if sine.abs() < 1e-6 {
        return (0.0, -1.0);
    }
    (if neg { -whole } else { whole }, sine)
}

#[inline]
pub(crate) fn slerp_arc(a: Quat, b: Quat, u: f32, (whole, sine): (f32, f32)) -> Quat {
    if sine < 0.0 {
        return a;
    }
    let to = if whole.is_sign_negative() {
        [0.0 - b[0], 0.0 - b[1], 0.0 - b[2], 0.0 - b[3]]
    } else {
        b
    };
    let sum = if sine == 0.0 {
        mix4(a, to, u)
    } else {
        let angle = whole.abs();
        let part = angle * u;
        let from = (angle - part).sin() / sine;
        let to_share = part.sin() / sine;
        [
            a[0] * from + to[0] * to_share,
            a[1] * from + to[1] * to_share,
            a[2] * from + to[2] * to_share,
            a[3] * from + to[3] * to_share,
        ]
    };
    let length = dot4(sum, sum).sqrt();
    if length > 1e-6 {
        [
            sum[0] / length,
            sum[1] / length,
            sum[2] / length,
            sum[3] / length,
        ]
    } else {
        IDENTITY
    }
}

#[inline]
pub(crate) fn slerp(a: Quat, b: Quat, u: f32) -> Quat {
    let mut dot = dot4(a, b);
    let mut to = b;
    if dot < 0.0 {
        dot = -dot;
        to = [0.0 - b[0], 0.0 - b[1], 0.0 - b[2], 0.0 - b[3]];
    }
    let sum = if dot > 0.9995 {
        mix4(a, to, u)
    } else {
        let Some((from, to_share)) = shares(dot, u) else {
            return a;
        };
        [
            a[0] * from + to[0] * to_share,
            a[1] * from + to[1] * to_share,
            a[2] * from + to[2] * to_share,
            a[3] * from + to[3] * to_share,
        ]
    };
    let length = dot4(sum, sum).sqrt();
    if length > 1e-6 {
        [
            sum[0] / length,
            sum[1] / length,
            sum[2] / length,
            sum[3] / length,
        ]
    } else {
        IDENTITY
    }
}

fn shares(dot: f32, u: f32) -> Option<(f32, f32)> {
    if dot.is_nan() {
        return None;
    }
    let whole = f64::from(dot.min(1.0)).acos() as f32;
    let sine = whole.sin();
    if sine.abs() < 1e-6 {
        return None;
    }
    let part = whole * u;
    Some(((whole - part).sin() / sine, part.sin() / sine))
}

#[inline]
pub(crate) fn toward(from: &LocalPose, to: &LocalPose, u: f32) -> LocalPose {
    LocalPose {
        translation: mix3(from.translation, to.translation, u),
        rotation: slerp(from.rotation, to.rotation, u),
        scale: mix3(from.scale, to.scale, u),
    }
}

#[inline(always)]
pub(crate) fn offset_rotation(rotation: Quat, inv_first: Quat, w: f32) -> Quat {
    slerp_from_identity(mul_quat(rotation, inv_first), w)
}

#[inline(always)]
pub(crate) fn offset_translation(translation: Vec3, first: Vec3, w: f32) -> Vec3 {
    [
        (translation[0] - first[0]) * w,
        (translation[1] - first[1]) * w,
        (translation[2] - first[2]) * w,
    ]
}

#[inline(always)]
pub(crate) fn offset_scale(scale: Vec3, first: Vec3, w: f32) -> Vec3 {
    let ratio = [
        if first[0] != 0.0 {
            scale[0] / first[0]
        } else {
            1.0
        },
        if first[1] != 0.0 {
            scale[1] / first[1]
        } else {
            1.0
        },
        if first[2] != 0.0 {
            scale[2] / first[2]
        } else {
            1.0
        },
    ];
    mix3([1.0, 1.0, 1.0], ratio, w)
}

#[inline]
pub(crate) fn offset(clip: &LocalPose, first: &LocalPose, w: f32) -> LocalPose {
    LocalPose {
        translation: offset_translation(clip.translation, first.translation, w),
        rotation: offset_rotation(clip.rotation, inverse_quat(first.rotation), w),
        scale: offset_scale(clip.scale, first.scale, w),
    }
}

#[inline(always)]
pub(crate) fn add(pose: &LocalPose, offset: &LocalPose) -> LocalPose {
    LocalPose {
        translation: [
            pose.translation[0] + offset.translation[0],
            pose.translation[1] + offset.translation[1],
            pose.translation[2] + offset.translation[2],
        ],
        rotation: unit_quat(mul_quat(offset.rotation, pose.rotation)),
        scale: [
            pose.scale[0] * offset.scale[0],
            pose.scale[1] * offset.scale[1],
            pose.scale[2] * offset.scale[2],
        ],
    }
}
