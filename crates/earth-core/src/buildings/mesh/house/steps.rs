use glam::{DVec2, DVec3};

use super::super::super::SurfaceColor;
use super::super::MeshBuilder;
use super::super::lot::Doorway;
use super::House;

const SMALLEST_DROP_M: f64 = 0.2;
const RISER_M: f64 = 0.18;
const TREAD_M: f64 = 0.27;
const MOST_STEPS: u32 = 14;
const FLIGHT_WIDTH_M: f64 = 1.2;
const SIDE_FLIGHT_WIDTH_M: f64 = 0.8;
const LONGEST_RAMP_RISE_M: f64 = 1.0;
const RAMP_WIDTH_M: f64 = 2.4;
const STEP_CONCRETE: SurfaceColor = SurfaceColor([168, 162, 150]);

impl MeshBuilder {
    pub(super) fn add_entrance(
        &mut self,
        house: &House,
        doorway: &Doorway,
        room_m: f64,
        ground_m: &dyn Fn(DVec2) -> f64,
    ) {
        let floor = house.look.ground;
        let outward = doorway.outward;
        let low = ground_m(doorway.door + outward * room_m.clamp(0.0, 1.5));
        let drop = floor - low;
        if drop < SMALLEST_DROP_M {
            return;
        }
        let count = ((drop / RISER_M).ceil() as u32).clamp(1, MOST_STEPS);
        let run = f64::from(count) * TREAD_M;
        let aside = outward.perp();
        if room_m >= run + 0.1 {
            let base = doorway.door - aside * FLIGHT_WIDTH_M / 2.0;
            self.add_flight(
                house,
                [base, aside * FLIGHT_WIDTH_M],
                outward * run,
                count,
                [low, floor],
            );
        } else if room_m >= SIDE_FLIGHT_WIDTH_M {
            let spare =
                [doorway.wall[0], doorway.wall[1]].map(|end| (end - doorway.door).dot(aside));
            let toward = if spare[0].abs() > spare[1].abs() {
                spare[0]
            } else {
                spare[1]
            };
            let reach = run.min(toward.abs());
            if reach < TREAD_M * 2.0 {
                return;
            }
            let along = aside * toward.signum();
            let base = doorway.door + outward * 0.02;
            self.add_flight(
                house,
                [base, outward * SIDE_FLIGHT_WIDTH_M],
                along * reach,
                count,
                [low, floor],
            );
        }
        if let Some(garage) = doorway.garage
            && drop < LONGEST_RAMP_RISE_M
            && room_m >= drop * 3.0
        {
            let base = garage - aside * RAMP_WIDTH_M / 2.0;
            self.add_ramp(
                house,
                base,
                aside * RAMP_WIDTH_M,
                outward * room_m.min(drop * 6.0),
                [low, floor],
            );
        }
    }

    fn add_flight(
        &mut self,
        house: &House,
        [base, width]: [DVec2; 2],
        run: DVec2,
        count: u32,
        [low, high]: [f64; 2],
    ) {
        let step = run / f64::from(count);
        let drop = (high - low) / f64::from(count);
        for index in 0..count {
            let [near, far] = [index, index + 1].map(|at| base + step * f64::from(at));
            let top = high - drop * f64::from(index);
            let tread = [
                near.extend(top),
                far.extend(top),
                (far + width).extend(top),
                (near + width).extend(top),
            ];
            self.add_plate(house, &tread, DVec3::Z, STEP_CONCRETE);
            let riser = [
                far.extend(top - drop),
                (far + width).extend(top - drop),
                (far + width).extend(top),
                far.extend(top),
            ];
            self.add_plate(
                house,
                &riser,
                step.normalize_or_zero().extend(0.0),
                STEP_CONCRETE,
            );
        }
        let end = base + run;
        for (edge, outward) in [(width, width), (DVec2::ZERO, -width)] {
            let flank = [
                (base + edge).extend(house.foot),
                (end + edge).extend(house.foot),
                (end + edge).extend(low),
                (base + edge).extend(high),
            ];
            self.add_plate(
                house,
                &flank,
                outward.normalize_or_zero().extend(0.0),
                STEP_CONCRETE,
            );
        }
    }

    fn add_ramp(
        &mut self,
        house: &House,
        base: DVec2,
        width: DVec2,
        run: DVec2,
        [low, high]: [f64; 2],
    ) {
        let slope = [
            base.extend(high),
            (base + run).extend(low),
            (base + run + width).extend(low),
            (base + width).extend(high),
        ];
        self.add_plate(house, &slope, DVec3::Z, STEP_CONCRETE);
    }
}
