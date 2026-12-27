use earth_core::landmarks::LandmarkKind;
use glam::DVec3;

use super::{Rect, Viewer, icons};
use crate::camera::{Pose, VERTICAL_FOV};
use crate::names::{NameStyle, NamedPoint};
use crate::renderer::{Anchor, Label, Panel};
use crate::settings::Names;

const CREDITS_HEIGHT: f64 = 270.0;
const MOST_NAMES: usize = 60;
const MOST_KNOWN_PLACES: usize = 28;
const KNOWN_PLACE_SPACING: f64 = 0.6;
const FOOTER_WIDTH: f64 = 900.0;
const FOOTER_HEIGHT: f64 = 90.0;
const SAME_NAME_PIXELS: f64 = 320.0;
const RAISED_BY_DISTANCE: f64 = 0.012;
const CHARACTER_WIDTH: f64 = 0.52;
const SPACING: f64 = 0.35;

impl Viewer {
    pub(super) fn name_labels(
        &self,
        pose: &Pose,
        (width, height): (f64, f64),
        panels: &mut Vec<Panel>,
    ) -> Vec<Label> {
        let names = self.settings.current.names;
        if names == Names::Off {
            return Vec::new();
        }
        let focal = height / (2.0 * (VERTICAL_FOV / 2.0).tan());
        let mut nearby: Vec<&NamedPoint> = self
            .streets
            .drawn()
            .flat_map(|block| &block.names)
            .chain(self.world_roads.names())
            .filter(|point| point.style != NameStyle::Street || self.shows_streets)
            .chain(self.known_places.near(pose.geodetic))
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
            .chain(self.world_names.local())
            .chain(self.water.names())
            .filter(|point| point.is_visible_from(pose.eye));
        let mut candidates: Vec<&NamedPoint> = world.chain(nearby).collect();
        candidates.sort_by_key(|point| point.priority);
        if names == Names::Main {
            candidates.retain(|point| !matches!(point.style, NameStyle::Street | NameStyle::Local));
        }

        let status = self.status_area();
        let credits = Rect {
            left: 0.0,
            right: 800.0 * self.text_scale,
            top: height - CREDITS_HEIGHT * self.text_scale,
            bottom: height,
        };
        let footer = Rect {
            left: width - FOOTER_WIDTH * self.text_scale,
            right: width,
            top: height - FOOTER_HEIGHT * self.text_scale,
            bottom: height,
        };
        let mut occupied = vec![status, footer, self.buttons_area(width)];
        if self.shows_credits {
            occupied.push(credits);
        }
        occupied.extend(self.targets.iter().filter_map(|target| target.label));
        let mut placed: Vec<(&str, f64, f64)> = Vec::new();
        let mut labels = Vec::new();
        let mut known_places = 0;
        for point in candidates {
            if labels.len() == MOST_NAMES {
                break;
            }
            let kind = match point.style {
                NameStyle::Landmark(kind) => Some(kind),
                _ => None,
            };
            let is_out_of_sight = || {
                project(point.position, pose, focal)
                    .is_none_or(|(x, y)| x.abs() > width || y.abs() > height)
            };
            if kind.is_some() && (known_places == MOST_KNOWN_PLACES || is_out_of_sight()) {
                continue;
            }
            let Some((x, y)) = project(self.label_position(point, pose), pose, focal) else {
                continue;
            };
            let (x, y) = (x + width / 2.0, height / 2.0 - y);
            let (size, color) = appearance(point);
            let size = size * self.text_scale;
            let text_width = point.text.chars().count() as f64 * size * CHARACTER_WIDTH;
            let badge = (size * icons::SIDE_PER_TEXT_SIZE).round();
            let (area, position, anchor) = if kind.is_some() {
                let margin = size * KNOWN_PLACE_SPACING;
                let text_left = x + badge / 2.0 + size * SPACING;
                let area = Rect {
                    left: x - badge / 2.0 - margin,
                    top: y - badge / 2.0 - margin,
                    right: text_left + text_width + margin,
                    bottom: y + badge / 2.0 + margin,
                };
                (area, (text_left, y - size * 0.62), Anchor::TopLeft)
            } else {
                let area = Rect {
                    left: x - text_width / 2.0 - size * SPACING,
                    top: y - size * (1.0 + SPACING),
                    right: x + text_width / 2.0 + size * SPACING,
                    bottom: y + size * SPACING,
                };
                (area, (x, y), Anchor::BottomCenter)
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
            if let Some(kind) = kind {
                known_places += 1;
                panels.extend(icons::badge(kind, (x, y), badge));
            }
            labels.push(Label {
                text: point.text.clone(),
                position: (position.0 as f32, position.1 as f32),
                size: size as f32,
                color,
                anchor,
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
        NameStyle::Landmark(LandmarkKind::Sight) => (14.0, [1.0, 0.96, 0.82, 1.0]),
        NameStyle::Landmark(_) => (13.0, [0.97, 0.98, 1.0, 1.0]),
    }
}
