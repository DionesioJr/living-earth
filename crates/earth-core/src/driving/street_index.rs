use std::collections::HashMap;

use glam::DVec2;

use super::road::Surface;
use crate::streets::StreetSurface;
use crate::vector_tiles::{Street, StreetClass};

const METRES_PER_DEGREE_NORTH: f64 = 110_574.0;
const METRES_PER_DEGREE_EAST: f64 = 111_320.0;
const CELL_M: f64 = 40.0;
const VERGE_M: f64 = 0.8;
const SPOT_SPACING_M: f64 = 4.0;
const USUAL_LANE_M: f64 = 3.2;
const LONGEST_PIECE_M: f64 = 20.0;

struct Way {
    name: Option<String>,
    surface: Surface,
    half_width_m: f64,
    lane_offset_m: f64,
    order: u8,
    is_bridge: bool,
    is_oneway: bool,
    is_drivable: bool,
}

struct Segment {
    start: DVec2,
    end: DVec2,
    way: usize,
}

#[derive(Debug)]
pub struct StreetHit<'a> {
    pub name: Option<&'a str>,
    pub surface: Surface,
    pub is_bridge: bool,
    pub draw_order: u8,
    pub ends: [[f64; 2]; 2],
    pub share: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub latitude: f64,
    pub longitude: f64,
    pub heading_deg: f64,
    pub distance_m: f64,
}

pub struct StreetIndex {
    latitude: f64,
    longitude: f64,
    ways: Vec<Way>,
    segments: Vec<Segment>,
    cells: HashMap<(i32, i32), Vec<usize>>,
}

fn surface_of(street: &Street) -> Surface {
    match StreetSurface::of(street.class, street.marks.surface.as_deref()) {
        StreetSurface::Sett | StreetSurface::Block => Surface::Setts,
        StreetSurface::Earth | StreetSurface::Gravel => Surface::Earth,
        StreetSurface::Asphalt | StreetSurface::Concrete | StreetSurface::Sidewalk => {
            Surface::Asphalt
        }
    }
}

fn is_drivable(class: StreetClass) -> bool {
    !matches!(
        class,
        StreetClass::Path | StreetClass::Cycleway | StreetClass::Pedestrian | StreetClass::Busway
    )
}

fn way_of(street: &Street) -> Way {
    let width = street.width_m();
    let lanes = street.lane_counts().map_or_else(
        || {
            let fitting = (width / USUAL_LANE_M).floor().max(1.0);
            if street.oneway {
                fitting
            } else {
                fitting.max(2.0)
            }
        },
        |(forward, backward)| f64::from(forward + backward),
    );
    Way {
        name: street.name.clone(),
        surface: surface_of(street),
        half_width_m: width / 2.0,
        lane_offset_m: (width / 2.0 - width / lanes / 2.0).max(0.0),
        order: street.class.draw_order(),
        is_bridge: street.bridge,
        is_oneway: street.oneway,
        is_drivable: is_drivable(street.class),
    }
}

fn cell(value: f64) -> i32 {
    (value / CELL_M).floor() as i32
}

fn closest(point: DVec2, segment: &Segment) -> DVec2 {
    let along = segment.end - segment.start;
    let share = (point - segment.start).dot(along) / along.length_squared().max(1.0e-9);
    segment.start + along * share.clamp(0.0, 1.0)
}

impl StreetIndex {
    pub fn new(latitude: f64, longitude: f64, streets: &[Street]) -> Self {
        let mut index = Self {
            latitude,
            longitude,
            ways: Vec::new(),
            segments: Vec::new(),
            cells: HashMap::new(),
        };
        for street in streets.iter().filter(|street| !street.tunnel) {
            let way = index.ways.len();
            let half_width = street.width_m() / 2.0 + VERGE_M;
            index.ways.push(way_of(street));
            for pair in street.points.windows(2) {
                let [start, end] =
                    [pair[0], pair[1]].map(|[longitude, latitude]| index.flat(latitude, longitude));
                let pieces = (start.distance(end) / LONGEST_PIECE_M).ceil().max(1.0) as usize;
                let at = |piece: usize| start.lerp(end, piece as f64 / pieces as f64);
                for piece in 0..pieces {
                    index.list(at(piece), at(piece + 1), half_width, way);
                }
            }
        }
        index
    }

    fn list(&mut self, start: DVec2, end: DVec2, half_width_m: f64, way: usize) {
        let low = start.min(end) - half_width_m;
        let high = start.max(end) + half_width_m;
        for column in cell(low.x)..=cell(high.x) {
            for row in cell(low.y)..=cell(high.y) {
                let listed = self.cells.entry((column, row)).or_default();
                listed.push(self.segments.len());
            }
        }
        self.segments.push(Segment { start, end, way });
    }

    fn geographic(&self, point: DVec2) -> [f64; 2] {
        [
            self.latitude + point.y / METRES_PER_DEGREE_NORTH,
            self.longitude + point.x / self.east_scale(),
        ]
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    fn east_scale(&self) -> f64 {
        METRES_PER_DEGREE_EAST * self.latitude.to_radians().cos()
    }

    fn flat(&self, latitude: f64, longitude: f64) -> DVec2 {
        DVec2::new(
            (longitude - self.longitude) * self.east_scale(),
            (latitude - self.latitude) * METRES_PER_DEGREE_NORTH,
        )
    }

    pub fn at(&self, latitude: f64, longitude: f64) -> Option<StreetHit<'_>> {
        let point = self.flat(latitude, longitude);
        self.cells
            .get(&(cell(point.x), cell(point.y)))?
            .iter()
            .filter_map(|index| {
                let segment = &self.segments[*index];
                let way = &self.ways[segment.way];
                let inside = way.half_width_m + VERGE_M - closest(point, segment).distance(point);
                (inside >= 0.0).then_some((segment, way, inside))
            })
            .max_by(|(_, a, a_inside), (_, b, b_inside)| {
                (a.order, a_inside)
                    .partial_cmp(&(b.order, b_inside))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(segment, way, _)| {
                let along = segment.end - segment.start;
                let share = (point - segment.start).dot(along) / along.length_squared().max(1.0e-9);
                StreetHit {
                    name: way.name.as_deref(),
                    surface: way.surface,
                    is_bridge: way.is_bridge,
                    draw_order: way.order,
                    ends: [segment.start, segment.end].map(|end| self.geographic(end)),
                    share: share.clamp(0.0, 1.0),
                }
            })
    }

    pub fn spots(
        &self,
        latitude: f64,
        longitude: f64,
        heading_deg: f64,
        reach_m: f64,
    ) -> Vec<Spot> {
        let point = self.flat(latitude, longitude);
        let facing = DVec2::new(
            heading_deg.to_radians().sin(),
            heading_deg.to_radians().cos(),
        );
        let mut spots = Vec::new();
        for segment in &self.segments {
            let way = &self.ways[segment.way];
            let Some(mut ahead) = (segment.end - segment.start).try_normalize() else {
                continue;
            };
            if !way.is_drivable || closest(point, segment).distance(point) > reach_m {
                continue;
            }
            if !way.is_oneway && ahead.dot(facing) < 0.0 {
                ahead = -ahead;
            }
            let right = DVec2::new(ahead.y, -ahead.x);
            let pieces = (segment.start.distance(segment.end) / SPOT_SPACING_M).ceil() as usize;
            let nearest = closest(point, segment);
            let samples = (0..=pieces)
                .map(|piece| {
                    segment
                        .start
                        .lerp(segment.end, piece as f64 / pieces as f64)
                })
                .chain([nearest]);
            for on_line in samples {
                let distance_m = on_line.distance(point);
                if distance_m > reach_m {
                    continue;
                }
                let [latitude, longitude] = self.geographic(on_line + right * way.lane_offset_m);
                spots.push(Spot {
                    latitude,
                    longitude,
                    heading_deg: ahead.x.atan2(ahead.y).to_degrees().rem_euclid(360.0),
                    distance_m,
                });
            }
        }
        spots.sort_by(|a, b| a.distance_m.total_cmp(&b.distance_m));
        spots
    }
}
