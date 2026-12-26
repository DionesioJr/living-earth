mod cockpit;
mod digits;
mod model;
mod road;
mod scene;
mod shapes;
mod streets;
mod water;

#[cfg(test)]
mod tests;

use earth_core::driving::Car;
use earth_core::geodesy::Geodetic;
use glam::DVec3;

pub use road::{Streetscape, surface_height};
pub use scene::SceneInput;
pub use streets::NearStreets;
pub use water::WaterMap;

use crate::camera::{CameraMode, Pose};
use crate::layers::PipelineFactory;
use crate::layers::car::CarLayer;
use crate::renderer::Gpu;

pub const EYE_LOCAL: DVec3 = DVec3::new(-0.37, -0.34, 1.25);
const SEAT_PITCH_DEG: f64 = -9.5;
const CHASE_M: f64 = 6.8;
const CHASE_ELEVATION_DEG: f64 = 13.0;
const CHASE_TARGET_M: f64 = 1.1;
const CHASE_LOOKS_ABOVE_M: f64 = 0.3;
const CHASE_RADIUS_M: f64 = 0.25;
const CHASE_RESPONSE: f64 = 5.0;
const RETURN_AFTER_S: f64 = 1.2;
const RETURN_RESPONSE: f64 = 2.0;
const MOVING_M_S: f64 = 0.8;
const MOST_SEAT_YAW_DEG: f64 = 160.0;
const MOST_LOOK_PITCH_DEG: f64 = 45.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CarView {
    #[default]
    Seat,
    Behind,
}

#[derive(Clone, Copy, Debug)]
pub struct Arrival {
    pub latitude: f64,
    pub longitude: f64,
    pub heading_deg: f64,
    pub from: CameraMode,
    pub frames: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Driving {
    pub latitude: f64,
    pub longitude: f64,
    pub car: Car,
    pub chase_heading: f64,
    pub chase_eye: Option<Geodetic>,
}

#[derive(Clone, Copy, Debug)]
pub enum Stage {
    Arriving(Arrival),
    Driving(Driving),
}

#[derive(Clone, Copy, Debug)]
pub struct Ride {
    pub stage: Stage,
    pub view: CarView,
    look_yaw_deg: f64,
    look_pitch_deg: f64,
    still_look_s: f64,
}

pub fn layer(factory: &PipelineFactory, gpu: &Gpu) -> CarLayer {
    let (shell, hood) = model::body();
    let meshes = [
        shell,
        hood,
        cockpit::interior(),
        cockpit::steering_wheel(),
        model::wheel(),
    ];
    CarLayer::new(
        factory,
        gpu,
        meshes.each_ref().map(|mesh| mesh.vertices.as_slice()),
    )
}

pub fn scene(driving: &Driving, input: &SceneInput) -> crate::layers::car::CarScene {
    scene::scene(driving, input)
}

pub struct Basis {
    pub origin: DVec3,
    pub right: DVec3,
    pub ahead: DVec3,
    pub up: DVec3,
}

impl Basis {
    pub fn new(at: Geodetic, heading: f64, pitch: f64, roll: f64) -> Self {
        let frame = at.enu_frame();
        let level = frame.north * heading.cos() + frame.east * heading.sin();
        let beside = level.cross(frame.up);
        let ahead = level * pitch.cos() + frame.up * pitch.sin();
        let above = frame.up * pitch.cos() - level * pitch.sin();
        Self {
            origin: frame.origin,
            right: beside * roll.cos() - above * roll.sin(),
            ahead,
            up: above * roll.cos() + beside * roll.sin(),
        }
    }

    pub fn point(&self, local: DVec3) -> DVec3 {
        self.origin + self.direction(local)
    }

    pub fn direction(&self, local: DVec3) -> DVec3 {
        self.right * local.x + self.ahead * local.y + self.up * local.z
    }
}

impl Driving {
    pub fn place(&self) -> Geodetic {
        Geodetic::new(self.latitude, self.longitude, self.car.height)
    }

    pub fn body(&self) -> Basis {
        Basis::new(
            self.place(),
            self.car.heading,
            self.car.body_pitch(),
            self.car.body_roll(),
        )
    }
}

impl Ride {
    pub fn arriving(arrival: Arrival, view: CarView) -> Self {
        Self {
            stage: Stage::Arriving(arrival),
            view,
            look_yaw_deg: 0.0,
            look_pitch_deg: 0.0,
            still_look_s: 0.0,
        }
    }

    pub fn driving(&self) -> Option<&Driving> {
        match &self.stage {
            Stage::Driving(driving) => Some(driving),
            Stage::Arriving(_) => None,
        }
    }

    pub fn switch_view(&mut self) {
        self.view = match self.view {
            CarView::Seat => CarView::Behind,
            CarView::Behind => CarView::Seat,
        };
        (self.look_yaw_deg, self.look_pitch_deg) = (0.0, 0.0);
    }

    pub fn look(&mut self, right_degrees: f64, up_degrees: f64) {
        let yaw = self.look_yaw_deg + right_degrees;
        self.look_yaw_deg = match self.view {
            CarView::Seat => yaw.clamp(-MOST_SEAT_YAW_DEG, MOST_SEAT_YAW_DEG),
            CarView::Behind => earth_core::geodesy::wrap_longitude(yaw),
        };
        self.look_pitch_deg =
            (self.look_pitch_deg + up_degrees).clamp(-MOST_LOOK_PITCH_DEG, MOST_LOOK_PITCH_DEG);
        self.still_look_s = 0.0;
    }

    pub fn ease(&mut self, seconds: f64) {
        self.still_look_s += seconds;
        let Stage::Driving(driving) = &mut self.stage else {
            return;
        };
        let turn = earth_core::geodesy::wrap_longitude(
            (driving.car.heading - driving.chase_heading).to_degrees(),
        );
        let share = 1.0 - (-CHASE_RESPONSE * seconds).exp();
        driving.chase_heading += turn.to_radians() * share;
        if self.still_look_s > RETURN_AFTER_S && driving.car.speed.abs() > MOVING_M_S {
            let kept = (-RETURN_RESPONSE * seconds).exp();
            self.look_yaw_deg *= kept;
            self.look_pitch_deg *= kept;
        }
    }

    pub fn chase_target(driving: &Driving) -> Geodetic {
        let mut target = driving.place();
        target.height_m += CHASE_TARGET_M;
        target
    }

    pub fn chase_offset(&self, driving: &Driving) -> DVec3 {
        let azimuth = driving.chase_heading + self.look_yaw_deg.to_radians();
        let elevation = (CHASE_ELEVATION_DEG - self.look_pitch_deg)
            .clamp(1.0, 60.0)
            .to_radians();
        DVec3::new(
            -azimuth.sin() * elevation.cos(),
            -azimuth.cos() * elevation.cos(),
            elevation.sin(),
        ) * CHASE_M
    }

    pub fn chase_radius_m() -> f64 {
        CHASE_RADIUS_M
    }

    pub fn pose(&self) -> Option<Pose> {
        let driving = self.driving()?;
        Some(match self.view {
            CarView::Seat => self.seat_pose(driving),
            CarView::Behind => self.chase_pose(driving),
        })
    }

    fn seat_pose(&self, driving: &Driving) -> Pose {
        let body = driving.body();
        let yaw = self.look_yaw_deg.to_radians();
        let pitch = (SEAT_PITCH_DEG + self.look_pitch_deg).to_radians();
        let level = body.ahead * yaw.cos() + body.right * yaw.sin();
        let forward = level * pitch.cos() + body.up * pitch.sin();
        let up = body.up * pitch.cos() - level * pitch.sin();
        let eye = body.point(EYE_LOCAL);
        Pose {
            eye,
            forward,
            right: forward.cross(up),
            up,
            geodetic: Geodetic::from_ecef(eye),
        }
    }

    fn chase_pose(&self, driving: &Driving) -> Pose {
        let target = Self::chase_target(driving).enu_frame();
        let offset = self.chase_offset(driving);
        let free =
            target.origin + target.east * offset.x + target.north * offset.y + target.up * offset.z;
        let eye = driving.chase_eye.map_or(free, Geodetic::to_ecef);
        let aim = target.origin + target.up * CHASE_LOOKS_ABOVE_M;
        let forward = (aim - eye).normalize_or(driving.body().ahead);
        let right = forward.cross(target.up).normalize_or(driving.body().right);
        Pose {
            eye,
            forward,
            right,
            up: right.cross(forward),
            geodetic: Geodetic::from_ecef(eye),
        }
    }
}
