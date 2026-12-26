use earth_core::collision::{Footing, World};
use earth_core::driving::{Ground, KERB_M, ROOF_M, Road, StreetHit, StreetIndex, Surface};
use glam::DVec2;

const WHEEL_PRINT_M: f64 = 0.15;
const ON_THE_GROUND_M: f64 = 0.3;
const TOUCHING_M: f64 = 1.0e-3;
const LIFT_M: f64 = 0.35;
const LIFT_BY_CLASS_M: f64 = 0.35;
const HIGHEST_DRAW_ORDER: f64 = 17.0;

pub struct Streetscape<'a> {
    pub world: &'a World,
    pub streets: &'a StreetIndex,
    pub road_height: &'a dyn Fn(f64, f64) -> f64,
    pub is_water: &'a dyn Fn(f64, f64) -> bool,
}

pub fn surface_height(
    road_height: &dyn Fn(f64, f64) -> f64,
    hit: Option<&StreetHit>,
    latitude: f64,
    longitude: f64,
) -> f64 {
    let Some(hit) = hit else {
        return road_height(latitude, longitude);
    };
    let lift = LIFT_M + LIFT_BY_CLASS_M * f64::from(hit.draw_order) / HIGHEST_DRAW_ORDER;
    if hit.is_bridge {
        return road_height(latitude, longitude) + lift;
    }
    let [from, to] = hit
        .ends
        .map(|[latitude, longitude]| road_height(latitude, longitude));
    from + (to - from) * hit.share + lift
}

impl Road for Streetscape<'_> {
    fn ground(&self, at: DVec2, feet: f64) -> Ground {
        let (latitude, longitude) = self.world.geographic(at);
        let hit = self.streets.at(latitude, longitude);
        let floor = surface_height(self.road_height, hit.as_ref(), latitude, longitude);
        Ground {
            height_m: self
                .world
                .support(at, feet.max(floor), floor, WHEEL_PRINT_M),
            surface: hit.map_or(Surface::OffStreet, |hit| hit.surface),
        }
    }

    fn contact(&self, at: DVec2, from: DVec2, feet: f64, radius: f64) -> Option<DVec2> {
        let (latitude, longitude) = self.world.geographic(at);
        let hit = self.streets.at(latitude, longitude);
        let floor = surface_height(self.road_height, hit.as_ref(), latitude, longitude);
        let is_on_ground = feet <= floor + ON_THE_GROUND_M;
        let footing = Footing { at, feet };
        let (distance, closest) =
            self.world
                .contact(footing, [KERB_M, ROOF_M], is_on_ground, radius)?;
        if distance > radius - TOUCHING_M {
            return None;
        }
        let away = (at - closest)
            .try_normalize()
            .or_else(|| (from - closest).try_normalize())?;
        Some(away * (radius - distance))
    }

    fn is_water(&self, at: DVec2) -> bool {
        let (latitude, longitude) = self.world.geographic(at);
        self.streets.at(latitude, longitude).is_none() && (self.is_water)(latitude, longitude)
    }
}
