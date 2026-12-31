use crate::{
    Frame,
    geometry::Affine,
    list::{DisplayList, Error, Path},
};

pub fn path_bounds(
    verbs: &[u8],
    coordinates: &[f32],
    t: Affine,
    moves: bool,
) -> Result<Option<Frame>, Error> {
    let coordinates = coordinates.chunks_exact(2);
    if !coordinates.remainder().is_empty() {
        return Err(Error::Index);
    }
    transformed_bounds(verbs, coordinates.map(|pair| [pair[0], pair[1]]), t, moves)
}

pub(crate) fn transformed_bounds(
    verbs: &[u8],
    coordinates: impl ExactSizeIterator<Item = [f32; 2]>,
    t: Affine,
    moves: bool,
) -> Result<Option<Frame>, Error> {
    if !t.is_finite() {
        return Err(Error::Geometry);
    }
    let points = coordinates.map(|pair| {
        let (x, y) = t.apply(pair[0].into(), pair[1].into());
        [x, y]
    });
    loom_vectors::extent::path_bounds(verbs, points, moves)
        .map_err(|error| match error {
            loom_vectors::extent::Error::Geometry => Error::Geometry,
            loom_vectors::extent::Error::Index => Error::Index,
        })
        .map(|bounds| {
            bounds.map(|b| Frame {
                x: b.x,
                y: b.y,
                width: b.width,
                height: b.height,
            })
        })
}

impl Path {
    pub fn bounds(self, list: &DisplayList<'_>, moves: bool) -> Result<Option<Frame>, Error> {
        path_bounds(
            self.verbs.slice(list.verbs).ok_or(Error::Index)?,
            self.coordinates
                .slice(list.coordinates)
                .ok_or(Error::Index)?,
            self.transform,
            moves,
        )
    }
}
