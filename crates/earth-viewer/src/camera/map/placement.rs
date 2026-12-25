use earth_core::geodesy::{Geodetic, wrap_longitude};
use earth_core::solar::Body;
use glam::{DQuat, DVec3};

const POLAR_LATITUDE_DEG: f64 = 80.0;

#[derive(Clone, Copy)]
pub(super) struct Placement {
    pub(super) latitude: f64,
    pub(super) longitude: f64,
    pub(super) heading: f64,
}

impl Placement {
    pub(super) fn up(self) -> DVec3 {
        Geodetic::new(self.latitude, self.longitude, 0.0).up()
    }

    fn ahead(self) -> DVec3 {
        let frame = Geodetic::new(self.latitude, self.longitude, 0.0).enu_frame();
        let (sin, cos) = self.heading.to_radians().sin_cos();
        frame.north * cos + frame.east * sin
    }

    fn is_polar(self) -> bool {
        self.latitude.abs() > POLAR_LATITUDE_DEG
    }

    fn rotated(self, turn: DQuat, keeps_heading: bool) -> Self {
        let to = Geodetic::from_direction(turn * self.up());
        let heading = if keeps_heading {
            self.heading
        } else {
            let frame = to.enu_frame();
            let ahead = turn * self.ahead();
            ahead
                .dot(frame.east)
                .atan2(ahead.dot(frame.north))
                .to_degrees()
                .rem_euclid(360.0)
        };
        Self {
            latitude: to.latitude_deg,
            longitude: to.longitude_deg,
            heading,
        }
    }

    pub(super) fn travelled(self, right_m: f64, forward_m: f64) -> Self {
        let up = self.up();
        let ahead = self.ahead();
        let direction = ahead * forward_m + ahead.cross(up) * right_m;
        let angle = direction.length() / Body::Earth.mean_radius_m();
        let Some(axis) = up.cross(direction).try_normalize() else {
            return self;
        };
        self.rotated(DQuat::from_axis_angle(axis, angle), !self.is_polar())
    }

    pub(super) fn brought(self, from: Geodetic, to: Geodetic) -> Self {
        let is_polar = self.is_polar()
            || from.latitude_deg.abs() > POLAR_LATITUDE_DEG
            || to.latitude_deg.abs() > POLAR_LATITUDE_DEG;
        if !is_polar {
            return Self {
                latitude: self.latitude + to.latitude_deg - from.latitude_deg,
                longitude: wrap_longitude(self.longitude + to.longitude_deg - from.longitude_deg),
                ..self
            };
        }
        let (from, to) = (from.up(), to.up());
        let cross = from.cross(to);
        match cross.try_normalize() {
            Some(axis) => {
                let angle = cross.length().atan2(from.dot(to));
                self.rotated(DQuat::from_axis_angle(axis, angle), false)
            }
            None => self,
        }
    }

    pub(super) fn distance_to(self, other: Self) -> f64 {
        self.up().angle_between(other.up()) * Body::Earth.mean_radius_m()
    }

    pub(super) fn toward(self, other: Self, fraction: f64) -> Self {
        Self {
            latitude: self.latitude + (other.latitude - self.latitude) * fraction,
            longitude: wrap_longitude(
                self.longitude + wrap_longitude(other.longitude - self.longitude) * fraction,
            ),
            heading: (self.heading + wrap_longitude(other.heading - self.heading) * fraction)
                .rem_euclid(360.0),
        }
    }
}
