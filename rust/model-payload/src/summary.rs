use crate::Model;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    pub clips: usize,
    pub meshes: usize,
    pub vertices: usize,
    pub triangles: usize,
    pub lower: [f32; 3],
    pub upper: [f32; 3],
}

impl Model<'_> {
    pub fn summary(&self) -> Summary {
        let mut summary = Summary {
            clips: self.clips.len(),
            meshes: self.meshes.len(),
            vertices: 0,
            triangles: 0,
            lower: [f32::INFINITY; 3],
            upper: [f32::NEG_INFINITY; 3],
        };
        for mesh in &self.meshes {
            summary.vertices += mesh.positions.len() / 3;
            summary.triangles += mesh.indices.len() / 3;
            for row in mesh.positions.rows::<3>() {
                let point = row.map(f32::from_le_bytes);
                for (axis, value) in point.into_iter().enumerate() {
                    summary.lower[axis] = summary.lower[axis].min(value);
                    summary.upper[axis] = summary.upper[axis].max(value);
                }
            }
        }
        summary
    }
}
