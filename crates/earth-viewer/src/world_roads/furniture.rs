use earth_core::city_details::{DetailMesh, DetailPlacement, DetailVertex, PropKind};
use earth_core::geodesy::{EnuFrame, Geodetic};
use earth_core::streets::surface_lift_m;
use earth_core::vector_tiles::{LongitudeLatitude, Street, StreetClass};
use earth_core::world_streets::{Furniture, FurnitureKind};
use glam::{DVec2, DVec3};

const SIGNAL_SNAP_M: f64 = 20.0;
const CROSSING_SNAP_M: f64 = 6.0;
const BESIDE_ROAD_M: f64 = 0.6;
const STRIPE_M: f64 = 0.5;
const STRIPE_LONG_M: f64 = 3.0;
const ZEBRA_LIFT_M: f64 = 0.06;
const PAINT: [u8; 4] = [197, 197, 192, 0];

struct Arm<'a> {
    ends: [DVec2; 2],
    street: &'a Street,
}

struct Snapped<'a> {
    at: DVec2,
    along: DVec2,
    distance_m: f64,
    street: &'a Street,
}

fn flat(frame: &EnuFrame, [longitude, latitude]: LongitudeLatitude) -> DVec3 {
    frame.from_ecef(Geodetic::new(latitude, longitude, 0.0).to_ecef())
}

fn snap<'a>(arms: &[Arm<'a>], point: DVec2, reach_m: f64) -> Option<Snapped<'a>> {
    arms.iter()
        .filter_map(|arm| {
            let [start, end] = arm.ends;
            let step = end - start;
            let length = step.length_squared();
            if length < 0.01 {
                return None;
            }
            let share = ((point - start).dot(step) / length).clamp(0.0, 1.0);
            let at = start + step * share;
            Some(Snapped {
                at,
                along: step.normalize(),
                distance_m: at.distance(point),
                street: arm.street,
            })
        })
        .filter(|found| found.distance_m <= reach_m)
        .min_by(|a, b| a.distance_m.total_cmp(&b.distance_m))
}

fn carries_cars(class: StreetClass) -> bool {
    class.draw_order() >= StreetClass::LivingStreet.draw_order()
}

struct Site<'a> {
    frame: &'a EnuFrame,
    ground_m: &'a dyn Fn(f64, f64) -> f64,
}

impl Site<'_> {
    fn heights(&self, at: DVec2) -> (f64, f64) {
        let place = Geodetic::from_ecef(
            self.frame.origin + self.frame.east * at.x + self.frame.north * at.y,
        );
        (
            -place.height_m,
            (self.ground_m)(place.latitude_deg, place.longitude_deg),
        )
    }

    fn signal(&self, found: &Snapped) -> DetailPlacement {
        let right = DVec2::new(found.along.y, -found.along.x);
        let at = found.at + right * (found.street.width_m() / 2.0 + BESIDE_ROAD_M);
        let (curve, ground) = self.heights(at);
        let facing = -found.along;
        DetailPlacement {
            kind: PropKind::Signal,
            position: [at.x, at.y, curve].map(|value| value as f32),
            ground: ground as f32,
            heading: facing.x.atan2(facing.y) as f32,
            stretch: 1.0,
            shelter: false,
        }
    }

    fn zebra(&self, mesh: &mut DetailMesh, found: &Snapped) {
        let across = found.along.perp();
        let half = found.street.width_m() / 2.0;
        let lift = surface_lift_m(found.street.class.draw_order()) + ZEBRA_LIFT_M;
        let mut from = -half + STRIPE_M / 2.0;
        while from + STRIPE_M <= half {
            let first = mesh.vertices.len() as u32;
            for (side, along) in [(0.0, -0.5), (STRIPE_M, -0.5), (STRIPE_M, 0.5), (0.0, 0.5)] {
                let at = found.at + across * (from + side) + found.along * (along * STRIPE_LONG_M);
                let (curve, ground) = self.heights(at);
                mesh.vertices.push(DetailVertex {
                    position: [at.x, at.y, curve + lift].map(|value| value as f32),
                    ground: ground as f32,
                    normal: [0, 0, 127, 0],
                    color: PAINT,
                    uv: [at.x as f32, at.y as f32],
                });
            }
            mesh.indices
                .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
            from += 2.0 * STRIPE_M;
        }
    }
}

pub fn mesh(
    frame: &EnuFrame,
    streets: &[Street],
    items: &[Furniture],
    ground_m: &dyn Fn(f64, f64) -> f64,
) -> DetailMesh {
    let mut mesh = DetailMesh {
        center: frame.origin,
        axes: [frame.east, frame.north, frame.up],
        vertices: Vec::new(),
        indices: Vec::new(),
        upright_from: 0,
        placements: Vec::new(),
        wires: Vec::new(),
    };
    if items.is_empty() {
        return mesh;
    }
    let arms: Vec<Arm> = streets
        .iter()
        .filter(|street| !street.tunnel && carries_cars(street.class))
        .flat_map(|street| {
            street.points.windows(2).map(move |pair| Arm {
                ends: [pair[0], pair[1]].map(|point| flat(frame, point).truncate()),
                street,
            })
        })
        .collect();
    let site = Site { frame, ground_m };
    for item in items {
        let point = flat(frame, item.point).truncate();
        match item.kind {
            FurnitureKind::Signal => {
                if let Some(found) = snap(&arms, point, SIGNAL_SNAP_M) {
                    mesh.placements.push(site.signal(&found));
                }
            }
            FurnitureKind::Crossing => {
                if let Some(found) = snap(&arms, point, CROSSING_SNAP_M) {
                    site.zebra(&mut mesh, &found);
                }
            }
        }
    }
    mesh.upright_from = mesh.indices.len() as u32;
    mesh
}
