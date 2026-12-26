use earth_core::vegetation::{Species, TREE_VARIANTS};
use glam::{Vec3, vec2, vec3};

use super::broadleaf::{Detail, broadleaf};
use super::mesh::{Models, Part, SHADOW, at};
use super::palm::palm;

pub const MODELS: usize = 6 * TREE_VARIANTS as usize;

const DETAILS: [Detail; 5] = [
    Detail::Near,
    Detail::Reduced,
    Detail::Middle,
    Detail::Coarse,
    Detail::Blob,
];

pub struct Library {
    pub models: Models,
    parts: Vec<[Part; 5]>,
    pub shadow: Part,
}

#[cfg(test)]
fn model_index(species: Species, variant: u8) -> usize {
    species as usize * usize::from(TREE_VARIANTS) + usize::from(variant)
}

fn ground_shadow(models: &mut Models) {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y): (f32, f32)| {
        let mut corner = at(Vec3::ZERO);
        corner.offset = vec3(x, y, 0.0) * 1.15;
        models.vertex(corner, SHADOW, 1.0, Vec3::Z, 0.0, vec2(x, y))
    });
    models.quad(corners);
}

impl Library {
    pub fn build() -> Self {
        let mut models = Models::default();
        let parts = Species::ALL
            .into_iter()
            .flat_map(|species| (0..TREE_VARIANTS).map(move |variant| (species, variant)))
            .map(|(species, variant)| {
                DETAILS.map(|detail| {
                    models.part(|models| match species {
                        Species::Palm => palm(models, u64::from(variant), detail),
                        _ => broadleaf(models, species, u64::from(variant), detail),
                    })
                })
            })
            .collect();
        let shadow = models.part(ground_shadow);
        Self {
            models,
            parts,
            shadow,
        }
    }

    pub fn part(&self, model: usize, detail: Detail) -> &Part {
        &self.parts[model][detail as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::vegetation::mesh::{ASPECT, LEAF, ModelVertex};

    fn vertices<'a>(library: &'a Library, part: &Part) -> Vec<&'a ModelVertex> {
        library.models.indices[part.indices.start as usize..part.indices.end as usize]
            .iter()
            .map(|index| &library.models.vertices[*index as usize])
            .collect()
    }

    fn triangles(part: &Part) -> u32 {
        (part.indices.end - part.indices.start) / 3
    }

    #[test]
    fn detail_costs_less_with_distance() {
        let library = Library::build();
        for model in 0..MODELS {
            let counts = DETAILS.map(|detail| triangles(library.part(model, detail)));
            assert!(counts[0] <= 14_000, "{model}: {counts:?}");
            assert!(
                counts.windows(2).all(|pair| pair[1] < pair[0]),
                "{model}: {counts:?}"
            );
        }
    }

    #[test]
    fn broadleaf_crowns_carry_hundreds_of_leaf_cards() {
        let library = Library::build();
        for species in Species::ALL {
            if species == Species::Palm {
                continue;
            }
            let part = library.part(model_index(species, 0), Detail::Near);
            let leaves = vertices(&library, part)
                .iter()
                .filter(|vertex| vertex.place[3] == LEAF)
                .count();
            assert!(leaves / 6 >= 800, "{species:?}: {}", leaves / 12);
        }
    }

    #[test]
    fn all_models_fit_in_a_small_share_of_the_memory() {
        let models = Library::build().models;
        let bytes = size_of_val(&models.vertices[..]) + size_of_val(&models.indices[..]);
        assert!(bytes < 64 << 20, "{bytes}");
    }

    #[test]
    fn variants_of_a_species_differ() {
        let library = Library::build();
        for species in Species::ALL {
            let shapes: Vec<Vec<[f32; 4]>> = (0..TREE_VARIANTS)
                .map(|variant| {
                    let part = library.part(model_index(species, variant), Detail::Near);
                    vertices(&library, part)
                        .iter()
                        .map(|vertex| vertex.place)
                        .collect()
                })
                .collect();
            assert_ne!(shapes[0], shapes[1]);
            assert_ne!(shapes[1], shapes[2]);
            assert_ne!(shapes[3], shapes[4]);
        }
    }

    #[test]
    fn models_stay_within_their_height_and_crown() {
        let library = Library::build();
        for model in 0..MODELS {
            for vertex in vertices(&library, library.part(model, Detail::Near)) {
                let [x, y, z, _] = vertex.place;
                let [dx, dy, dz, _] = vertex.offset;
                let top = z + dz / ASPECT;
                assert!((-0.02..=1.08).contains(&top), "{model}: {top}");
                let across = (x + dx).hypot(y + dy);
                assert!(across < 1.8, "{model}: {across}");
            }
        }
    }
}
