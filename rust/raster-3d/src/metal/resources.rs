use super::commands::Format;
use super::{MAX_BUFFER, Program, floats, vector};
use crate::{Error, Mesh, Texture};
use std::sync::{Arc, LazyLock};

#[derive(Clone, Debug)]
pub enum Resource {
    Mesh(Mesh),
    Texture(Texture),
    Sheet(Sheet),
    Program(Arc<Program>),
    Numbers(Numbers),
}

#[derive(Clone, Debug)]
pub struct Numbers {
    id: u64,
    size: [usize; 2],
    values: Arc<[f32]>,
}

impl Numbers {
    pub fn new(size: [usize; 2], values: Arc<[f32]>) -> Result<Self, Error> {
        let is_whole = size.iter().all(|side| (1..=crate::MAX_SIDE).contains(side)) && size[0] * size[1] == values.len();
        if is_whole { Ok(Self { id: super::next_resource(), size, values }) } else { Err(Error::InvalidTexture) }
    }
}

#[derive(Clone, Debug)]
pub struct Sheet {
    pub(super) id: u64,
    size: [usize; 2],
    layers: usize,
    levels: usize,
    alpha: Arc<[u8]>,
}

impl Sheet {
    pub fn new(size: [usize; 2], layers: usize, levels: usize, alpha: Vec<u8>) -> Result<Self, Error> {
        let layer: usize = (0..levels).map(|level| size.map(|side| (side >> level).max(1)).iter().product::<usize>()).sum();
        if size.iter().any(|side| !(1..=crate::MAX_SIDE).contains(side))
            || !(1..=2048).contains(&layers)
            || !(1..=15).contains(&levels)
            || layer.checked_mul(layers) != Some(alpha.len())
        {
            return Err(Error::InvalidTexture);
        }
        Ok(Self { id: super::next_resource(), size, layers, levels, alpha: alpha.into() })
    }
}

pub struct Upload {
    pub shape: [u32; 5],
    pub bytes: Vec<u8>,
}

static WHITE: LazyLock<Texture> = LazyLock::new(|| Texture::new(1, 1, vec![255; 4]).unwrap());

pub(super) fn white() -> &'static Texture {
    &WHITE
}

impl Resource {
    pub fn id(&self) -> u64 {
        match self {
            Self::Mesh(mesh) => mesh.0.id,
            Self::Texture(texture) => texture.id,
            Self::Sheet(sheet) => sheet.id,
            Self::Program(program) => program.id,
            Self::Numbers(numbers) => numbers.id,
        }
    }

    pub fn upload(&self) -> Result<Upload, Error> {
        match self {
            Self::Program(_) => Err(Error::InvalidMesh),
            Self::Mesh(mesh) => corners(mesh),
            Self::Numbers(numbers) => {
                let shape = [Format::Real as usize, numbers.size[0], numbers.size[1], 1, 1].map(|part| part as u32);
                Ok(Upload { shape, bytes: numbers.values.iter().flat_map(|value| value.to_le_bytes()).collect() })
            }
            Self::Texture(texture) => {
                let shape = [Format::Rgba as usize, texture.width(), texture.height(), 1, texture.levels()];
                let mut bytes = Vec::new();
                for page in texture.pages() {
                    bytes.try_reserve_exact(page.len()).map_err(|_| Error::Limit)?;
                    bytes.extend_from_slice(page);
                }
                Ok(Upload { shape: shape.map(|part| part as u32), bytes })
            }
            Self::Sheet(sheet) => {
                let shape = [Format::Alpha as usize, sheet.size[0], sheet.size[1], sheet.layers, sheet.levels];
                Ok(Upload { shape: shape.map(|part| part as u32), bytes: sheet.alpha.to_vec() })
            }
        }
    }
}

pub(super) const CORNER: usize = 20;
pub(super) const MODEL_CORNER: usize = 64;

pub(super) fn stride(mesh: &Mesh) -> usize {
    if mesh.0.model.is_some() { MODEL_CORNER } else { CORNER }
}

fn corners(mesh: &Mesh) -> Result<Upload, Error> {
    let (vertices, indices, stride) = (mesh.vertices(), mesh.indices(), stride(mesh));
    let size = vertices.len().checked_mul(stride).and_then(|size| size.checked_add(indices.len() * 4));
    let size = size.filter(|&size| size <= MAX_BUFFER).ok_or(Error::Limit)?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size).map_err(|_| Error::Limit)?;
    for (i, vertex) in vertices.iter().enumerate() {
        floats(&mut bytes, vertex.position);
        if let Some(bindings) = &mesh.0.model {
            let binding = &bindings[i];
            floats(&mut bytes, [vertex.uv[0]]);
            floats(&mut bytes, vector(vertex.normal, vertex.uv[1]));
            floats(&mut bytes, binding.weights);
            bytes.extend(binding.joints.into_iter().flat_map(u16::to_le_bytes));
            bytes.extend(binding.card.into_iter().flat_map(i16::to_le_bytes));
            bytes.extend((!vertex.color).to_le_bytes());
        } else {
            bytes.extend(vertex.normal.map(|v| (v.clamp(-1., 1.) * 127.).round() as i8 as u8));
            bytes.push(0);
            bytes.extend(vertex.color.to_le_bytes());
        }
    }
    bytes.extend(indices.iter().flat_map(|i| i.to_le_bytes()));
    Ok(Upload { shape: [0, stride as u32, vertices.len() as u32, indices.len() as u32, 0], bytes })
}
