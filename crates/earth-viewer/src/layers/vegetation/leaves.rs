use std::f32::consts::{PI, TAU};

use earth_core::vegetation::Species;
use glam::{Vec2, Vec3, vec2, vec3};

use super::random::Random;

pub const COLUMNS: u32 = 4;
pub const ROWS: u32 = 2;
const CELL: u32 = 256;
const LEVELS: u32 = 5;
const WIDTH: u32 = CELL * COLUMNS;
const HEIGHT: u32 = CELL * ROWS;
const CUTOFF: f32 = 0.5;

struct Foliage {
    color: Vec3,
    length: f32,
    width: f32,
    nodes: usize,
    leaves_per_node: usize,
}

struct Canvas {
    color: Vec<Vec3>,
    covered: Vec<bool>,
}

impl Foliage {
    fn of(species: Species) -> Self {
        let (color, length, width, nodes, leaves_per_node) = match species {
            Species::Mango => (vec3(52.0, 88.0, 32.0), 35.0, 10.0, 62, 8),
            Species::Oiti => (vec3(78.0, 108.0, 42.0), 19.0, 11.0, 95, 9),
            Species::Ficus => (vec3(42.0, 84.0, 34.0), 20.0, 12.0, 100, 9),
            Species::Flamboyant => (vec3(96.0, 132.0, 46.0), 12.0, 5.0, 70, 18),
            Species::Mangrove => (vec3(72.0, 104.0, 36.0), 22.0, 12.0, 80, 8),
            Species::Palm => (vec3(92.0, 124.0, 42.0), 100.0, 11.0, 30, 2),
        };
        Self {
            color,
            length,
            width,
            nodes,
            leaves_per_node,
        }
    }
}

impl Canvas {
    fn leaf(&mut self, base: Vec2, angle: f32, length: f32, width: f32, color: Vec3) {
        let along = Vec2::from_angle(angle);
        let tip = base + along * length;
        let low = (base.min(tip) - width).max(Vec2::splat(1.0));
        let high = (base.max(tip) + width).min(Vec2::splat(CELL as f32 - 2.0));
        for y in low.y as u32..=high.y.max(0.0) as u32 {
            for x in low.x as u32..=high.x.max(0.0) as u32 {
                let place = vec2(x as f32 + 0.5, y as f32 + 0.5) - base;
                let u = place.dot(along) / length;
                if !(0.0..=1.0).contains(&u) {
                    continue;
                }
                let v = place.dot(along.perp()) / (width / 2.0);
                if v.abs() > (PI * u.powf(0.75)).sin() {
                    continue;
                }
                let fold = if v < 0.0 { 0.86 } else { 1.0 };
                let midrib = if v.abs() < 0.12 { 1.28 } else { 1.0 };
                let index = (y * CELL + x) as usize;
                self.color[index] = color * fold * midrib;
                self.covered[index] = true;
            }
        }
    }
}

fn cluster(species: Species) -> Canvas {
    let foliage = Foliage::of(species);
    let mut random = Random::new(species as u64 + 11);
    let mut canvas = Canvas {
        color: vec![foliage.color * 0.75; (CELL * CELL) as usize],
        covered: vec![false; (CELL * CELL) as usize],
    };
    let center = Vec2::splat(CELL as f32 / 2.0);
    let twig = vec3(78.0, 66.0, 40.0);
    if species == Species::Palm {
        let length = CELL as f32;
        canvas.leaf(vec2(0.0, center.y), 0.0, length, 9.0, twig * 1.3);
        for node in 0..foliage.nodes {
            let u = (node as f32 + 0.5) / foliage.nodes as f32;
            for side in [-1.0, 1.0] {
                let angle = side * (1.05 - 0.55 * u + random.between(-0.06, 0.06));
                let reach = foliage.length * (1.15 - 0.6 * u * u) * random.between(0.85, 1.1);
                let color = foliage.color * random.between(0.8, 1.2);
                let base = vec2(u * length * 0.93, center.y);
                canvas.leaf(base, angle, reach, foliage.width, color);
            }
        }
        return canvas;
    }
    let spread = CELL as f32 / 2.0 - foliage.length * 0.8 - 4.0;
    for node in 0..foliage.nodes {
        let depth = node as f32 / foliage.nodes as f32;
        let around = Vec2::from_angle(random.between(0.0, TAU));
        let place = center + around * spread.max(40.0) * random.between(0.0, 1.0).sqrt();
        let branch = place - center;
        canvas.leaf(center, branch.to_angle(), branch.length(), 3.5, twig);
        let shade = 0.62 + 0.55 * depth;
        let heading = random.between(0.0, TAU);
        for leaf in 0..foliage.leaves_per_node {
            let angle = heading
                + TAU * leaf as f32 / foliage.leaves_per_node as f32
                + random.between(-0.9, 0.9);
            let tone = shade * random.between(0.85, 1.15);
            let yellow = random.between(0.0, 1.0).powi(4) * 0.35;
            let color = foliage.color.lerp(vec3(150.0, 150.0, 50.0), yellow) * tone;
            let length = foliage.length * random.between(0.75, 1.1);
            let stalk = Vec2::from_angle(angle) * random.between(0.0, foliage.length * 0.7);
            canvas.leaf(place + stalk, angle, length, foliage.width, color);
        }
    }
    canvas
}

fn base_level() -> Vec<[f32; 4]> {
    let mut pixels = vec![[0.0; 4]; (WIDTH * HEIGHT) as usize];
    for species in Species::ALL {
        let canvas = cluster(species);
        let (column, row) = (species as u32 % COLUMNS, species as u32 / COLUMNS);
        for y in 0..CELL {
            for x in 0..CELL {
                let from = (y * CELL + x) as usize;
                let to = ((row * CELL + y) * WIDTH + column * CELL + x) as usize;
                let color = canvas.color[from].min(Vec3::splat(255.0));
                let alpha = f32::from(u8::from(canvas.covered[from]));
                pixels[to] = [color.x, color.y, color.z, alpha];
            }
        }
    }
    pixels
}

fn halve(pixels: &[[f32; 4]], width: u32) -> Vec<[f32; 4]> {
    let height = pixels.len() as u32 / width;
    (0..height / 2)
        .flat_map(|y| (0..width / 2).map(move |x| (x, y)))
        .map(|(x, y)| {
            let four = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .map(|(dx, dy)| pixels[((2 * y + dy) * width + 2 * x + dx) as usize]);
            let weight: f32 = four.iter().map(|pixel| pixel[3] + 0.01).sum();
            let channel = |index: usize| {
                four.iter()
                    .map(|pixel| pixel[index] * (pixel[3] + 0.01))
                    .sum::<f32>()
                    / weight
            };
            let alpha = four.iter().map(|pixel| pixel[3]).sum::<f32>() / 4.0;
            [channel(0), channel(1), channel(2), alpha]
        })
        .collect()
}

fn coverage(pixels: &[[f32; 4]], gain: f32) -> f32 {
    let inside = pixels.iter().filter(|pixel| pixel[3] * gain > CUTOFF);
    inside.count() as f32 / pixels.len() as f32
}

fn gain_keeping(pixels: &[[f32; 4]], wanted: f32) -> f32 {
    let (mut low, mut high) = (0.5, 4.0);
    for _ in 0..12 {
        let middle = (low + high) / 2.0;
        if coverage(pixels, middle) < wanted {
            low = middle;
        } else {
            high = middle;
        }
    }
    high
}

pub fn atlas(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    use wgpu::util::DeviceExt;
    let mut level = base_level();
    let wanted = coverage(&level, 1.0);
    let mut bytes = Vec::new();
    for mip in 0..LEVELS {
        let gain = if mip == 0 {
            1.0
        } else {
            gain_keeping(&level, wanted)
        };
        bytes.extend(level.iter().flat_map(|[red, green, blue, alpha]| {
            [*red, *green, *blue, (alpha * gain * 255.0).min(255.0)].map(|value| value as u8)
        }));
        level = halve(&level, WIDTH >> mip);
    }
    let size = wgpu::Extent3d {
        width: WIDTH,
        height: HEIGHT,
        depth_or_array_layers: 1,
    };
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("leaves"),
                size,
                mip_level_count: LEVELS,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &bytes,
        )
        .create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_species_has_leaves_and_gaps() {
        for species in Species::ALL {
            let canvas = cluster(species);
            let covered = canvas.covered.iter().filter(|covered| **covered).count();
            let share = covered as f32 / canvas.covered.len() as f32;
            assert!((0.15..0.8).contains(&share), "{species:?}: {share}");
        }
    }
}
