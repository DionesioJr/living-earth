use glam::{DVec2, DVec3};

use super::description::Facing;
use super::shapes::{Builder, Paint, Place};

const GRID: DVec2 = DVec2::new(4.0, 6.0);
const ADVANCE: f64 = 5.6;
const RELIEF_M: f64 = 0.14;
const LIFT_M: f64 = 0.03;
const CAP_SHARE: f64 = 0.28;

pub(super) fn strokes(letter: char) -> &'static str {
    match letter.to_ascii_uppercase() {
        'A' => "00.04.26.44.40 02.42",
        'B' => "00.06.36.45.44.33.03 33.42.41.30.00",
        'C' => "45.36.16.05.01.10.30.41",
        'D' => "00.06.26.44.42.20.00",
        'E' => "46.06.00.40 03.33",
        'F' => "46.06.00 03.33",
        'G' => "45.36.16.05.01.10.30.41.43.23",
        'H' => "00.06 40.46 03.43",
        'I' => "20.26 10.30 16.36",
        'J' => "46.41.30.10.01",
        'K' => "00.06 46.02 13.40",
        'L' => "06.00.40",
        'M' => "00.06.23.46.40",
        'N' => "00.06.40.46",
        'O' => "10.30.41.45.36.16.05.01.10",
        'P' => "00.06.36.45.44.33.03",
        'Q' => "10.30.41.45.36.16.05.01.10 22.40",
        'R' => "00.06.36.45.44.33.03 23.40",
        'S' => "45.36.16.05.04.13.33.42.41.30.10.01",
        'T' => "06.46 26.20",
        'U' => "06.01.10.30.41.46",
        'V' => "06.20.46",
        'W' => "06.10.23.30.46",
        'X' => "00.46 06.40",
        'Y' => "06.23.46 23.20",
        'Z' => "06.46.00.40",
        '0' => "10.30.41.45.36.16.05.01.10 01.45",
        '1' => "15.26.20 10.30",
        '2' => "05.16.36.45.44.00.40",
        '3' => "06.46.23.33.42.41.30.10.01",
        '4' => "30.36.02.42",
        '5' => "46.06.03.33.42.41.30.00",
        '6' => "36.14.01.10.30.41.42.33.03",
        '7' => "06.46.10",
        '8' => "13.04.05.16.36.45.44.33.13.02.01.10.30.41.42.33",
        '9' => "10.32.45.36.16.05.04.13.43",
        _ => "",
    }
}

fn points(line: &str) -> impl Iterator<Item = DVec2> {
    line.split('.').filter_map(|pair| {
        let mut digits = pair.chars().filter_map(|digit| digit.to_digit(10));
        Some(DVec2::new(
            f64::from(digits.next()?),
            f64::from(digits.next()?),
        ))
    })
}

pub(super) struct Sign<'a> {
    pub text: &'a str,
    pub at: [f64; 3],
    pub facing: Facing,
    pub height: f64,
    pub stroke: f64,
}

pub(super) fn write(builder: &mut Builder, place: &Place, paint: Paint, sign: &Sign) {
    let &Sign {
        text,
        at,
        facing,
        height,
        stroke,
    } = sign;
    let (run, out) = match facing {
        Facing::DownU => (DVec3::Y, -DVec3::X),
        Facing::UpU => (-DVec3::Y, DVec3::X),
        Facing::UpV => (DVec3::X, DVec3::Y),
        Facing::DownV => (-DVec3::X, -DVec3::Y),
    };
    let unit = height / GRID.y;
    let count = text.chars().count().max(1) as f64;
    let length = ((count - 1.0) * ADVANCE + GRID.x) * unit;
    let start = DVec3::from_array(at) - run * length / 2.0;
    for (index, letter) in (0_u32..).zip(text.chars()) {
        let left = start + run * f64::from(index) * ADVANCE * unit;
        for line in strokes(letter).split_whitespace() {
            let path: Vec<DVec2> = points(line).map(|point| point * unit).collect();
            for pair in path.windows(2) {
                segment(builder, place, paint, [left, run, out], pair, stroke);
            }
        }
    }
}

fn segment(
    builder: &mut Builder,
    place: &Place,
    paint: Paint,
    [origin, run, out]: [DVec3; 3],
    ends: &[DVec2],
    stroke: f64,
) {
    let Some(direction) = (ends[1] - ends[0]).try_normalize() else {
        return;
    };
    let side = direction.perp() * stroke / 2.0;
    let cap = direction * stroke * CAP_SHARE;
    let flat = [
        ends[0] - cap - side,
        ends[1] + cap - side,
        ends[1] + cap + side,
        ends[0] - cap + side,
    ];
    let lifted =
        |lift: f64| flat.map(|point| origin + run * point.x + DVec3::Z * point.y + out * lift);
    builder.prism(place, paint, &lifted(LIFT_M), &lifted(RELIEF_M));
}
