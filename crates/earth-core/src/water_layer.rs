use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use crate::data_file::DataError;
use crate::geodesy::SEMI_MAJOR_AXIS_M;
use crate::tile::{TILE_CELLS, TileBounds, TileId};
use crate::vector_tiles::{LongitudeLatitude, RiverMetadata, RiverStore, RiverTile};
use crate::water::{WaterClass, WaterMask, WaterStore};

pub const WATER_TEXELS: usize = 512;

pub const SEA_UNKNOWN: u8 = 191;
const SEA_OCEAN: u8 = 255;
const SEA_ENCLOSED: u8 = 128;
const SEA_LAND: u8 = 0;

const FIRST_DETAILED_LEVEL: u8 = 8;
const FIRST_FINE_WORLD_LEVEL: u8 = 5;
const SUB_ROWS: usize = 4;
const RIVER_WIDTH_M: f64 = 12.0;
const CANAL_WIDTH_M: f64 = 6.0;
const STREAM_WIDTH_M: f64 = 3.0;
const HIDDEN_BELOW_TEXELS: f64 = 0.25;
const NARROWEST_TEXELS: f64 = 1.1;
const FAINTEST_LINE: f64 = 0.75;
const MAIN_WORLD_RANK: u32 = 3;
const MAIN_WORLD_TEXELS: f64 = 1.8;

#[derive(Debug, PartialEq)]
pub struct WaterImage {
    pub size: usize,
    pub mips: Vec<Vec<u8>>,
}

impl WaterImage {
    pub fn uniform(inland: u8, sea: u8) -> Self {
        Self {
            size: 1,
            mips: vec![vec![inland, sea]],
        }
    }

    pub fn has_inland_water(&self) -> bool {
        self.mips[0].iter().step_by(2).any(|inland| *inland > 0)
    }

    fn from_channels(inland: &[f32], sea: &[u8]) -> Self {
        let is_uniform = sea.iter().all(|value| *value == sea[0]);
        if is_uniform && inland.iter().all(|value| *value <= 0.0) {
            return Self::uniform(0, sea[0]);
        }
        let base: Vec<u8> = inland
            .iter()
            .zip(sea)
            .flat_map(|(inland, sea)| [(inland.clamp(0.0, 1.0) * 255.0).round() as u8, *sea])
            .collect();
        let mut mips = vec![base];
        let mut size = WATER_TEXELS;
        while size > 1 {
            let finer = &mips[mips.len() - 1];
            let half = size / 2;
            let coarser = (0..half * half * 2)
                .map(|index| {
                    let (texel, channel) = (index / 2, index % 2);
                    let (column, row) = (texel % half * 2, texel / half * 2);
                    let at = |right: usize, down: usize| {
                        u32::from(finer[((row + down) * size + column + right) * 2 + channel])
                    };
                    ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8
                })
                .collect();
            mips.push(coarser);
            size = half;
        }
        Self {
            size: WATER_TEXELS,
            mips,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    west: f64,
    south: f64,
    east: f64,
    north: f64,
}

impl Area {
    fn of(points: &[LongitudeLatitude]) -> Self {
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

    fn of_tile(tile: TileBounds) -> Self {
        Self {
            west: tile.west,
            south: tile.south(),
            east: tile.east(),
            north: tile.north,
        }
    }

    fn touches(&self, other: &Area) -> bool {
        self.west < other.east
            && other.west < self.east
            && self.south < other.north
            && other.south < self.north
    }

    fn contains(&self, latitude: f64, longitude: f64) -> bool {
        (self.west..=self.east).contains(&longitude)
            && (self.south..=self.north).contains(&latitude)
    }

    fn widened(self, margin: f64) -> Self {
        Self {
            west: self.west - margin,
            south: self.south - margin,
            east: self.east + margin,
            north: self.north + margin,
        }
    }
}

struct Features {
    content: RiverTile,
    lines: Vec<Area>,
    areas: Vec<Area>,
}

struct Layer {
    index: usize,
    level: u8,
    bounds: Option<Area>,
    features: OnceLock<Result<Features, String>>,
}

pub struct WaterAtlas {
    rivers: RiverStore,
    masks: WaterStore,
    layers: Vec<Layer>,
    credits: Vec<(Option<Area>, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WaterName {
    pub name: String,
    pub point: LongitudeLatitude,
    pub rank: u32,
    pub length_m: f64,
    pub is_regional: bool,
}

const METRES_PER_DEGREE: f64 = 111_000.0;
const WORLD_NAME_LEVEL: u8 = 3;
const REGION_NAME_CELL_DEGREES: f64 = 0.03;
const WORLD_NAME_CELL_DEGREES: f64 = 8.0;
const SHORTEST_NAMED_M: f64 = 400.0;

fn length_m(points: &[LongitudeLatitude]) -> f64 {
    points
        .windows(2)
        .map(|pair| {
            let shrink = pair[0][1].to_radians().cos();
            ((pair[1][0] - pair[0][0]) * shrink).hypot(pair[1][1] - pair[0][1]) * METRES_PER_DEGREE
        })
        .sum()
}

pub struct Painted {
    pub image: WaterImage,
    pub problem: Option<DataError>,
}

struct Canvas {
    bounds: TileBounds,
    texel_m: f64,
    inland: Vec<f32>,
    surfaces: Vec<f32>,
}

impl WaterAtlas {
    pub fn open(rivers: &Path, masks: &Path, regions: &Path) -> Result<Self, DataError> {
        let rivers = RiverStore::open(rivers, regions)?;
        let masks = WaterStore::open(masks, regions)?;
        let area = |metadata: &RiverMetadata| {
            metadata.bounds.map(|[west, south, east, north]| Area {
                west,
                south,
                east,
                north,
            })
        };
        let layers = rivers
            .metadata()
            .enumerate()
            .flat_map(|(index, metadata)| {
                let bounds = area(metadata);
                metadata.levels.iter().map(move |level| Layer {
                    index,
                    level: *level,
                    bounds,
                    features: OnceLock::new(),
                })
            })
            .collect();
        let credits = rivers
            .metadata()
            .map(|metadata| (area(metadata), metadata.attribution.clone()))
            .chain(
                masks
                    .metadata()
                    .map(|metadata| (None, metadata.attribution.clone())),
            )
            .collect();
        Ok(Self {
            rivers,
            masks,
            layers,
            credits,
        })
    }

    pub fn empty() -> Result<Self, DataError> {
        let nowhere = Path::new("");
        Self::open(nowhere, nowhere, nowhere)
    }

    pub fn credits(&self, latitude: f64, longitude: f64) -> Vec<&str> {
        let mut found: Vec<&str> = self
            .credits
            .iter()
            .filter(|(area, _)| area.is_none_or(|area| area.contains(latitude, longitude)))
            .map(|(_, text)| text.as_str())
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    pub fn names(&self) -> Vec<WaterName> {
        let mut found: HashMap<(String, i64, i64), WaterName> = HashMap::new();
        for layer in &self.layers {
            let is_regional = layer.bounds.is_some();
            if !is_regional && layer.level != WORLD_NAME_LEVEL {
                continue;
            }
            let Ok(features) = self.features(layer) else {
                continue;
            };
            let lines = features
                .content
                .rivers
                .iter()
                .filter(|river| !is_regional || river.class == "river")
                .filter_map(|river| {
                    let middle = *river.points.get(river.points.len() / 2)?;
                    Some((
                        river.name.as_ref()?,
                        middle,
                        river.rank,
                        length_m(&river.points),
                    ))
                });
            let areas = features.content.areas.iter().filter_map(|area| {
                let ring = area.rings.first()?;
                let bounds = Area::of(ring);
                let centre = [
                    (bounds.west + bounds.east) / 2.0,
                    (bounds.south + bounds.north) / 2.0,
                ];
                let rank = u32::from(!is_regional) * MAIN_WORLD_RANK;
                Some((area.name.as_ref()?, centre, rank, length_m(ring) / 2.0))
            });
            let cell = if is_regional {
                REGION_NAME_CELL_DEGREES
            } else {
                WORLD_NAME_CELL_DEGREES
            };
            for (name, point, rank, length_m) in lines.chain(areas) {
                if is_regional && length_m < SHORTEST_NAMED_M {
                    continue;
                }
                let key = (
                    name.clone(),
                    (point[0] / cell).floor() as i64,
                    (point[1] / cell).floor() as i64,
                );
                let entry = found.entry(key).or_insert_with(|| WaterName {
                    name: name.clone(),
                    point,
                    rank,
                    length_m: 0.0,
                    is_regional,
                });
                if length_m > entry.length_m {
                    (entry.point, entry.length_m) = (point, length_m);
                }
            }
        }
        let mut names: Vec<WaterName> = found.into_values().collect();
        names.sort_by(|a, b| {
            a.rank
                .cmp(&b.rank)
                .then_with(|| b.length_m.total_cmp(&a.length_m))
                .then_with(|| a.name.cmp(&b.name))
        });
        names
    }

    pub fn paint(&self, tile: TileId) -> Painted {
        let bounds = tile.bounds();
        let mut problem = None;
        let mask = self.masks.load(tile).unwrap_or_else(|error| {
            problem = Some(error);
            None
        });
        let mut canvas = Canvas::new(bounds);
        let level = if tile.level < FIRST_FINE_WORLD_LEVEL {
            3
        } else {
            6
        };
        let tile_area = Area::of_tile(bounds);
        for layer in &self.layers {
            if layer.bounds.is_none() && layer.level == level {
                self.draw_layer(&mut canvas, layer, &mut problem);
            }
        }
        if tile.level >= FIRST_DETAILED_LEVEL {
            for layer in &self.layers {
                if let Some(area) = layer.bounds.filter(|area| area.touches(&tile_area)) {
                    canvas.clear(area);
                    self.draw_layer(&mut canvas, layer, &mut problem);
                }
            }
        }
        let mask = mask.as_ref().map(|loaded| &loaded.mask);
        if let Some(image) = canvas.uniform_image(mask) {
            return Painted { image, problem };
        }
        let sea = canvas.merge_mask(mask);
        Painted {
            image: WaterImage::from_channels(&canvas.inland, &sea),
            problem,
        }
    }

    fn features<'a>(&self, layer: &'a Layer) -> &'a Result<Features, String> {
        layer.features.get_or_init(|| {
            let content = self
                .rivers
                .load_everything(layer.index, layer.level)
                .map_err(|error| error.to_string())?;
            Ok(Features {
                lines: content
                    .rivers
                    .iter()
                    .map(|river| Area::of(&river.points))
                    .collect(),
                areas: content
                    .areas
                    .iter()
                    .map(|area| Area::of(area.rings.first().map_or(&[], Vec::as_slice)))
                    .collect(),
                content,
            })
        })
    }

    fn draw_layer(&self, canvas: &mut Canvas, layer: &Layer, problem: &mut Option<DataError>) {
        let features = match self.features(layer) {
            Ok(features) => features,
            Err(detail) => {
                problem.get_or_insert_with(|| DataError::InvalidContent {
                    path: "rivers".into(),
                    detail: detail.clone(),
                });
                return;
            }
        };
        let tile = Area::of_tile(canvas.bounds);
        let margin = canvas.bounds.size / WATER_TEXELS as f64 * MAIN_WORLD_TEXELS;
        let near = tile.widened(margin);
        for (area, bounds) in features.content.areas.iter().zip(&features.areas) {
            if bounds.touches(&tile) {
                canvas.fill(&area.rings);
            }
        }
        canvas.settle_surfaces();
        let is_world = layer.bounds.is_none();
        for (river, bounds) in features.content.rivers.iter().zip(&features.lines) {
            if !bounds.widened(margin).touches(&near) || river.class == "lake_centerline" {
                continue;
            }
            let (width_texels, strength) = if is_world {
                let width = if river.rank <= MAIN_WORLD_RANK {
                    MAIN_WORLD_TEXELS
                } else {
                    NARROWEST_TEXELS
                };
                (width, 1.0)
            } else {
                let (width_m, is_minor) = match river.class.as_str() {
                    "river" => (RIVER_WIDTH_M, false),
                    "canal" => (CANAL_WIDTH_M, true),
                    _ => (STREAM_WIDTH_M, true),
                };
                let texels = width_m / canvas.texel_m;
                if is_minor && texels < HIDDEN_BELOW_TEXELS {
                    continue;
                }
                (
                    texels.max(NARROWEST_TEXELS),
                    texels.clamp(FAINTEST_LINE, 1.0),
                )
            };
            canvas.stroke(&river.points, width_texels, strength as f32);
        }
    }
}

impl Canvas {
    fn new(bounds: TileBounds) -> Self {
        let middle = bounds.latitude(0.5).to_radians().cos().max(0.05);
        let north_south = bounds.size.to_radians() * SEMI_MAJOR_AXIS_M / WATER_TEXELS as f64;
        Self {
            bounds,
            texel_m: north_south * middle.sqrt(),
            inland: vec![0.0; WATER_TEXELS * WATER_TEXELS],
            surfaces: vec![0.0; WATER_TEXELS * WATER_TEXELS],
        }
    }

    fn texel(&self, [longitude, latitude]: LongitudeLatitude) -> (f64, f64) {
        let scale = WATER_TEXELS as f64 / self.bounds.size;
        (
            (longitude - self.bounds.west) * scale,
            (self.bounds.north - latitude) * scale,
        )
    }

    fn clear(&mut self, area: Area) {
        let (left, top) = self.texel([area.west, area.north]);
        let (right, bottom) = self.texel([area.east, area.south]);
        let span = |start: f64, end: f64| {
            let clamp = |value: f64| value.round().clamp(0.0, WATER_TEXELS as f64) as usize;
            clamp(start)..clamp(end)
        };
        for row in span(top, bottom) {
            for column in span(left, right) {
                self.inland[row * WATER_TEXELS + column] = 0.0;
            }
        }
    }

    fn fill(&mut self, rings: &[Vec<LongitudeLatitude>]) {
        let lines = WATER_TEXELS * SUB_ROWS;
        let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); lines];
        for ring in rings {
            for pair in ring.windows(2) {
                let (start, end) = (self.texel(pair[0]), self.texel(pair[1]));
                let (high, low) = if start.1 <= end.1 {
                    (start, end)
                } else {
                    (end, start)
                };
                let line_of =
                    |y: f64| (y * SUB_ROWS as f64 - 0.5).ceil().clamp(0.0, lines as f64) as usize;
                let first = line_of(high.1);
                for (line, found) in (first..).zip(&mut crossings[first..line_of(low.1)]) {
                    let y = (line as f64 + 0.5) / SUB_ROWS as f64;
                    let along = (y - high.1) / (low.1 - high.1);
                    found.push(high.0 + (low.0 - high.0) * along);
                }
            }
        }
        for (line, found) in crossings.iter_mut().enumerate() {
            found.sort_by(f64::total_cmp);
            let row = line / SUB_ROWS * WATER_TEXELS;
            for span in found.as_chunks::<2>().0 {
                let start = span[0].clamp(0.0, WATER_TEXELS as f64);
                let end = span[1].clamp(0.0, WATER_TEXELS as f64);
                for column in start as usize..(end.ceil() as usize) {
                    let covered = end.min(column as f64 + 1.0) - start.max(column as f64);
                    self.surfaces[row + column] += (covered / SUB_ROWS as f64) as f32;
                }
            }
        }
    }

    fn settle_surfaces(&mut self) {
        for (inland, surface) in self.inland.iter_mut().zip(&mut self.surfaces) {
            *inland = inland.max(surface.min(1.0));
            *surface = 0.0;
        }
    }

    fn stroke(&mut self, points: &[LongitudeLatitude], width_texels: f64, strength: f32) {
        let reach = width_texels / 2.0 + 0.5;
        let limit = WATER_TEXELS as f64;
        for pair in points.windows(2) {
            let (start, end) = (self.texel(pair[0]), self.texel(pair[1]));
            let (dx, dy) = (end.0 - start.0, end.1 - start.1);
            let length_squared = (dx * dx + dy * dy).max(1e-12);
            let span = |a: f64, b: f64| {
                let low = (a.min(b) - reach).clamp(0.0, limit) as usize;
                let high = (a.max(b) + reach).ceil().clamp(0.0, limit) as usize;
                low..high
            };
            let columns = span(start.0, end.0);
            for row in span(start.1, end.1) {
                for column in columns.clone() {
                    let (x, y) = (column as f64 + 0.5 - start.0, row as f64 + 0.5 - start.1);
                    let along = ((x * dx + y * dy) / length_squared).clamp(0.0, 1.0);
                    let distance = (x - along * dx).hypot(y - along * dy);
                    let covered = (reach - distance).clamp(0.0, 1.0) as f32 * strength;
                    let texel = &mut self.inland[row * WATER_TEXELS + column];
                    *texel = texel.max(covered);
                }
            }
        }
    }

    fn uniform_image(&self, mask: Option<&WaterMask>) -> Option<WaterImage> {
        let sea = match mask {
            None => SEA_UNKNOWN,
            Some(mask) => {
                let first = *mask.classes().first()?;
                if mask.classes().iter().any(|class| *class != first) {
                    return None;
                }
                match first {
                    WaterClass::Ocean => SEA_OCEAN,
                    WaterClass::Unknown => SEA_ENCLOSED,
                    WaterClass::Land => SEA_LAND,
                    WaterClass::River | WaterClass::Lake => return None,
                }
            }
        };
        let is_dry = self.inland.iter().all(|value| *value <= 0.0);
        is_dry.then(|| WaterImage::uniform(0, sea))
    }

    fn merge_mask(&mut self, mask: Option<&WaterMask>) -> Vec<u8> {
        let Some(mask) = mask else {
            return vec![SEA_UNKNOWN; WATER_TEXELS * WATER_TEXELS];
        };
        let mut sea = Vec::with_capacity(WATER_TEXELS * WATER_TEXELS);
        for (index, inland) in self.inland.iter_mut().enumerate() {
            let position =
                |texel: usize| (texel as f64 + 0.5) / WATER_TEXELS as f64 * TILE_CELLS as f64;
            let (column, row) = (
                position(index % WATER_TEXELS),
                position(index / WATER_TEXELS),
            );
            let (left, top) = (column as usize, row as usize);
            let (u, v) = (column - left as f64, row - top as f64);
            let (mut wet, mut salt) = (0.0, 0.0);
            for (right, down, weight) in [
                (0, 0, (1.0 - u) * (1.0 - v)),
                (1, 0, u * (1.0 - v)),
                (0, 1, (1.0 - u) * v),
                (1, 1, u * v),
            ] {
                let (inland_share, sea_value) = match mask.at(left + right, top + down) {
                    WaterClass::River | WaterClass::Lake => (1.0, SEA_LAND),
                    WaterClass::Ocean => (0.0, SEA_OCEAN),
                    WaterClass::Unknown => (0.0, SEA_ENCLOSED),
                    WaterClass::Land => (0.0, SEA_LAND),
                };
                wet += inland_share * weight;
                salt += f64::from(sea_value) * weight;
            }
            *inland = inland.max(wet as f32);
            sea.push(salt.round() as u8);
        }
        sea
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};

    fn inland_at(image: &WaterImage, tile: TileId, latitude: f64, longitude: f64) -> u8 {
        if image.size == 1 {
            return image.mips[0][0];
        }
        let (column, row) = tile.bounds().fractions(latitude, longitude);
        let texel = |fraction: f64| ((fraction * image.size as f64) as usize).min(image.size - 1);
        image.mips[0][(texel(row) * image.size + texel(column)) * 2]
    }

    fn atlas(folder: &Folder) -> WaterAtlas {
        WaterAtlas::open(
            &folder.0.join("rivers"),
            &folder.0.join("water"),
            &folder.0.join("regions"),
        )
        .unwrap()
    }

    #[test]
    fn paints_areas_with_holes_and_thin_lines_over_the_tile() {
        let folder = Folder::new();
        let tile = TileId::containing(12, -8.05, -34.9);
        let bounds = tile.bounds();
        let point = |column: f64, row: f64| {
            format!("[{},{}]", bounds.longitude(column), bounds.latitude(row))
        };
        let square = |from: f64, to: f64| {
            let corners = [(from, from), (to, from), (to, to), (from, to), (from, from)];
            corners.map(|(column, row)| point(column, row)).join(",")
        };
        let content = format!(
            r#"{{"rivers":[{{"id":1,"name":null,"class":"river","rank":1,"points":[{},{}]}}],"areas":[{{"id":2,"name":null,"class":"lake","rings":[[{}],[{}]]}}]}}"#,
            point(0.0, 0.9),
            point(1.0, 0.9),
            square(0.1, 0.5),
            square(0.2, 0.3),
        );
        folder.write(
            "regions/recife/rivers/metadata.json",
            br#"{"source":"s","attribution":"a","license":"l","levels":[14],"encoding":"zlib-json","bounds":[-35.4,-8.6,-34.7,-7.5]}"#,
        );
        let fine = TileId::containing(14, bounds.latitude(0.5), bounds.longitude(0.5));
        folder.write(
            &format!("regions/recife/rivers/14/{}/{}.bin", fine.x, fine.y),
            &deflate(content.as_bytes()),
        );
        let painted = atlas(&folder).paint(tile);
        assert!(painted.problem.is_none());
        let at = |column, row| {
            inland_at(
                &painted.image,
                tile,
                bounds.latitude(row),
                bounds.longitude(column),
            )
        };
        assert_eq!(at(0.4, 0.4), 255);
        assert_eq!(at(0.25, 0.25), 0);
        assert_eq!(at(0.7, 0.4), 0);
        assert!(at(0.7, 0.9) > 100);
        assert_eq!(painted.image.mips.len(), 10);
    }

    #[test]
    fn without_data_the_tile_is_uniform_and_unknown() {
        let folder = Folder::new();
        let painted = atlas(&folder).paint(TileId::new(3, 1, 1));
        assert_eq!(painted.image, WaterImage::uniform(0, SEA_UNKNOWN));
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_recife_rivers_are_painted_whatever_the_tide() {
        let data = real_data();
        let atlas = WaterAtlas::open(
            &data.join("rivers"),
            &data.join("water"),
            &data.join("regions"),
        )
        .unwrap();
        let tile = TileId::containing(12, -8.06, -34.875);
        let painted = atlas.paint(tile);
        assert!(painted.problem.is_none());
        assert!(inland_at(&painted.image, tile, -8.06, -34.875) > 200);
        let inland = TileId::containing(12, -8.0566, -34.959);
        let painted = atlas.paint(inland);
        assert_eq!(inland_at(&painted.image, inland, -8.0566, -34.959), 0);
    }
}
