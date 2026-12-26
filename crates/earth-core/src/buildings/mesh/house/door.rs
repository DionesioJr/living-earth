use glam::DVec2;

use super::super::decimetres;

const BAY_M: f64 = 2.2;
const DOOR_SALT: u32 = 51;
const GARAGE_SALT: u32 = 52;
const GARAGE_CHANCE: f32 = 0.45;

fn hashed(value: u32) -> u32 {
    let state = value.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

fn chance(key: u32, salt: u32) -> f32 {
    hashed(key ^ hashed(salt)) as f32 / 4_294_967_295.0
}

fn painted_wall_id(length_dm: u16, outward: DVec2, code: u16) -> u32 {
    let turned = outward
        .to_array()
        .map(|value| ((value * f64::from(i8::MAX)).round() as i32 + 128) as u32);
    hashed(
        u32::from(length_dm)
            ^ hashed(turned[0].wrapping_mul(257).wrapping_add(turned[1]))
            ^ (u32::from(code) << 16),
    )
}

pub(super) fn openings(
    [start, end]: [DVec2; 2],
    outward: DVec2,
    code: u16,
) -> (DVec2, Option<DVec2>) {
    let length_dm = decimetres(start.distance(end));
    let id = painted_wall_id(length_dm, outward, code);
    let length = f64::from(length_dm) * 0.1;
    let bays = (length / BAY_M + 0.5).floor().max(1.0);
    let door = (f64::from(chance(id, DOOR_SALT)) * bays)
        .floor()
        .min(bays - 1.0);
    let at = |bay: f64| start + (end - start).normalize_or_zero() * (bay + 0.5) * length / bays;
    let has_garage = bays >= 3.0 && chance(id, GARAGE_SALT) > GARAGE_CHANCE;
    (at(door), has_garage.then(|| at((door + 1.0) % bays)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_door_is_on_the_wall_and_stays_put() {
        let wall = [DVec2::ZERO, DVec2::new(9.0, 0.0)];
        let (door, garage) = openings(wall, DVec2::NEG_Y, 0x1234);
        assert_eq!(openings(wall, DVec2::NEG_Y, 0x1234), (door, garage));
        assert!((0.0..9.0).contains(&door.x), "{door}");
        assert!(garage.is_none_or(|garage| (garage.x - door.x).abs() > 1.0));
    }
}
