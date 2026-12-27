use bytemuck::{Pod, Zeroable};
use earth_core::city_details::PropKind;
use glam::{DVec2, DVec3, UVec4, Vec3, Vec4};

pub const MOST_LAMPS: usize = 128;
pub const CELLS_ACROSS: usize = 16;
pub const CELL_M: f64 = 16.0;
const SLOTS: usize = 8;
const EMPTY_SLOT: u32 = 255;
const LOOKING_AHEAD_M: f64 = 56.0;
const UNLIT_ABOVE_SINE: f64 = 0.12;
const SOFTENING_M2: f64 = 4.0;

const WHITE_LED: Vec3 = Vec3::new(1.0, 0.90, 0.76);
const WARM_HERITAGE: Vec3 = Vec3::new(1.0, 0.62, 0.28);
const FLOODLIGHT_WHITE: Vec3 = Vec3::new(0.95, 0.97, 1.0);

#[derive(Clone, Copy, Debug)]
pub struct Lamp {
    pub head: DVec3,
    pub kind: PropKind,
}

#[derive(Clone, Copy)]
pub struct Shine {
    pub color: Vec3,
    pub below: f64,
    pub height_m: f64,
    pub reach_m: f64,
    pub forward_m: f64,
}

pub fn shine(kind: PropKind) -> Option<Shine> {
    let (color, below, height_m, reach_m, forward_m) = match kind {
        PropKind::Lantern => (WARM_HERITAGE, 0.8, 3.7, 12.0, 0.0),
        PropKind::Globe => (WARM_HERITAGE, 0.75, 4.2, 12.0, 0.0),
        PropKind::Lamp => (WHITE_LED, 0.65, 6.8, 18.0, 0.95),
        PropKind::Arm => (WHITE_LED, 0.65, 8.8, 22.0, 2.2),
        PropKind::Petal => (WHITE_LED, 0.8, 9.8, 24.0, 0.0),
        PropKind::TwinArm => (WHITE_LED, 0.75, 9.0, 24.0, 0.0),
        PropKind::Floodlight => (FLOODLIGHT_WHITE, 1.1, 14.6, 42.0, 0.3),
        _ => return None,
    };
    Some(Shine {
        color,
        below,
        height_m,
        reach_m,
        forward_m,
    })
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LampUniform {
    east: Vec4,
    north: Vec4,
    origin: Vec4,
    cells: [UVec4; CELLS_ACROSS * CELLS_ACROSS / 2],
    posts: [Vec4; MOST_LAMPS],
    tints: [Vec4; MOST_LAMPS],
}

struct Placed {
    at: DVec2,
    position: DVec3,
    shine: Shine,
}

impl Placed {
    fn intensity(&self) -> f64 {
        self.shine.below * (self.shine.height_m * self.shine.height_m + SOFTENING_M2)
    }

    fn gap_to(&self, low: DVec2) -> f64 {
        self.at.distance(self.at.clamp(low, low + CELL_M))
    }

    fn strength_at(&self, point: DVec2) -> f64 {
        let flat = self.at.distance_squared(point);
        self.intensity() / (flat + self.shine.height_m * self.shine.height_m + SOFTENING_M2)
    }
}

impl LampUniform {
    pub fn gather(
        lamps: impl Iterator<Item = Lamp>,
        eye: DVec3,
        up: DVec3,
        forward: DVec3,
        sun_sine: f64,
    ) -> Self {
        let mut uniform = Self::zeroed();
        if sun_sine >= UNLIT_ABOVE_SINE {
            return uniform;
        }
        let east = DVec3::Z.cross(up).try_normalize().unwrap_or(DVec3::Y);
        let north = up.cross(east);
        let flat = |point: DVec3| DVec2::new(point.dot(east), point.dot(north));
        let centre = flat(forward).normalize_or_zero() * LOOKING_AHEAD_M;
        let size = CELL_M * CELLS_ACROSS as f64;
        let origin = centre - size / 2.0;
        let mut placed: Vec<Placed> = lamps
            .filter_map(|lamp| {
                let shine = shine(lamp.kind)?;
                let position = lamp.head - eye;
                let at = flat(position);
                let reaches = at.distance(at.clamp(origin, origin + size)) < shine.reach_m;
                reaches.then_some(Placed {
                    at,
                    position,
                    shine,
                })
            })
            .collect();
        if placed.is_empty() {
            return uniform;
        }
        placed.sort_by(|a, b| {
            a.at.distance_squared(centre)
                .total_cmp(&b.at.distance_squared(centre))
        });
        placed.truncate(MOST_LAMPS);
        for (index, lamp) in placed.iter().enumerate() {
            uniform.posts[index] = lamp.position.as_vec3().extend(lamp.shine.reach_m as f32);
            uniform.tints[index] = (lamp.shine.color * lamp.intensity() as f32).extend(0.0);
        }
        for cell in 0..CELLS_ACROSS * CELLS_ACROSS {
            let place = DVec2::new((cell % CELLS_ACROSS) as f64, (cell / CELLS_ACROSS) as f64);
            let low = origin + place * CELL_M;
            let middle = low + CELL_M / 2.0;
            let mut near: Vec<usize> = (0..placed.len())
                .filter(|&index| placed[index].gap_to(low) < placed[index].shine.reach_m)
                .collect();
            near.sort_by(|&a, &b| {
                placed[b]
                    .strength_at(middle)
                    .total_cmp(&placed[a].strength_at(middle))
            });
            for word in 0..SLOTS / 4 {
                let packed = (0..4).fold(0, |packed, byte| {
                    let slot = near
                        .get(word * 4 + byte)
                        .map_or(EMPTY_SLOT, |&index| index as u32);
                    packed | slot << (byte * 8)
                });
                uniform.cells[cell / 2][(cell % 2) * 2 + word] = packed;
            }
        }
        uniform.east = east.as_vec3().extend(1.0);
        uniform.north = north.as_vec3().extend(0.0);
        uniform.origin = Vec4::new(origin.x as f32, origin.y as f32, 0.0, 0.0);
        uniform
    }

    #[cfg(test)]
    pub fn slots(&self, cell: usize) -> Vec<u32> {
        (0..SLOTS)
            .map(|slot| (self.cells[cell / 2][(cell % 2) * 2 + slot / 4] >> (slot % 4 * 8)) & 255)
            .filter(|&index| index != EMPTY_SLOT)
            .collect()
    }

    #[cfg(test)]
    pub fn is_lit(&self) -> bool {
        self.east.w > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: DVec3 = DVec3::new(6_378_000.0, 0.0, 0.0);

    fn lamp(north_m: f64, kind: PropKind) -> Lamp {
        Lamp {
            head: EYE + DVec3::Z * north_m,
            kind,
        }
    }

    fn gathered(lamps: Vec<Lamp>, sun_sine: f64) -> LampUniform {
        LampUniform::gather(lamps.into_iter(), EYE, DVec3::X, DVec3::Z, sun_sine)
    }

    #[test]
    fn lamps_stay_off_while_the_sun_is_up() {
        assert!(!gathered(vec![lamp(5.0, PropKind::Lamp)], 0.9).is_lit());
        assert!(gathered(vec![lamp(5.0, PropKind::Lamp)], -0.3).is_lit());
    }

    #[test]
    fn a_cell_keeps_the_strongest_lamps_and_far_posts_stay_out() {
        let posts = (0..40)
            .map(|index| lamp(f64::from(index) * 0.5, PropKind::Lamp))
            .chain([lamp(2_000.0, PropKind::Floodlight)])
            .collect();
        let uniform = gathered(posts, -0.3);
        let cells = CELLS_ACROSS * CELLS_ACROSS;
        assert!((0..cells).any(|cell| uniform.slots(cell).len() == SLOTS));
        assert!((0..cells).all(|cell| uniform.slots(cell).iter().all(|&index| index < 40)));
    }

    #[test]
    fn a_light_pool_only_adds_to_the_floor_below() {
        let color = crate::layers::GLOW_BLENDING.color;
        assert_eq!(color.src_factor, wgpu::BlendFactor::Dst);
        assert_eq!(color.dst_factor, wgpu::BlendFactor::One);
        assert_eq!(color.operation, wgpu::BlendOperation::Add);
    }

    #[test]
    fn posts_that_are_not_lamps_give_no_light() {
        assert!(shine(PropKind::Bench).is_none());
        assert!(shine(PropKind::Floodlight).unwrap().reach_m > 40.0);
    }
}
