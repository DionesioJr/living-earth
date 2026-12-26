use serde::Deserialize;

use crate::data_file::inflate_exact;

pub const PLANT_VERTEX_BYTES: usize = 24;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PlantModel {
    pub height_m: f64,
    pub radius_m: f64,
    pub lods: Vec<[u32; 2]>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PlantModels {
    pub name: String,
    pub variants: Vec<PlantModel>,
}

#[derive(Deserialize)]
struct Manifest {
    vertices: usize,
    indices: usize,
    layers: u32,
    kinds: Vec<PlantModels>,
}

pub struct PlantLibrary {
    pub vertices: Vec<u8>,
    pub indices: Vec<u8>,
    pub layers: u32,
    pub kinds: Vec<PlantModels>,
}

impl PlantLibrary {
    pub fn parse(manifest: &str, compressed: &[u8]) -> Result<Self, String> {
        let manifest: Manifest =
            serde_json::from_str(manifest).map_err(|error| error.to_string())?;
        let split = manifest.vertices * PLANT_VERTEX_BYTES;
        let mut vertices = inflate_exact(compressed, split + manifest.indices * 4)?;
        let indices = vertices.split_off(split);
        let reaches_beyond = manifest.kinds.iter().any(|kind| {
            kind.variants.iter().any(|variant| {
                variant
                    .lods
                    .iter()
                    .any(|[first, count]| (first + count) as usize > manifest.indices)
            })
        });
        if reaches_beyond {
            return Err("modelo de planta fora do arquivo".to_owned());
        }
        Ok(Self {
            vertices,
            indices,
            layers: manifest.layers,
            kinds: manifest.kinds,
        })
    }
}
