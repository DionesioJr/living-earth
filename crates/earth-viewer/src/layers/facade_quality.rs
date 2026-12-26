use earth_core::buildings::ReliefLimits;

const RELIEF_M: f64 = 450.0;
const GEOMETRY_M: f64 = 110.0;
const TRIANGLES: f64 = 640_000.0;
const MOST_TRIANGLES: usize = 1_000_000;
const ROOF_M: f64 = 420.0;
const ROOF_TRIANGLES: f64 = 220_000.0;
const MOST_ROOF_TRIANGLES: usize = 360_000;
const SIMPLEST_REACH: f64 = 0.5;
const BALANCED_REACH: f64 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FacadeLevel {
    #[default]
    Simple,
    Relief,
    Complete,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FacadeQuality {
    pub level: FacadeLevel,
    pub relief_m: f64,
    pub geometry_m: f64,
    pub triangles: usize,
}

impl FacadeQuality {
    pub fn of(level: FacadeLevel, reach: f64) -> Self {
        let relief_m = if level == FacadeLevel::Simple {
            0.0
        } else {
            RELIEF_M * reach
        };
        let (geometry_m, triangles) = if level == FacadeLevel::Complete {
            (
                GEOMETRY_M * reach,
                ((TRIANGLES * reach) as usize).min(MOST_TRIANGLES),
            )
        } else {
            (0.0, 0)
        };
        Self {
            level,
            relief_m,
            geometry_m,
            triangles,
        }
    }

    pub fn for_reach(reach: f64) -> Self {
        let level = if reach <= SIMPLEST_REACH {
            FacadeLevel::Simple
        } else if reach < BALANCED_REACH {
            FacadeLevel::Relief
        } else {
            FacadeLevel::Complete
        };
        Self::of(level, reach)
    }

    pub fn roof_limits(&self, reach: f64) -> Option<ReliefLimits> {
        (self.level != FacadeLevel::Simple).then_some(ReliefLimits {
            reach_m: ROOF_M * reach,
            triangles: ((ROOF_TRIANGLES * reach) as usize).min(MOST_ROOF_TRIANGLES),
        })
    }

    pub fn geometry_limits(&self) -> Option<ReliefLimits> {
        (self.geometry_m > 0.0).then_some(ReliefLimits {
            reach_m: self.geometry_m,
            triangles: self.triangles,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_minimum_costs_nothing_more_and_the_reaches_grow_with_quality() {
        let low = FacadeQuality::for_reach(0.5);
        assert_eq!(low, FacadeQuality::of(FacadeLevel::Simple, 0.5));
        assert_eq!(
            (low.relief_m, low.geometry_limits().map(|_| ())),
            (0.0, None)
        );
        assert_eq!(FacadeQuality::for_reach(0.8).level, FacadeLevel::Relief);
        let [medium, maximum] = [1.0, 2.0].map(FacadeQuality::for_reach);
        assert_eq!(medium.level, FacadeLevel::Complete);
        assert!(medium.geometry_m < maximum.geometry_m);
        assert!(maximum.triangles <= MOST_TRIANGLES);
    }
}
