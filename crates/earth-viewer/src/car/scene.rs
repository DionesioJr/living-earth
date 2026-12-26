use earth_core::driving::{TRACK_M, WHEEL_RADIUS_M, WHEELBASE_M};
use earth_core::geodesy::Geodetic;
use glam::{DVec2, DVec3, Mat4, Quat, Vec3, Vec4};

use super::cockpit::STEERING_CENTRE;
use super::{Basis, CarView, Driving, digits};
use crate::layers::car::{CarScene, GlowVertex, Part};

const STEERING_RATIO: f64 = 13.0;
const COLUMN_TILT_RAD: f32 = -0.42;
const WHEEL_OUT_M: f64 = 0.04;
const SHADOW_HEIGHT_M: f64 = 0.035;
const SHADOW_DARKNESS: f32 = 0.55;
const CONTACT_DARKNESS: f32 = 0.45;
const SOFT_EDGE_M: f64 = 0.16;
const LONGEST_SHADOW_M: f64 = 7.0;
const LOWEST_SUN: f64 = 0.06;
const BEAM_FROM_M: f64 = 2.1;
const BEAM_TO_M: f64 = 34.0;
const BEAM_ROWS: usize = 18;
const BEAM_COLUMNS: usize = 12;
const BEAM_STRENGTH: f32 = 0.17;
const BEAM_LIFT_M: f64 = 0.06;
const METRES_PER_DEGREE_NORTH: f64 = 110_574.0;
const METRES_PER_DEGREE_EAST: f64 = 111_320.0;

pub struct SceneInput<'a> {
    pub eye: DVec3,
    pub view: CarView,
    pub sun: DVec3,
    pub uses_real_sun: bool,
    pub night: f64,
    pub road_height: &'a dyn Fn(f64, f64) -> f64,
}

fn placed(basis: &Basis, eye: DVec3) -> Mat4 {
    Mat4::from_cols(
        basis.right.as_vec3().extend(0.0),
        basis.ahead.as_vec3().extend(0.0),
        basis.up.as_vec3().extend(0.0),
        (basis.origin - eye).as_vec3().extend(1.0),
    )
}

pub fn scene(driving: &Driving, input: &SceneInput) -> CarScene {
    let car = &driving.car;
    let body = placed(&driving.body(), input.eye);
    let ground = Basis::new(driving.place(), car.heading, car.pitch, car.roll);
    let level = placed(&ground, input.eye);
    let mut parts = Vec::new();
    let spin = Quat::from_rotation_x(-car.spin as f32);
    for (index, (side, end)) in [(-1.0, 1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
        .into_iter()
        .enumerate()
    {
        let steer = if index < 2 { -car.steer as f32 } else { 0.0 };
        let centre = DVec3::new(
            side * (TRACK_M / 2.0 + WHEEL_OUT_M),
            end * WHEELBASE_M / 2.0,
            WHEEL_RADIUS_M,
        );
        let turned = Quat::from_rotation_z(steer) * spin;
        parts.push((
            Part::Wheel,
            level * Mat4::from_rotation_translation(turned, centre.as_vec3()),
        ));
    }
    let mut screen = Vec::new();
    match input.view {
        CarView::Behind => parts.extend([(Part::Shell, body), (Part::Hood, body)]),
        CarView::Seat => {
            let wheel = Quat::from_rotation_x(COLUMN_TILT_RAD)
                * Quat::from_rotation_y((car.steer * STEERING_RATIO) as f32);
            parts.extend([
                (Part::Hood, body),
                (Part::Cockpit, body),
                (
                    Part::SteeringWheel,
                    body * Mat4::from_rotation_translation(wheel, STEERING_CENTRE),
                ),
            ]);
            screen = digits::screen(car.speed_km_h(), &car.gearbox.gear.label()).vertices;
        }
    }
    let night = input.night as f32;
    let flag = |on: bool| f32::from(u8::from(on));
    CarScene {
        parts,
        screen,
        body,
        flags: Vec4::new(
            night,
            flag(car.is_braking),
            flag(car.speed < -0.05),
            flag(input.view == CarView::Seat),
        ),
        shadow: shadow(&ground, input),
        beam: if night > 0.01 {
            beam(driving, input)
        } else {
            Vec::new()
        },
    }
}

fn cross(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b - a).perp_dot(c - a)
}

fn hull(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let chain = |ordered: &mut dyn Iterator<Item = &DVec2>| {
        let mut half: Vec<DVec2> = Vec::new();
        for point in ordered {
            while half.len() > 1 && cross(half[half.len() - 2], half[half.len() - 1], *point) <= 0.0
            {
                half.pop();
            }
            half.push(*point);
        }
        half.pop();
        half
    };
    let mut ring = chain(&mut points.iter());
    ring.extend(chain(&mut points.iter().rev()));
    ring
}

fn outline() -> [DVec3; 16] {
    let corners = |half_width: f64, back: f64, front: f64, z: f64| {
        [
            DVec3::new(-half_width, back, z),
            DVec3::new(half_width, back, z),
            DVec3::new(half_width, front, z),
            DVec3::new(-half_width, front, z),
        ]
    };
    let mut points = [DVec3::ZERO; 16];
    let layers = [
        corners(0.84, -1.93, 1.93, 0.3),
        corners(0.86, -1.9, 0.9, 0.99),
        corners(0.78, 0.9, 1.9, 0.72),
        corners(0.66, -1.5, 0.15, 1.47),
    ];
    for (index, point) in layers.into_iter().flatten().enumerate() {
        points[index] = point;
    }
    points
}

fn patch(ground: &Basis, eye: DVec3, ring: &[DVec2], darkness: f32, glow: &mut Vec<GlowVertex>) {
    let middle = ring.iter().copied().sum::<DVec2>() / ring.len().max(1) as f64;
    let vertex = |at: DVec2, alpha: f32| {
        let point = ground.point(at.extend(SHADOW_HEIGHT_M));
        GlowVertex {
            position: (point - eye).as_vec3().to_array(),
            color: [0.0, 0.0, 0.0, alpha],
            kind: 0.0,
        }
    };
    let outer = |at: DVec2| at + (at - middle).normalize_or_zero() * SOFT_EDGE_M;
    let inner = |at: DVec2| at - (at - middle).normalize_or_zero() * SOFT_EDGE_M;
    for (index, from) in ring.iter().enumerate() {
        let to = ring[(index + 1) % ring.len()];
        let [a, b] = [inner(*from), inner(to)];
        let [c, d] = [outer(*from), outer(to)];
        glow.extend([
            vertex(middle, darkness),
            vertex(a, darkness),
            vertex(b, darkness),
        ]);
        glow.extend([vertex(a, darkness), vertex(c, 0.0), vertex(d, 0.0)]);
        glow.extend([vertex(a, darkness), vertex(d, 0.0), vertex(b, darkness)]);
    }
}

fn shadow(ground: &Basis, input: &SceneInput) -> Vec<GlowVertex> {
    let mut glow = Vec::new();
    let under = [
        DVec2::new(-0.8, -1.85),
        DVec2::new(0.8, -1.85),
        DVec2::new(0.8, 1.85),
        DVec2::new(-0.8, 1.85),
    ];
    patch(ground, input.eye, &under, CONTACT_DARKNESS, &mut glow);
    let sun = DVec3::new(
        input.sun.dot(ground.right),
        input.sun.dot(ground.ahead),
        input.sun.dot(ground.up),
    );
    if input.uses_real_sun && sun.z > LOWEST_SUN {
        let cast = outline()
            .into_iter()
            .map(|point| {
                let drift = sun.truncate() * (-point.z / sun.z);
                point.truncate() + drift.clamp_length_max(LONGEST_SHADOW_M)
            })
            .collect();
        patch(ground, input.eye, &hull(cast), SHADOW_DARKNESS, &mut glow);
    }
    glow
}

fn beam(driving: &Driving, input: &SceneInput) -> Vec<GlowVertex> {
    let car = &driving.car;
    let east_scale = METRES_PER_DEGREE_EAST * driving.latitude.to_radians().cos();
    let vertex = |row: usize, column: usize| {
        let along = row as f64 / BEAM_ROWS as f64;
        let across = column as f64 / BEAM_COLUMNS as f64 * 2.0 - 1.0;
        let forward = BEAM_FROM_M + (BEAM_TO_M - BEAM_FROM_M) * along;
        let right = across * (1.3 + 5.5 * along);
        let (sin, cos) = car.heading.sin_cos();
        let latitude = driving.latitude + (forward * cos - right * sin) / METRES_PER_DEGREE_NORTH;
        let longitude = driving.longitude + (forward * sin + right * cos) / east_scale;
        let height = (input.road_height)(latitude, longitude).max(car.height - 2.0) + BEAM_LIFT_M;
        let point = Geodetic::new(latitude, longitude, height).to_ecef();
        let fade = (1.0 - along).powf(1.4) * (along * 8.0).min(1.0) * (1.0 - across * across);
        let light = BEAM_STRENGTH * fade as f32 * input.night as f32;
        GlowVertex {
            position: (point - input.eye).as_vec3().to_array(),
            color: (Vec3::new(1.0, 0.92, 0.72) * light).extend(0.0).to_array(),
            kind: 1.0,
        }
    };
    let mut glow = Vec::with_capacity(BEAM_ROWS * BEAM_COLUMNS * 6);
    for row in 0..BEAM_ROWS {
        for column in 0..BEAM_COLUMNS {
            let [a, b] = [vertex(row, column), vertex(row, column + 1)];
            let [c, d] = [vertex(row + 1, column + 1), vertex(row + 1, column)];
            glow.extend([a, b, c, a, c, d]);
        }
    }
    glow
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hull_of_a_square_with_a_point_inside_is_the_square() {
        let points = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.5, 0.5]];
        assert_eq!(hull(points.map(DVec2::from).to_vec()).len(), 4);
    }
}
