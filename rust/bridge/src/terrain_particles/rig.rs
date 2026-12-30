use loom_terrain_particles::{
    rig::LocalPose,
    rig_math::{Quat, Vec3},
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomRigVector {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl From<Vec3> for LoomRigVector {
    fn from([x, y, z]: Vec3) -> Self {
        Self { x, y, z }
    }
}

impl From<LoomRigVector> for Vec3 {
    fn from(v: LoomRigVector) -> Self {
        [v.x, v.y, v.z]
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomRigQuaternion {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl From<Quat> for LoomRigQuaternion {
    fn from([x, y, z, w]: Quat) -> Self {
        Self { x, y, z, w }
    }
}

impl From<LoomRigQuaternion> for Quat {
    fn from(v: LoomRigQuaternion) -> Self {
        [v.x, v.y, v.z, v.w]
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomRigPose {
    pub translation: LoomRigVector,
    pub rotation: LoomRigQuaternion,
    pub scale: LoomRigVector,
}

impl From<LocalPose> for LoomRigPose {
    fn from(pose: LocalPose) -> Self {
        Self {
            translation: pose.translation.into(),
            rotation: pose.rotation.into(),
            scale: pose.scale.into(),
        }
    }
}

impl From<LoomRigPose> for LocalPose {
    fn from(pose: LoomRigPose) -> Self {
        Self {
            translation: pose.translation.into(),
            rotation: pose.rotation.into(),
            scale: pose.scale.into(),
        }
    }
}
