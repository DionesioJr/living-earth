use crate::tile::TileBounds;
use crate::vector_tiles::LongitudeLatitude;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Area {
    pub(super) west: f64,
    pub(super) south: f64,
    pub(super) east: f64,
    pub(super) north: f64,
}

impl Area {
    pub(super) fn of(points: &[LongitudeLatitude]) -> Self {
        let empty = Self {
            west: f64::MAX,
            south: f64::MAX,
            east: f64::MIN,
            north: f64::MIN,
        };
        points
            .iter()
            .fold(empty, |area, [longitude, latitude]| Self {
                west: area.west.min(*longitude),
                south: area.south.min(*latitude),
                east: area.east.max(*longitude),
                north: area.north.max(*latitude),
            })
    }

    pub(super) fn of_tile(tile: TileBounds) -> Self {
        Self {
            west: tile.west,
            south: tile.south(),
            east: tile.east(),
            north: tile.north,
        }
    }

    pub(super) fn touches(&self, other: &Area) -> bool {
        self.west < other.east
            && other.west < self.east
            && self.south < other.north
            && other.south < self.north
    }

    pub(super) fn contains(&self, latitude: f64, longitude: f64) -> bool {
        (self.west..=self.east).contains(&longitude)
            && (self.south..=self.north).contains(&latitude)
    }

    pub(super) fn widened(self, margin: f64) -> Self {
        Self {
            west: self.west - margin,
            south: self.south - margin,
            east: self.east + margin,
            north: self.north + margin,
        }
    }
}
