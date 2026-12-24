use glam::DVec3;

pub const SEMI_MAJOR_AXIS_M: f64 = 6_378_137.0;
pub const FLATTENING: f64 = 1.0 / 298.257_223_563;
pub const SEMI_MINOR_AXIS_M: f64 = SEMI_MAJOR_AXIS_M * (1.0 - FLATTENING);
pub const ECCENTRICITY_SQUARED: f64 = FLATTENING * (2.0 - FLATTENING);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geodetic {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub height_m: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct EnuFrame {
    pub origin: DVec3,
    pub east: DVec3,
    pub north: DVec3,
    pub up: DVec3,
}

impl Geodetic {
    pub fn new(latitude_deg: f64, longitude_deg: f64, height_m: f64) -> Self {
        Self {
            latitude_deg,
            longitude_deg,
            height_m,
        }
    }

    pub fn up(self) -> DVec3 {
        let (sin_lat, cos_lat) = self.latitude_deg.to_radians().sin_cos();
        let (sin_lon, cos_lon) = self.longitude_deg.to_radians().sin_cos();
        DVec3::new(cos_lat * cos_lon, cos_lat * sin_lon, sin_lat)
    }

    pub fn from_direction(direction: DVec3) -> Self {
        Self {
            latitude_deg: direction
                .z
                .atan2(direction.x.hypot(direction.y))
                .to_degrees(),
            longitude_deg: direction.y.atan2(direction.x).to_degrees(),
            height_m: 0.0,
        }
    }

    pub fn to_ecef(self) -> DVec3 {
        let up = self.up();
        let prime_vertical = SEMI_MAJOR_AXIS_M / (1.0 - ECCENTRICITY_SQUARED * up.z * up.z).sqrt();
        let horizontal = prime_vertical + self.height_m;
        let vertical = prime_vertical * (1.0 - ECCENTRICITY_SQUARED) + self.height_m;
        DVec3::new(up.x * horizontal, up.y * horizontal, up.z * vertical)
    }

    pub fn from_ecef(position: DVec3) -> Self {
        let distance_from_axis = position.x.hypot(position.y);
        let mut latitude = position
            .z
            .atan2(distance_from_axis * (1.0 - ECCENTRICITY_SQUARED));
        for _ in 0..8 {
            let sin_lat = latitude.sin();
            let prime_vertical =
                SEMI_MAJOR_AXIS_M / (1.0 - ECCENTRICITY_SQUARED * sin_lat * sin_lat).sqrt();
            latitude = (position.z + ECCENTRICITY_SQUARED * prime_vertical * sin_lat)
                .atan2(distance_from_axis);
        }
        let (sin_lat, cos_lat) = latitude.sin_cos();
        let height_m = distance_from_axis * cos_lat + position.z * sin_lat
            - SEMI_MAJOR_AXIS_M * (1.0 - ECCENTRICITY_SQUARED * sin_lat * sin_lat).sqrt();
        Self {
            latitude_deg: latitude.to_degrees(),
            longitude_deg: position.y.atan2(position.x).to_degrees(),
            height_m,
        }
    }

    pub fn enu_frame(self) -> EnuFrame {
        let up = self.up();
        let (sin_lon, cos_lon) = self.longitude_deg.to_radians().sin_cos();
        let east = DVec3::new(-sin_lon, cos_lon, 0.0);
        EnuFrame {
            origin: self.to_ecef(),
            east,
            north: up.cross(east),
            up,
        }
    }
}

impl EnuFrame {
    pub fn to_ecef(&self, enu: DVec3) -> DVec3 {
        self.origin + self.east * enu.x + self.north * enu.y + self.up * enu.z
    }

    pub fn from_ecef(&self, position: DVec3) -> DVec3 {
        let offset = position - self.origin;
        DVec3::new(
            offset.dot(self.east),
            offset.dot(self.north),
            offset.dot(self.up),
        )
    }
}

pub fn wrap_longitude(longitude_deg: f64) -> f64 {
    (longitude_deg + 180.0).rem_euclid(360.0) - 180.0
}

pub fn intersect_ellipsoid(origin: DVec3, direction: DVec3, height_m: f64) -> Option<(f64, f64)> {
    let inverse_radii = DVec3::new(
        1.0 / (SEMI_MAJOR_AXIS_M + height_m),
        1.0 / (SEMI_MAJOR_AXIS_M + height_m),
        1.0 / (SEMI_MINOR_AXIS_M + height_m),
    );
    let o = origin * inverse_radii;
    let d = direction * inverse_radii;
    let length = d.length();
    let unit = d / length;
    let closest = -o.dot(unit);
    let miss_squared = (o + unit * closest).length_squared();
    if miss_squared > 1.0 {
        return None;
    }
    let half_chord = (1.0 - miss_squared).sqrt();
    let far = (closest + half_chord) / length;
    (far >= 0.0).then_some(((closest - half_chord) / length, far))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_known_reference_points() {
        let cases = [
            (0.0, 0.0, 0.0, DVec3::new(6_378_137.0, 0.0, 0.0)),
            (0.0, 90.0, 0.0, DVec3::new(0.0, 6_378_137.0, 0.0)),
            (90.0, 0.0, 0.0, DVec3::new(0.0, 0.0, 6_356_752.314_245)),
            (-90.0, 0.0, 100.0, DVec3::new(0.0, 0.0, -6_356_852.314_245)),
            (
                45.0,
                0.0,
                0.0,
                DVec3::new(4_517_590.878_85, 0.0, 4_487_348.408_87),
            ),
        ];
        for (lat, lon, height, expected) in cases {
            let actual = Geodetic::new(lat, lon, height).to_ecef();
            assert!((actual - expected).length() < 1e-3, "{lat} {lon}: {actual}");
        }
    }

    #[test]
    fn round_trips_from_trench_to_deep_space() {
        for lat in (-90..=90).step_by(15) {
            for lon in (-180..180).step_by(30) {
                for height in [-10_900.0, 0.0, 8_849.0, 4.0e8, 1.0e12] {
                    let original = Geodetic::new(lat as f64, lon as f64, height);
                    let ecef = original.to_ecef();
                    let back = Geodetic::from_ecef(ecef);
                    let tolerance = 1e-6_f64.max(ecef.length() * 1e-14);
                    assert!((back.to_ecef() - ecef).length() < tolerance);
                    assert!((back.latitude_deg - original.latitude_deg).abs() < 1e-9);
                    assert!((back.height_m - height).abs() < tolerance);
                }
            }
        }
    }

    #[test]
    fn enu_frame_is_orthonormal_and_round_trips() {
        for (lat, lon) in [(-8.05, -34.9), (90.0, 0.0), (27.98, 86.92)] {
            let frame = Geodetic::new(lat, lon, 10.0).enu_frame();
            assert!((frame.east.cross(frame.north) - frame.up).length() < 1e-12);
            let local = DVec3::new(120.0, -45.0, 7.0);
            assert!((frame.from_ecef(frame.to_ecef(local)) - local).length() < 1e-6);
        }
        let recife = Geodetic::new(-8.05, -34.9, 0.0).enu_frame();
        let moved = Geodetic::from_ecef(recife.to_ecef(DVec3::new(0.0, 1000.0, 0.0)));
        assert!(moved.latitude_deg > -8.05);
    }

    #[test]
    fn wraps_longitude_at_antimeridian() {
        assert_eq!(wrap_longitude(181.0), -179.0);
        assert_eq!(wrap_longitude(-181.0), 179.0);
        assert_eq!(wrap_longitude(180.0), -180.0);
    }

    #[test]
    fn ray_hits_and_misses_ellipsoid() {
        let origin = DVec3::new(1.0e12, 0.0, 0.0);
        let (near, _) = intersect_ellipsoid(origin, -DVec3::X, 0.0).unwrap();
        assert!((near - (1.0e12 - SEMI_MAJOR_AXIS_M)).abs() < 1.0);
        assert!(intersect_ellipsoid(origin, DVec3::Y, 0.0).is_none());
        assert!(intersect_ellipsoid(origin, DVec3::X, 0.0).is_none());
    }
}
