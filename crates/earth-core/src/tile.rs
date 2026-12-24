use crate::geodesy::wrap_longitude;

pub const TILE_SAMPLES: usize = 257;
pub const TILE_CELLS: usize = TILE_SAMPLES - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileId {
    pub level: u8,
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileBounds {
    pub west: f64,
    pub north: f64,
    pub size: f64,
}

impl TileId {
    pub const ROOTS: [TileId; 2] = [TileId::new(0, 0, 0), TileId::new(0, 1, 0)];

    pub const fn new(level: u8, x: u32, y: u32) -> Self {
        Self { level, x, y }
    }

    pub fn columns(level: u8) -> u32 {
        2 << level
    }

    pub fn rows(level: u8) -> u32 {
        1 << level
    }

    pub fn containing(level: u8, latitude_deg: f64, longitude_deg: f64) -> Self {
        let size = 180.0 / Self::rows(level) as f64;
        let x = ((wrap_longitude(longitude_deg) + 180.0) / size) as u32;
        let y = ((90.0 - latitude_deg).max(0.0) / size) as u32;
        Self::new(
            level,
            x.min(Self::columns(level) - 1),
            y.min(Self::rows(level) - 1),
        )
    }

    pub fn bounds(self) -> TileBounds {
        let size = 180.0 / Self::rows(self.level) as f64;
        TileBounds {
            west: -180.0 + self.x as f64 * size,
            north: 90.0 - self.y as f64 * size,
            size,
        }
    }

    pub fn parent(self) -> Option<Self> {
        (self.level > 0).then(|| Self::new(self.level - 1, self.x / 2, self.y / 2))
    }

    pub fn children(self) -> [Self; 4] {
        let (level, x, y) = (self.level + 1, self.x * 2, self.y * 2);
        [
            Self::new(level, x, y),
            Self::new(level, x + 1, y),
            Self::new(level, x, y + 1),
            Self::new(level, x + 1, y + 1),
        ]
    }

    pub fn neighbor(self, east: i32, south: i32) -> Option<Self> {
        let columns = Self::columns(self.level) as i32;
        let y = self.y as i32 + south;
        (0..Self::rows(self.level) as i32).contains(&y).then(|| {
            let x = (self.x as i32 + east).rem_euclid(columns);
            Self::new(self.level, x as u32, y as u32)
        })
    }
}

impl TileBounds {
    pub fn south(&self) -> f64 {
        self.north - self.size
    }

    pub fn east(&self) -> f64 {
        self.west + self.size
    }

    pub fn widest_parallel(&self) -> f64 {
        0.0_f64.clamp(self.south(), self.north).to_radians().cos()
    }

    pub fn latitude(&self, row_fraction: f64) -> f64 {
        self.north - self.size * row_fraction
    }

    pub fn longitude(&self, column_fraction: f64) -> f64 {
        self.west + self.size * column_fraction
    }

    pub fn fractions(&self, latitude_deg: f64, longitude_deg: f64) -> (f64, f64) {
        let from_center = wrap_longitude(longitude_deg - self.longitude(0.5));
        let column = 0.5 + from_center / self.size;
        let row = (self.north - latitude_deg) / self.size;
        (column.clamp(0.0, 1.0), row.clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_contract_grid() {
        assert_eq!((TileId::columns(0), TileId::rows(0)), (2, 1));
        assert_eq!((TileId::columns(7), TileId::rows(7)), (256, 128));
        let bounds = TileId::new(7, 0, 0).bounds();
        assert_eq!(
            (bounds.west, bounds.north, bounds.size),
            (-180.0, 90.0, 1.40625)
        );
    }

    #[test]
    fn handles_poles_and_antimeridian() {
        assert_eq!(TileId::containing(7, 90.0, -180.0), TileId::new(7, 0, 0));
        assert_eq!(
            TileId::containing(7, -90.0, 179.999),
            TileId::new(7, 255, 127)
        );
        assert_eq!(TileId::containing(7, 0.0, 180.0).x, 0);
        assert_eq!(
            TileId::new(3, 0, 2).neighbor(-1, 0),
            Some(TileId::new(3, 15, 2))
        );
        assert_eq!(TileId::new(3, 0, 0).neighbor(0, -1), None);
        assert_eq!(TileId::new(3, 0, 7).neighbor(0, 1), None);
    }

    #[test]
    fn children_cover_parent_and_share_edges() {
        let parent = TileId::new(4, 9, 6);
        let children = parent.children();
        assert!(children.iter().all(|c| c.parent() == Some(parent)));
        assert_eq!(children[0].bounds().east(), children[1].bounds().west);
        assert_eq!(children[0].bounds().south(), children[2].bounds().north);
        assert_eq!(children[3].bounds().east(), parent.bounds().east());
        assert_eq!(children[3].bounds().south(), parent.bounds().south());
    }

    #[test]
    fn fractions_tolerate_rounding_at_tile_edges() {
        let bounds = TileId::new(7, 128, 64).bounds();
        assert_eq!(bounds.fractions(0.0, -1.0e-15), (0.0, 0.0));
        assert_eq!(bounds.fractions(0.0, bounds.east()).0, 1.0);
        let last = TileId::new(7, 255, 64).bounds();
        assert_eq!(last.fractions(0.0, -180.0).0, 1.0);
        let root = TileId::new(0, 1, 0).bounds();
        assert_eq!(root.fractions(0.0, 180.0).0, 1.0);
        assert_eq!(root.fractions(0.0, 0.0).0, 0.0);
    }

    #[test]
    fn containing_tile_has_the_point_in_bounds() {
        for level in 0..=7 {
            for (lat, lon) in [(-8.05, -34.9), (27.988, 86.925), (11.35, 142.2)] {
                let b = TileId::containing(level, lat, lon).bounds();
                assert!(b.west <= lon && lon <= b.east());
                assert!(b.south() <= lat && lat <= b.north);
            }
        }
    }
}
