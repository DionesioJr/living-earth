use glam::DVec3;

use super::{Rect, STATUS_HEIGHT, STATUS_WIDTH, Viewer};
use crate::camera::{Pose, VERTICAL_FOV};
use crate::names::{NameStyle, NamedPoint};
use crate::renderer::{Anchor, Label};

const CREDITS_HEIGHT: f64 = 270.0;
const MOST_NAMES: usize = 60;
const SAME_NAME_PIXELS: f64 = 320.0;
const RAISED_BY_DISTANCE: f64 = 0.012;
const CHARACTER_WIDTH: f64 = 0.52;
const SPACING: f64 = 0.35;

impl Viewer {
    pub(super) fn name_labels(&self, pose: &Pose, (width, height): (f64, f64)) -> Vec<Label> {
        if !self.shows_names {
            return Vec::new();
        }
        let focal = height / (2.0 * (VERTICAL_FOV / 2.0).tan());
        let mut nearby: Vec<&NamedPoint> = self
            .streets
            .drawn()
            .flat_map(|block| &block.names)
            .filter(|point| point.style != NameStyle::Street || self.shows_streets)
            .filter(|point| point.is_visible_from(pose.eye))
            .collect();
        nearby.sort_by(|a, b| {
            a.priority.cmp(&b.priority).then_with(|| {
                let distance = |point: &NamedPoint| point.position.distance_squared(pose.eye);
                distance(a).total_cmp(&distance(b))
            })
        });
        let world = self
            .world_names
            .points()
            .iter()
            .chain(self.water.names())
            .filter(|point| point.is_visible_from(pose.eye));
        let mut candidates: Vec<&NamedPoint> = world.chain(nearby).collect();
        candidates.sort_by_key(|point| point.priority);

        let status = Rect {
            left: 0.0,
            top: 0.0,
            right: STATUS_WIDTH * self.text_scale,
            bottom: STATUS_HEIGHT * self.text_scale,
        };
        let credits = Rect {
            right: 800.0 * self.text_scale,
            top: height - CREDITS_HEIGHT * self.text_scale,
            bottom: height,
            ..status
        };
        let mut occupied = vec![status, credits];
        occupied.extend(self.targets.iter().filter_map(|target| target.label));
        let mut placed: Vec<(&str, f64, f64)> = Vec::new();
        let mut labels = Vec::new();
        for point in candidates {
            if labels.len() == MOST_NAMES {
                break;
            }
            let Some((x, y)) = project(self.label_position(point, pose), pose, focal) else {
                continue;
            };
            let (x, y) = (x + width / 2.0, height / 2.0 - y);
            let (size, color) = appearance(point);
            let size = size * self.text_scale;
            let half_width = point.text.chars().count() as f64 * size * CHARACTER_WIDTH / 2.0;
            let area = Rect {
                left: x - half_width - size * SPACING,
                top: y - size * (1.0 + SPACING),
                right: x + half_width + size * SPACING,
                bottom: y + size * SPACING,
            };
            let is_inside =
                area.left >= 0.0 && area.right <= width && area.top >= 0.0 && area.bottom <= height;
            let is_repeated = placed.iter().any(|(text, other_x, other_y)| {
                *text == point.text && (other_x - x).hypot(other_y - y) < SAME_NAME_PIXELS
            });
            if !is_inside || is_repeated || occupied.iter().any(|other| other.overlaps(&area)) {
                continue;
            }
            occupied.push(area);
            placed.push((&point.text, x, y));
            labels.push(Label {
                text: point.text.clone(),
                position: (x as f32, y as f32),
                size: size as f32,
                color,
                anchor: Anchor::BottomCenter,
            });
        }
        labels
    }

    fn label_position(&self, point: &NamedPoint, pose: &Pose) -> DVec3 {
        let ground = self
            .elevation(point.latitude, point.longitude)
            .unwrap_or(0.0)
            .max(0.0)
            * self.exaggeration;
        let raised = point.position.distance(pose.eye) * RAISED_BY_DISTANCE;
        point.position + point.up * (ground + raised)
    }
}

fn project(position: DVec3, pose: &Pose, focal: f64) -> Option<(f64, f64)> {
    let offset = position - pose.eye;
    let depth = offset.dot(pose.forward);
    (depth > 0.0).then(|| {
        (
            offset.dot(pose.right) / depth * focal,
            offset.dot(pose.up) / depth * focal,
        )
    })
}

fn appearance(point: &NamedPoint) -> (f64, [f32; 4]) {
    match point.style {
        NameStyle::Area => (18.0, [1.0, 0.93, 0.70, 1.0]),
        NameStyle::Water => (15.0, [0.62, 0.84, 1.0, 1.0]),
        NameStyle::City if point.priority <= 6 => (18.0, [1.0, 1.0, 1.0, 1.0]),
        NameStyle::City => (15.0, [1.0, 1.0, 1.0, 1.0]),
        NameStyle::Local => (14.0, [0.90, 0.96, 0.86, 1.0]),
        NameStyle::Street => (12.5, [0.98, 0.90, 0.62, 1.0]),
    }
}
