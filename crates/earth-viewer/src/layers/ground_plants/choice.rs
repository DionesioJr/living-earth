use earth_core::vegetation::Ground;

use super::species::Plant;

const OPEN_SHADE: u8 = super::scatter::OPEN_SHADE;
const SHADED: u8 = super::scatter::SHADED;

pub(super) fn mixed(seed: u64) -> u64 {
    let mut value = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ value >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ value >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ value >> 31
}

pub(super) struct Dice(pub(super) u64);

impl Dice {
    pub(super) fn roll(&mut self) -> f64 {
        self.0 = mixed(self.0);
        (self.0 >> 11) as f64 / (1_u64 << 53) as f64
    }
}

fn lattice(x: i64, y: i64, salt: u64) -> f64 {
    Dice(mixed((x as u64) << 32 ^ (y as u64 & 0xFFFF_FFFF)) ^ salt).roll()
}

pub(super) fn noise(east_m: f64, north_m: f64, wave_m: f64, salt: u64) -> f64 {
    let (x, y) = (east_m / wave_m, north_m / wave_m);
    let (left, bottom) = (x.floor(), y.floor());
    let smooth = |t: f64| t * t * (3.0 - 2.0 * t);
    let (across, along) = (smooth(x - left), smooth(y - bottom));
    let at = |dx: i64, dy: i64| lattice(left as i64 + dx, bottom as i64 + dy, salt);
    let low = at(0, 0) + (at(1, 0) - at(0, 0)) * across;
    let high = at(0, 1) + (at(1, 1) - at(0, 1)) * across;
    low + (high - low) * along
}

pub(super) struct Patches {
    pub(super) dryness: f64,
    pub(super) stature: f64,
    pub(super) thicket: f64,
    pub(super) bloom: f64,
}

pub(super) struct Choice {
    pub(super) plant: Plant,
    pub(super) size: f64,
    pub(super) shade: u8,
}

fn choice(plant: Plant, size: f64) -> Option<Choice> {
    Some(Choice {
        plant,
        size,
        shade: OPEN_SHADE,
    })
}

fn pick<const COUNT: usize>(roll: f64, options: [(Plant, f64); COUNT]) -> Option<(Plant, f64)> {
    let mut sum = 0.0;
    options.into_iter().find(|(_, share)| {
        sum += share;
        roll < sum
    })
}

pub(super) fn herbaceous(ground: Ground, patches: &Patches, dice: &mut Dice) -> Option<Choice> {
    let roll = dice.roll();
    let size = 0.75 + 0.5 * dice.roll();
    let tall = size * (0.65 + 0.8 * patches.stature);
    let grass = if patches.dryness > 0.56 {
        Plant::DryGrass
    } else if patches.stature > 0.4 {
        Plant::Meadow
    } else {
        Plant::Tuft
    };
    let blooming = if patches.bloom > 0.5 {
        Plant::Periwinkle
    } else {
        Plant::YellowFlower
    };
    let flowers = if patches.bloom > 0.72 || patches.bloom < 0.22 {
        0.12
    } else {
        0.004
    };
    match ground {
        Ground::Wild => {
            let found = pick(
                roll,
                [
                    (blooming, flowers),
                    (Plant::Herb, 0.025),
                    (Plant::Tuft, 0.2),
                    (grass, 0.68),
                ],
            )?;
            choice(found.0, if found.0 == grass { tall } else { size })
        }
        Ground::Waterside => {
            let found = pick(
                roll,
                [
                    (
                        Plant::Reeds,
                        if patches.thicket > 0.45 { 0.22 } else { 0.03 },
                    ),
                    (Plant::Taro, 0.012),
                    (Plant::Meadow, 0.4),
                    (Plant::Tuft, 0.3),
                ],
            )?;
            choice(found.0, size)
        }
        Ground::Sparse => {
            let found = pick(
                roll,
                [
                    (Plant::Herb, 0.02),
                    (Plant::DryGrass, 0.22 + 0.3 * patches.dryness),
                    (Plant::Meadow, 0.18 * patches.stature),
                    (Plant::Tuft, 0.45),
                ],
            )?;
            choice(found.0, size * 0.85)
        }
        Ground::Garden => {
            let found = pick(
                roll,
                [(blooming, flowers), (Plant::Herb, 0.02), (Plant::Tuft, 0.7)],
            )?;
            choice(found.0, size * 0.8)
        }
        Ground::Understory => {
            let found = pick(
                roll,
                [
                    (Plant::Litter, 0.5),
                    (
                        Plant::Fern,
                        if patches.thicket > 0.55 { 0.07 } else { 0.008 },
                    ),
                    (Plant::Herb, 0.03),
                    (Plant::Tuft, 0.32 * patches.stature),
                    (Plant::Meadow, 0.06 * patches.stature),
                ],
            )?;
            Some(Choice {
                plant: found.0,
                size: size * 0.9,
                shade: SHADED,
            })
        }
        Ground::Mangrove => {
            let found = pick(
                roll,
                [
                    (Plant::Fern, 0.05 * patches.thicket),
                    (Plant::Reeds, 0.02),
                    (Plant::Litter, 0.08),
                    (Plant::Herb, 0.06),
                ],
            )?;
            Some(Choice {
                plant: found.0,
                size,
                shade: SHADED,
            })
        }
        Ground::Creeper if patches.thicket > 0.4 => {
            let found = pick(roll, [(Plant::Creeper, 0.2), (Plant::DryGrass, 0.02)])?;
            choice(found.0, size)
        }
        _ => None,
    }
}

pub(super) fn woody(ground: Ground, patches: &Patches, dice: &mut Dice) -> Option<Choice> {
    let roll = dice.roll();
    let size = 0.9 + 0.9 * dice.roll() * dice.roll() + 0.3 * patches.stature;
    let dense = patches.thicket > 0.64;
    let wild = [
        (Plant::Shrub, 0.34),
        (Plant::TwigShrub, 0.13),
        (Plant::WhiteBush, 0.14),
        (Plant::DryBush, 0.14 * patches.dryness),
        (Plant::Hibiscus, 0.012),
        (Plant::Bougainvillea, 0.006),
    ];
    let scaled = |share: f64| wild.map(|(plant, part)| (plant, part * share));
    let (plant, shade) = match ground {
        Ground::Wild => (
            pick(roll, scaled(if dense { 0.65 } else { 0.05 }))?.0,
            OPEN_SHADE,
        ),
        Ground::Waterside => {
            let found = pick(
                roll,
                [
                    (Plant::Banana, 0.03),
                    (Plant::Taro, 0.08),
                    (Plant::Shrub, if dense { 0.3 } else { 0.03 }),
                    (Plant::Heliconia, 0.02),
                ],
            )?;
            (found.0, OPEN_SHADE)
        }
        Ground::Garden => {
            let found = pick(
                roll,
                [
                    (Plant::Hibiscus, 0.02),
                    (Plant::Bougainvillea, 0.012),
                    (Plant::Banana, 0.008),
                    (Plant::Heliconia, 0.014),
                    (Plant::Shrub, 0.03),
                ],
            )?;
            (found.0, OPEN_SHADE)
        }
        Ground::Understory => {
            let found = pick(
                roll,
                [
                    (Plant::Shrub, if dense { 0.22 } else { 0.015 }),
                    (Plant::Taro, 0.025),
                    (Plant::Heliconia, 0.015),
                    (Plant::Fern, 0.06),
                    (Plant::WhiteBush, 0.02),
                ],
            )?;
            (found.0, SHADED)
        }
        Ground::Sparse => {
            let found = pick(
                roll,
                [
                    (Plant::Shrub, if dense { 0.3 } else { 0.012 }),
                    (Plant::DryBush, if dense { 0.1 } else { 0.012 }),
                    (Plant::WhiteBush, if dense { 0.07 } else { 0.004 }),
                    (Plant::TwigShrub, 0.012),
                ],
            )?;
            (found.0, OPEN_SHADE)
        }
        _ => return None,
    };
    Some(Choice { plant, size, shade })
}

pub(super) fn lawn(ground: Ground, dice: &mut Dice) -> Option<Choice> {
    (ground == Ground::Lawn).then(|| Choice {
        plant: Plant::Lawn,
        size: 0.85 + 0.3 * dice.roll(),
        shade: OPEN_SHADE,
    })
}

pub(super) fn cover(ground: Ground, dice: &mut Dice) -> Option<Choice> {
    let plant = match ground {
        Ground::Wild | Ground::Sparse | Ground::Waterside => Plant::Tuft,
        Ground::Garden => Plant::Lawn,
        _ => return None,
    };
    let size = if plant == Plant::Lawn { 1.2 } else { 0.45 } + 0.45 * dice.roll();
    Some(Choice {
        plant,
        size,
        shade: OPEN_SHADE,
    })
}

pub(super) fn fallen(ground: Ground, dice: &mut Dice) -> Option<Choice> {
    let share = match ground {
        Ground::Lawn => 0.16,
        Ground::Wild | Ground::Sparse | Ground::Garden | Ground::Understory => 0.45,
        _ => 0.0,
    };
    (dice.roll() < share).then(|| Choice {
        plant: Plant::Litter,
        size: 0.8 + 0.5 * dice.roll(),
        shade: SHADED,
    })
}
