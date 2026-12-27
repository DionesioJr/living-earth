use std::f32::consts::TAU;
use std::hash::Hash;
use std::ops::Range;

use bytemuck::Zeroable;
use earth_core::vegetation::{
    TALLEST_TREE_M, TREE_VARIANTS, TreeGroup, TreeInstance, WIDEST_CROWN_RADIUS_M,
};
use glam::DVec3;

use super::super::ground_plants::PlantView;
use super::broadleaf::Detail;
use super::library::MODELS;
use super::steady::Steady;
use super::{ClusterInstance, Settings, TreeCluster, VegetationLayer};
use crate::camera::{Pose, VERTICAL_FOV};
use crate::renderer::Gpu;

const CLOSE_END_M: f32 = 55.0;
const NEAR_END_M: f32 = 250.0;
const MIDDLE_END_M: f32 = 900.0;
const FADE_SHARE: f32 = 0.12;
const KEPT_WITHIN_M: f64 = 0.5;
const ALWAYS: f32 = 1.0e9;
const CLOSE: usize = 0;
const NEAR: usize = 1;
const MIDDLE: usize = 2;
const FAR: usize = 3;
const BANDS: usize = 4;

pub struct TreeView<'a> {
    pub pose: &'a Pose,
    pub aspect: f32,
    pub render_scale: f64,
    pub exaggeration: f64,
    pub plants: PlantView<'a>,
}

struct Batch {
    cluster: usize,
    band: usize,
    model: usize,
    trees: Range<u32>,
}

pub struct Chosen {
    steady: Steady,
    batches: Vec<Batch>,
    whole: Vec<(usize, Range<u32>)>,
    trees: Option<wgpu::Buffer>,
}

#[derive(Default)]
struct Batches {
    trees: Vec<TreeInstance>,
    batches: Vec<Batch>,
}

impl Batches {
    fn take(&mut self, cluster: usize, band: usize, model: usize, bucket: &mut Vec<TreeInstance>) {
        if bucket.is_empty() {
            return;
        }
        let first = self.trees.len() as u32;
        self.trees.append(bucket);
        self.batches.push(Batch {
            cluster,
            band,
            model,
            trees: first..self.trees.len() as u32,
        });
    }
}

fn join(whole: &mut Vec<(usize, Range<u32>)>, cluster: usize, trees: Range<u32>) {
    match whole.last_mut() {
        Some((last, joined)) if *last == cluster && joined.end == trees.start => {
            joined.end = trees.end;
        }
        _ => whole.push((cluster, trees)),
    }
}

fn fade(start_m: f32, end_m: f32) -> [f32; 4] {
    let width = |edge: f32| {
        if edge.abs() < ALWAYS {
            edge * FADE_SHARE
        } else {
            1.0
        }
    };
    [start_m, width(start_m), end_m, width(end_m)]
}

fn model_of(tree: &TreeInstance) -> usize {
    usize::from(tree.species) * usize::from(TREE_VARIANTS)
        + usize::from(tree.variation % TREE_VARIANTS)
}

fn size_of_tree(tree: &TreeInstance) -> (f64, f64) {
    (
        f64::from(tree.height) / f64::from(u8::MAX) * TALLEST_TREE_M,
        f64::from(tree.crown_radius) / f64::from(u8::MAX) * WIDEST_CROWN_RADIUS_M,
    )
}

impl TreeCluster {
    fn group_position(&self, group: &TreeGroup, eye: DVec3) -> DVec3 {
        let [east, north, up] = self.axes.map(|axis| axis.as_dvec3());
        let middle = group.middle;
        self.center - eye
            + east * (middle.x / self.reach.x)
            + north * (middle.y / self.reach.y)
            + up * middle.z
    }

    fn foot(&self, tree: &TreeInstance, eye: DVec3, exaggeration: f64) -> DVec3 {
        let [east, north, up] = self.axes.map(|axis| axis.as_dvec3());
        let [x, y, z] = tree
            .position
            .map(|value| f64::from(value) / f64::from(i16::MAX));
        self.center - eye + east * x + north * y + up * (z * self.reach.z * exaggeration)
    }

    fn members(&self, group: &TreeGroup) -> &[TreeInstance] {
        &self.instances[group.first as usize..(group.first + group.count) as usize]
    }

    fn placed(&self, eye: DVec3, fade: [f32; 4]) -> ClusterInstance {
        let [east, north, up] = self.axes;
        ClusterInstance {
            offset: (self.center - eye).as_vec3(),
            height_reach: self.reach.z as f32,
            east,
            north,
            up,
            fade,
        }
    }
}

pub(in crate::layers) fn is_in_view(
    pose: &Pose,
    aspect: f32,
    position: DVec3,
    radius: f64,
) -> bool {
    let distance = position.length();
    if distance <= radius {
        return true;
    }
    let half_diagonal =
        ((VERTICAL_FOV / 2.0).tan() * f64::from(1.0 + aspect * aspect).sqrt()).atan();
    let widest = (half_diagonal + (radius / distance).asin()).min(f64::from(TAU) / 2.0);
    position.dot(pose.forward) >= distance * widest.cos()
}

impl VegetationLayer {
    fn bind(&self, pass: &mut wgpu::RenderPass) {
        pass.set_bind_group(1, &self.materials, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
    }

    pub fn draw_casters(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        clusters: &[&TreeCluster],
        cascade: usize,
        reaches: impl Fn(DVec3, f64) -> bool,
    ) {
        if cascade == 0 {
            self.plants.draw_casters(gpu, pass, eye);
        }
        let detail = [Detail::Coarse, Detail::Coarse, Detail::Blob][cascade.min(2)];
        let mut gathered = Batches::default();
        let mut instances = Vec::new();
        let mut buckets = vec![Vec::new(); MODELS];
        for (index, cluster) in clusters.iter().enumerate() {
            instances.push(cluster.placed(eye, fade(-ALWAYS, ALWAYS)));
            for group in &cluster.groups {
                if !reaches(cluster.group_position(group, eye), group.radius_m) {
                    continue;
                }
                for tree in cluster.members(group) {
                    let (height, crown) = size_of_tree(tree);
                    if reaches(cluster.foot(tree, eye, 1.0), height + crown) {
                        buckets[model_of(tree)].push(*tree);
                    }
                }
            }
            for (model, bucket) in buckets.iter_mut().enumerate() {
                gathered.take(index, CLOSE, model, bucket);
            }
        }
        if gathered.batches.is_empty() {
            return;
        }
        let instances = gpu.vertex_buffer(&instances);
        let trees = gpu.vertex_buffer(&gathered.trees);
        pass.set_pipeline(&self.casters);
        self.bind(pass);
        pass.set_vertex_buffer(1, trees.slice(..));
        let stride = size_of::<ClusterInstance>() as u64;
        for batch in &gathered.batches {
            let at = batch.cluster as u64 * stride;
            pass.set_vertex_buffer(2, instances.slice(at..at + stride));
            let part = self.library.part(batch.model, detail);
            pass.draw_indexed(part.indices.clone(), 0, batch.trees.clone());
        }
    }

    fn select(
        &self,
        view: &TreeView,
        steady: &Steady,
        clusters: &[&TreeCluster],
    ) -> (Batches, Vec<(usize, Range<u32>)>) {
        let eye = view.pose.eye;
        let kept = KEPT_WITHIN_M as f32;
        let close_reach = CLOSE_END_M * (1.0 + FADE_SHARE) + kept;
        let near_reach = NEAR_END_M * (1.0 + FADE_SHARE) + kept;
        let middle_reach = MIDDLE_END_M * (1.0 + FADE_SHARE) + kept;
        let mut gathered = Batches::default();
        let mut whole = Vec::new();
        let mut close = vec![Vec::new(); MODELS];
        let mut near = vec![Vec::new(); MODELS];
        let mut middle = vec![Vec::new(); MODELS];
        let mut far = Vec::new();
        for (index, cluster) in clusters.iter().enumerate() {
            for group in &cluster.groups {
                let position = cluster.group_position(group, eye);
                let radius = steady.widened(position, group.radius_m);
                if !is_in_view(view.pose, view.aspect, position, radius) {
                    continue;
                }
                let nearest = (position.length() - group.radius_m) as f32;
                if cluster.detail > 0 || nearest >= middle_reach {
                    join(&mut whole, index, group.first..group.first + group.count);
                    continue;
                }
                for tree in cluster.members(group) {
                    let foot = cluster.foot(tree, eye, view.exaggeration);
                    let (height, crown) = size_of_tree(tree);
                    let middle_of_tree = foot + view.pose.geodetic.up() * (height / 2.0);
                    let size = steady.widened(middle_of_tree, (height / 2.0 + crown) * 1.5);
                    if !is_in_view(view.pose, view.aspect, middle_of_tree, size) {
                        continue;
                    }
                    let distance = foot.length() as f32;
                    if distance < close_reach {
                        close[model_of(tree)].push(*tree);
                    }
                    if distance > CLOSE_END_M - kept && distance < near_reach {
                        near[model_of(tree)].push(*tree);
                    }
                    if distance > NEAR_END_M - kept && distance < middle_reach {
                        middle[model_of(tree)].push(*tree);
                    }
                    if distance > MIDDLE_END_M - kept {
                        far.push(*tree);
                    }
                }
            }
            for (band, buckets) in [
                (CLOSE, &mut close),
                (NEAR, &mut near),
                (MIDDLE, &mut middle),
            ] {
                for (model, bucket) in buckets.iter_mut().enumerate() {
                    gathered.take(index, band, model, bucket);
                }
            }
            gathered.take(index, FAR, 0, &mut far);
        }
        (gathered, whole)
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        view: &TreeView,
        clusters: &[&TreeCluster],
    ) {
        let settings = Settings {
            mip_bias: view.render_scale.min(1.0).log2() as f32,
            ..Settings::zeroed()
        };
        gpu.queue
            .write_buffer(&self.settings, 0, bytemuck::bytes_of(&settings));
        let plants_view = (view.aspect, settings.mip_bias, view.exaggeration as f32);
        self.plants
            .draw(gpu, pass, view.pose, plants_view, &view.plants);
        let steady = Steady::new(view.pose, KEPT_WITHIN_M, |hasher| {
            view.aspect.to_bits().hash(hasher);
            view.exaggeration.to_bits().hash(hasher);
            for cluster in clusters {
                cluster.trees.hash(hasher);
            }
        });
        let mut chosen = self.chosen.borrow_mut();
        if !chosen
            .as_ref()
            .is_some_and(|chosen| chosen.steady.still_serves(&steady))
        {
            let (gathered, whole) = self.select(view, &steady, clusters);
            *chosen = Some(Chosen {
                steady,
                trees: (!gathered.trees.is_empty()).then(|| gpu.vertex_buffer(&gathered.trees)),
                batches: gathered.batches,
                whole,
            });
        }
        let Some(Chosen {
            batches,
            whole,
            trees,
            ..
        }) = chosen.as_ref()
        else {
            return;
        };
        if batches.is_empty() && whole.is_empty() {
            return;
        }
        let eye = view.pose.eye;
        let bands = [
            fade(-ALWAYS, CLOSE_END_M),
            fade(CLOSE_END_M, NEAR_END_M),
            fade(NEAR_END_M, MIDDLE_END_M),
            fade(MIDDLE_END_M, ALWAYS),
        ];
        let instances: Vec<ClusterInstance> = clusters
            .iter()
            .flat_map(|cluster| {
                let far = if cluster.detail > 0 {
                    fade(-ALWAYS, ALWAYS)
                } else {
                    bands[FAR]
                };
                [bands[CLOSE], bands[NEAR], bands[MIDDLE], far]
                    .map(|fade| cluster.placed(eye, fade))
            })
            .collect();
        let instances = gpu.vertex_buffer(&instances);
        let stride = size_of::<ClusterInstance>() as u64;
        let placed = |cluster: usize, band: usize| {
            let at = (cluster * BANDS + band) as u64 * stride;
            instances.slice(at..at + stride)
        };
        if let Some(trees) = trees {
            self.bind(pass);
            pass.set_vertex_buffer(1, trees.slice(..));
            let shadow = self.library.shadow.indices.clone();
            for (pipeline, detail, band) in [
                (&self.shadows, None, CLOSE),
                (&self.trees, Some(Detail::Near), CLOSE),
                (&self.trees, Some(Detail::Reduced), NEAR),
                (&self.trees, Some(Detail::Middle), MIDDLE),
            ] {
                pass.set_pipeline(pipeline);
                for batch in batches.iter().filter(|batch| batch.band == band) {
                    let indices = detail.map_or(shadow.clone(), |detail| {
                        self.library.part(batch.model, detail).indices.clone()
                    });
                    pass.set_vertex_buffer(2, placed(batch.cluster, band));
                    pass.draw_indexed(indices, 0, batch.trees.clone());
                }
            }
        }
        pass.set_pipeline(&self.impostors);
        pass.set_bind_group(1, &self.materials, &[]);
        if let Some(trees) = trees {
            pass.set_vertex_buffer(0, trees.slice(..));
            for batch in batches.iter().filter(|batch| batch.band == FAR) {
                pass.set_vertex_buffer(1, placed(batch.cluster, FAR));
                pass.draw(0..4, batch.trees.clone());
            }
        }
        let mut bound = None;
        for (cluster, range) in whole {
            if bound.replace(*cluster) != Some(*cluster) {
                pass.set_vertex_buffer(0, clusters[*cluster].trees.slice(..));
                pass.set_vertex_buffer(1, placed(*cluster, FAR));
            }
            pass.draw(0..4, range.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbour_variations_pick_different_models_of_one_species() {
        let tree = |variation| TreeInstance {
            species: 2,
            variation,
            ..TreeInstance::zeroed()
        };
        let models = [0, 1, 4, 5].map(|variation| model_of(&tree(variation)));
        assert_eq!(models, [10, 11, 14, 10]);
    }

    #[test]
    fn groups_in_a_row_become_one_draw() {
        let mut whole = Vec::new();
        for (cluster, trees) in [(0, 0..5), (0, 5..9), (0, 12..14), (1, 14..20)] {
            join(&mut whole, cluster, trees);
        }
        assert_eq!(whole, [(0, 0..9), (0, 12..14), (1, 14..20)]);
    }

    #[test]
    fn neighbour_bands_overlap_while_dithering() {
        let (near, middle) = (
            fade(CLOSE_END_M, NEAR_END_M),
            fade(NEAR_END_M, MIDDLE_END_M),
        );
        assert_eq!((near[2], near[3]), (middle[0], middle[1]));
    }
}
