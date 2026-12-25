use earth_core::geodesy::{Geodetic, intersect_ellipsoid};
use earth_core::solar::Body;
use glam::DVec3;

use super::{Scene, Viewport, Zoom};
use crate::camera::{
    Camera, MAX_RANGE_M, MAX_TILT_DEG, MIN_CLEARANCE_M, MIN_EARTH_RANGE_M, Pose, VERTICAL_FOV, View,
};
use crate::walker::Walker;

const MIN_FLYING_TILT_DEG: f64 = 1.5;
const SOLVE_STEPS: usize = 16;
const SOLVED_M: f64 = 1.0e-4;
const MIN_ZOOM_DISTANCE_M: f64 = 5.0;
const MAX_FLYING_HEIGHT_M: f64 = 5.0e7;

impl Pose {
    pub fn ray(&self, pixel: (f64, f64), viewport: Viewport) -> DVec3 {
        let slope = (VERTICAL_FOV / 2.0).tan();
        let x = (pixel.0 / viewport.width * 2.0 - 1.0) * slope * viewport.width / viewport.height;
        let y = (1.0 - pixel.1 / viewport.height * 2.0) * slope;
        (self.forward + self.right * x + self.up * y).normalize()
    }
}

impl Camera {
    pub(super) fn point_under(
        &self,
        pixel: (f64, f64),
        height: f64,
        scene: &Scene,
    ) -> Option<Geodetic> {
        let pose = self.pose_in(scene);
        let direction = pose.ray(pixel, scene.viewport);
        let (near, far) = intersect_ellipsoid(pose.eye, direction, height)?;
        let distance = if near > 0.0 { near } else { far };
        Some(Geodetic::from_ecef(pose.eye + direction * distance))
    }

    pub(super) fn bring_under(
        &mut self,
        pixel: (f64, f64),
        anchor: Geodetic,
        limit: f64,
        scene: &Scene,
    ) {
        let start = self.placement();
        let Some(under) = self.point_under(pixel, anchor.height_m, scene) else {
            return;
        };
        let first = start.brought(under, anchor);
        let wanted = start.distance_to(first);
        if wanted > limit {
            self.place(start.toward(first, limit / wanted));
            return;
        }
        let target = anchor.to_ecef();
        let mut best = (under.to_ecef().distance(target), start);
        self.place(first);
        for _ in 0..SOLVE_STEPS {
            let Some(under) = self.point_under(pixel, anchor.height_m, scene) else {
                break;
            };
            let error = under.to_ecef().distance(target);
            if error < best.0 {
                best = (error, self.placement());
            }
            if error < SOLVED_M {
                break;
            }
            let next = self.placement().brought(under, anchor);
            self.place(next);
        }
        self.place(best.1);
    }

    fn set_eye_height(&mut self, height: f64) {
        match &mut self.walker {
            Some(walker) => walker.height = height.min(MAX_FLYING_HEIGHT_M),
            None => {
                self.view.range = self
                    .range_for_altitude(self.view, height)
                    .clamp(MIN_EARTH_RANGE_M, MAX_RANGE_M);
                self.target_range = self.view.range;
            }
        }
    }

    pub(super) fn zoom_by(&mut self, scale: f64, zoom: Zoom, scene: &Scene) {
        let pose = self.pose_in(scene);
        let eye = pose.geodetic;
        let surface = (scene.surface)(eye.latitude_deg, eye.longitude_deg);
        let was_above = eye.height_m >= surface + MIN_CLEARANCE_M - 1.0e-3;
        let height = match zoom.anchor {
            Some(anchor) => {
                let target = anchor.to_ecef();
                let distance = pose.eye.distance(target);
                let scale = scale.max((MIN_ZOOM_DISTANCE_M / distance).min(1.0));
                Geodetic::from_ecef(target + (pose.eye - target) * scale).height_m
            }
            None => surface + (eye.height_m - surface) * scale,
        };
        self.set_eye_height(height);
        if let Some(anchor) = zoom.anchor {
            self.bring_under(zoom.pixel, anchor, f64::INFINITY, scene);
        }
        let eye = self.pose_in(scene).geodetic;
        let lowest = (scene.surface)(eye.latitude_deg, eye.longitude_deg) + MIN_CLEARANCE_M;
        if was_above && eye.height_m < lowest {
            self.set_eye_height(lowest);
            if let Some(anchor) = zoom.anchor {
                self.bring_under(zoom.pixel, anchor, f64::INFINITY, scene);
            }
        }
    }

    pub(super) fn orbit_point(
        &mut self,
        point: Geodetic,
        right_degrees: f64,
        up_degrees: f64,
        scene: &Scene,
    ) {
        let pose = self.pose_in(scene);
        let frame = point.enu_frame();
        let offset = pose.eye - frame.origin;
        let range = offset.length();
        let back = offset / range;
        let tilt = back.dot(frame.up).clamp(-1.0, 1.0).acos().to_degrees();
        let ahead = if tilt < 1.0 { pose.up } else { -back };
        let heading = ahead
            .dot(frame.east)
            .atan2(ahead.dot(frame.north))
            .to_degrees();
        let lowest = if self.walker.is_some() {
            MIN_FLYING_TILT_DEG
        } else {
            0.0
        };
        let wanted = if up_degrees == 0.0 {
            tilt
        } else {
            (tilt + up_degrees).clamp(lowest, MAX_TILT_DEG.max(tilt))
        };
        let view = View {
            body: Body::Earth,
            latitude: point.latitude_deg,
            longitude: point.longitude_deg,
            heading: (heading + right_degrees).rem_euclid(360.0),
            tilt: wanted,
            range,
        };
        match &mut self.walker {
            Some(walker) => {
                let turned = Walker::from_pose(&view.pose_from(frame.origin));
                walker.latitude = turned.latitude;
                walker.longitude = turned.longitude;
                walker.height = turned.height;
                walker.heading = turned.heading;
                walker.pitch = turned.pitch;
            }
            None if view.tilt <= MAX_TILT_DEG => {
                self.view = view;
                self.ground = Some(point.height_m);
                self.target_range = range;
            }
            None => {}
        }
        self.earth_focus = self.focus();
    }
}
