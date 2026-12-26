use earth_core::vegetation::Ground;

use super::species::{Plant, SMALL_YARD};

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
    pub(super) kin: f64,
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

fn flower_of(patches: &Patches) -> Plant {
    match patches.kin {
        kin if kin < 0.36 => Plant::Daisy,
        kin if kin < 0.5 => Plant::Chanana,
        kin if kin < 0.64 => Plant::Gervao,
        _ => Plant::Periwinkle,
    }
}

fn blooming_share(patches: &Patches, rich: f64, poor: f64) -> f64 {
    if patches.bloom > 0.66 || patches.bloom < 0.28 {
        rich
    } else {
        poor
    }
}

fn shrub_of(patches: &Patches, roll: f64) -> Plant {
    let family = match patches.kin {
        kin if kin < 0.4 => Plant::SilverShrub,
        kin if kin < 0.52 => Plant::Shrub,
        kin if kin < 0.68 => Plant::DarkShrub,
        _ => Plant::DryShrub,
    };
    if roll < 0.72 {
        return family;
    }
    let others = [
        Plant::Shrub,
        Plant::DarkShrub,
        Plant::SilverShrub,
        Plant::WhiteBush,
        Plant::TwigShrub,
        if patches.dryness > 0.5 {
            Plant::DryBush
        } else {
            Plant::DryShrub
        },
    ];
    others[(((roll - 0.72) / 0.28 * others.len() as f64) as usize).min(others.len() - 1)]
}

pub(super) fn herbaceous(ground: Ground, patches: &Patches, dice: &mut Dice) -> Option<Choice> {
    let roll = dice.roll();
    let size = 0.75 + 0.5 * dice.roll();
    let tall = size * (0.75 + 0.9 * patches.stature);
    let grass = if patches.dryness > 0.56 {
        Plant::DryGrass
    } else if patches.stature > 0.4 {
        Plant::Meadow
    } else {
        Plant::Tuft
    };
    match ground {
        Ground::Wild => {
            let found = pick(
                roll,
                [
                    (flower_of(patches), blooming_share(patches, 0.11, 0.008)),
                    (Plant::Herb, 0.04),
                    (Plant::Tuft, 0.2),
                    (grass, 0.66),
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
                    (flower_of(patches), blooming_share(patches, 0.06, 0.004)),
                    (Plant::Herb, 0.02),
                    (Plant::DryGrass, 0.2 + 0.28 * patches.dryness),
                    (Plant::Meadow, 0.16 * patches.stature),
                    (Plant::Tuft, 0.42),
                ],
            )?;
            choice(found.0, size * 0.85)
        }
        Ground::Garden => {
            let found = pick(
                roll,
                [
                    (flower_of(patches), blooming_share(patches, 0.08, 0.003)),
                    (Plant::Herb, 0.03),
                    (Plant::Tuft, 0.68),
                ],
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
    let size = 0.8 + 0.8 * dice.roll() * dice.roll() + 0.3 * patches.stature;
    let dense = patches.thicket > 0.58;
    let (plant, shade) = match ground {
        Ground::Wild => {
            let lantana = blooming_share(patches, 0.09, 0.004);
            let share = if dense { 0.66 } else { 0.035 };
            let found = if roll < lantana {
                Plant::Lantana
            } else if roll < lantana + share {
                shrub_of(patches, (roll - lantana) / share)
            } else {
                return None;
            };
            (found, OPEN_SHADE)
        }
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
        Ground::Garden => (pick(roll, SMALL_YARD)?.0, OPEN_SHADE),
        Ground::Understory => {
            let found = pick(
                roll,
                [
                    (Plant::DarkShrub, if dense { 0.14 } else { 0.012 }),
                    (Plant::Taro, 0.025),
                    (Plant::Heliconia, 0.015),
                    (Plant::Fern, 0.06),
                    (Plant::WhiteBush, 0.01),
                ],
            )?;
            (found.0, SHADED)
        }
        Ground::Sparse => {
            let found = pick(
                roll,
                [
                    (Plant::DryShrub, if dense { 0.2 } else { 0.014 }),
                    (Plant::SilverShrub, if dense { 0.14 } else { 0.006 }),
                    (Plant::DryBush, if dense { 0.06 } else { 0.008 }),
                    (Plant::Lantana, blooming_share(patches, 0.03, 0.003)),
                    (Plant::TwigShrub, 0.008),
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
    let (plant, share) = match ground {
        Ground::Wild | Ground::Waterside => (Plant::Sward, 1.0),
        Ground::Garden => (Plant::Sward, 0.7),
        Ground::Sparse => (Plant::Sward, 0.3),
        Ground::Understory => (Plant::Sward, 0.35),
        _ => return None,
    };
    (dice.roll() < share).then(|| Choice {
        plant,
        size: 0.75 + 0.55 * dice.roll(),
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
