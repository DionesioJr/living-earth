use earth_core::geodesy::{Geodetic, wrap_longitude};
use glam::{DMat3, DVec3};

use super::{LOW_ORBIT_TOP_M, View};

const STILL_AMONG_STARS_ABOVE_M: f64 = 6.0e6;

#[derive(Clone, Copy)]
pub struct Pose {
    pub eye: DVec3,
    pub forward: DVec3,
    pub right: DVec3,
    pub up: DVec3,
    pub geodetic: Geodetic,
}

impl Pose {
    pub fn turned_west(self, degrees: f64) -> Self {
        let turn = westward_turn(degrees);
        let longitude = wrap_longitude(self.geodetic.longitude_deg - degrees);
        Self {
            eye: turn * self.eye,
            forward: turn * self.forward,
            right: turn * self.right,
            up: turn * self.up,
            geodetic: Geodetic {
                longitude_deg: longitude,
                ..self.geodetic
            },
        }
    }
}

pub fn stillness_among_stars(altitude_m: f64) -> f64 {
    let t = ((altitude_m - LOW_ORBIT_TOP_M) / (STILL_AMONG_STARS_ABOVE_M - LOW_ORBIT_TOP_M))
        .clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn westward_turn(degrees: f64) -> DMat3 {
    DMat3::from_rotation_z(-degrees.to_radians())
}

impl View {
    pub(super) fn up(self) -> DVec3 {
        Geodetic::new(self.latitude, self.longitude, 0.0).up()
    }

    pub(super) fn pose_from(self, origin: DVec3) -> Pose {
        let frame = Geodetic::new(self.latitude, self.longitude, 0.0).enu_frame();
        let (sin_heading, cos_heading) = self.heading.to_radians().sin_cos();
        let (sin_tilt, cos_tilt) = self.tilt.to_radians().sin_cos();
        let ahead = frame.north * cos_heading + frame.east * sin_heading;
        let back = frame.up * cos_tilt - ahead * sin_tilt;
        let up = ahead * cos_tilt + frame.up * sin_tilt;
        let eye = origin + back * self.range;
        Pose {
            eye,
            forward: -back,
            right: up.cross(back),
            up,
            geodetic: Geodetic::from_ecef(eye),
        }
    }
}
