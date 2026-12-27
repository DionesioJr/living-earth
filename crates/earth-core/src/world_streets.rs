use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::data_file::{DataError, inflate, parse_metadata, read_optional};
use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, Street, StreetClass, StreetMarks};

const UNITS_PER_DEGREE: f64 = 100_000.0;
const LARGEST_CELL_BYTES: usize = 64 << 20;
const MAGIC: &[u8; 4] = b"RDS1";
const ENTRY_BYTES: usize = 10;
const LINK: u8 = 1;
const BRIDGE: u8 = 2;
const TUNNEL: u8 = 4;
const ONEWAY: u8 = 8;
const SURFACE_SHIFT: u8 = 4;

pub const NEAR_LEVEL: u8 = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineLayer {
    Mid,
    Far,
}

impl LineLayer {
    pub fn level(self) -> u8 {
        match self {
            Self::Mid => 8,
            Self::Far => 3,
        }
    }

    fn file_level(self) -> u8 {
        match self {
            Self::Mid => 4,
            Self::Far => 1,
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Self::Mid => "mid",
            Self::Far => "far",
        }
    }

    fn step_units(self) -> i64 {
        match self {
            Self::Mid => 100,
            Self::Far => 1_000,
        }
    }
}

const NEAR_FILE_LEVEL: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadEdge {
    pub rank: u8,
    pub ends: [LongitudeLatitude; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FurnitureKind {
    Signal,
    Crossing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Furniture {
    pub kind: FurnitureKind,
    pub point: LongitudeLatitude,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WorldStreetMetadata {
    pub source: String,
    pub attribution: String,
    pub license: String,
    pub encoding: String,
}

#[derive(Debug)]
pub struct WorldStreetStore {
    folder: PathBuf,
    pub metadata: WorldStreetMetadata,
}

impl WorldStreetStore {
    pub fn open(folder: &Path) -> Result<Option<Self>, DataError> {
        let path = folder.join("metadata.json");
        let Some(bytes) = read_optional(&path)? else {
            return Ok(None);
        };
        let metadata = parse_metadata(&path, &bytes, |metadata: &WorldStreetMetadata| {
            (metadata.encoding != "zlib-binary")
                .then(|| format!("codificação desconhecida: {}", metadata.encoding))
        })?;
        Ok(Some(Self {
            folder: folder.to_path_buf(),
            metadata,
        }))
    }

    pub fn roads(&self, tile: TileId) -> Result<Vec<Street>, DataError> {
        let mut streets = Vec::new();
        for group in ["near", "local", "minor"] {
            let Some((path, raw)) = self.cell(group, NEAR_FILE_LEVEL, tile)? else {
                continue;
            };
            decode_roads(&raw, tile, &mut streets)
                .ok_or_else(|| invalid(path, "registro de rua incompleto"))?;
        }
        Ok(streets)
    }

    pub fn lines(&self, layer: LineLayer, tile: TileId) -> Result<Vec<RoadEdge>, DataError> {
        let Some((path, raw)) = self.cell(layer.folder(), layer.file_level(), tile)? else {
            return Ok(Vec::new());
        };
        decode_edges(&raw, tile, layer.step_units())
            .ok_or_else(|| invalid(path, "registro de linha incompleto"))
    }

    pub fn furniture(&self, tile: TileId) -> Result<Vec<Furniture>, DataError> {
        let Some((path, raw)) = self.cell("furniture", NEAR_FILE_LEVEL, tile)? else {
            return Ok(Vec::new());
        };
        decode_furniture(&raw, tile)
            .ok_or_else(|| invalid(path, "registro de mobiliário incompleto"))
    }

    fn cell(
        &self,
        group: &str,
        file_level: u8,
        tile: TileId,
    ) -> Result<Option<(PathBuf, Vec<u8>)>, DataError> {
        let shift = tile.level - file_level;
        let mask = (1 << shift) - 1;
        let cell = (tile.x & mask) | (tile.y & mask) << shift;
        let path = self
            .folder
            .join(group)
            .join((tile.x >> shift).to_string())
            .join(format!("{}.bin", tile.y >> shift));
        let failure = |error: std::io::Error| DataError::Read {
            path: path.clone(),
            detail: error.to_string(),
        };
        let mut file = match File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(failure(error)),
        };
        let mut head = [0; 6];
        file.read_exact(&mut head).map_err(failure)?;
        if &head[..4] != MAGIC {
            return Err(invalid(path, "formato desconhecido"));
        }
        let count = usize::from(u16::from_le_bytes([head[4], head[5]]));
        let mut index = vec![0; count * ENTRY_BYTES];
        file.read_exact(&mut index).map_err(failure)?;
        let found = index
            .as_chunks::<ENTRY_BYTES>()
            .0
            .iter()
            .find(|entry| u32::from(u16::from_le_bytes([entry[0], entry[1]])) == cell);
        let Some(entry) = found else {
            return Ok(None);
        };
        let word = |at: usize| u32::from_le_bytes(std::array::from_fn(|byte| entry[at + byte]));
        let mut packed = vec![0; word(6) as usize];
        file.seek(SeekFrom::Start(u64::from(word(2))))
            .map_err(failure)?;
        file.read_exact(&mut packed).map_err(failure)?;
        match inflate(&packed, LARGEST_CELL_BYTES) {
            Ok(raw) => Ok(Some((path, raw))),
            Err(detail) => Err(DataError::InvalidContent { path, detail }),
        }
    }
}

fn invalid(path: PathBuf, detail: &str) -> DataError {
    DataError::InvalidContent {
        path,
        detail: detail.to_owned(),
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.bytes.split_first()?;
        self.bytes = rest;
        Some(*first)
    }

    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.bytes.split_at_checked(length)?;
        self.bytes = rest;
        Some(taken)
    }

    fn number(&mut self) -> Option<u64> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            value |= u64::from(byte & 127) << shift;
            if byte < 128 {
                return Some(value);
            }
        }
        None
    }

    fn signed(&mut self) -> Option<i64> {
        let value = self.number()?;
        Some((value >> 1) as i64 ^ -((value & 1) as i64))
    }
}

fn cell_origin(tile: TileId) -> [i64; 2] {
    let size = tile.bounds().size;
    [
        ((-180.0 + f64::from(tile.x) * size) * UNITS_PER_DEGREE).round_ties_even() as i64,
        ((90.0 - f64::from(tile.y) * size) * UNITS_PER_DEGREE).round_ties_even() as i64,
    ]
}

fn degrees([x, y]: [i64; 2]) -> LongitudeLatitude {
    [x as f64 / UNITS_PER_DEGREE, y as f64 / UNITS_PER_DEGREE]
}

fn class_of(rank: u8, attributes: u8) -> StreetClass {
    let is_link = attributes & LINK != 0;
    match (rank, is_link) {
        (0, false) => StreetClass::Motorway,
        (0, true) => StreetClass::MotorwayLink,
        (1, false) => StreetClass::Trunk,
        (1, true) => StreetClass::TrunkLink,
        (2, false) => StreetClass::Primary,
        (2, true) => StreetClass::PrimaryLink,
        (3, false) => StreetClass::Secondary,
        (3, true) => StreetClass::SecondaryLink,
        (4, false) => StreetClass::Tertiary,
        (4, true) => StreetClass::TertiaryLink,
        (5, _) => StreetClass::Unclassified,
        (6, _) => StreetClass::Residential,
        (7, _) => StreetClass::LivingStreet,
        (8, _) => StreetClass::Service,
        (9, _) => StreetClass::Track,
        (10 | 11 | 14 | 15, _) => StreetClass::Path,
        (12, _) => StreetClass::Cycleway,
        (13, _) => StreetClass::Pedestrian,
        _ => StreetClass::Road,
    }
}

fn surface_of(rank: u8, attributes: u8) -> Option<String> {
    let name = match (attributes >> SURFACE_SHIFT, rank) {
        (1, _) | (0, 10 | 14) => "paved",
        (2, _) => "unpaved",
        (3, _) => "gravel",
        (4, _) => "dirt",
        (5, _) => "paving_stones",
        _ => return None,
    };
    Some(name.to_owned())
}

fn decode_roads(raw: &[u8], tile: TileId, streets: &mut Vec<Street>) -> Option<()> {
    let origin = cell_origin(tile);
    let mut reader = Reader { bytes: raw };
    while !reader.bytes.is_empty() {
        let rank = reader.byte()?;
        let attributes = reader.byte()?;
        let length = usize::from(reader.byte()?);
        let name = String::from_utf8_lossy(reader.take(length)?).into_owned();
        let count = usize::try_from(reader.number()?).ok()?;
        let mut at = origin;
        let mut points = Vec::with_capacity(count.min(reader.bytes.len()));
        for _ in 0..count {
            at = [at[0] + reader.signed()?, at[1] + reader.signed()?];
            points.push(degrees(at));
        }
        let bridge = attributes & BRIDGE != 0;
        let tunnel = attributes & TUNNEL != 0;
        streets.push(Street {
            id: 0,
            name: (!name.is_empty()).then_some(name),
            class: class_of(rank, attributes),
            bridge,
            tunnel,
            oneway: attributes & ONEWAY != 0,
            layer: i32::from(bridge) - i32::from(tunnel),
            source_width_m: None,
            points,
            marks: StreetMarks {
                surface: surface_of(rank, attributes),
                ..Default::default()
            },
            axis: Vec::new(),
            before: None,
            after: None,
        });
    }
    Some(())
}

fn decode_edges(raw: &[u8], tile: TileId, step: i64) -> Option<Vec<RoadEdge>> {
    let origin = cell_origin(tile).map(|value| value.div_euclid(step));
    let mut reader = Reader { bytes: raw };
    let mut edges = Vec::new();
    while !reader.bytes.is_empty() {
        let rank = reader.byte()?;
        let count = usize::try_from(reader.number()?).ok()?;
        if count > reader.bytes.len() {
            return None;
        }
        let mut columns = [const { Vec::new() }; 4];
        for column in &mut columns {
            *column = (0..count)
                .map(|_| reader.signed())
                .collect::<Option<Vec<i64>>>()?;
        }
        let [x, y, dx, dy] = columns;
        let mut across = 0;
        for index in 0..count {
            across += x[index];
            let start = [origin[0] + across, origin[1] + y[index]];
            let end = [start[0] + dx[index], start[1] + dy[index]];
            edges.push(RoadEdge {
                rank,
                ends: [start, end].map(|[x, y]| degrees([x * step, y * step])),
            });
        }
    }
    Some(edges)
}

fn decode_furniture(raw: &[u8], tile: TileId) -> Option<Vec<Furniture>> {
    let origin = cell_origin(tile);
    let mut reader = Reader { bytes: raw };
    let mut found = Vec::new();
    while !reader.bytes.is_empty() {
        let kind = match reader.byte()? {
            0 => FurnitureKind::Signal,
            1 => FurnitureKind::Crossing,
            _ => return None,
        };
        let point = degrees([origin[0] + reader.signed()?, origin[1] + reader.signed()?]);
        found.push(Furniture { kind, point });
    }
    Some(found)
}

pub fn is_inside(bounds: &[[f64; 4]], [longitude, latitude]: LongitudeLatitude) -> bool {
    bounds.iter().any(|[west, south, east, north]| {
        (*west..=*east).contains(&longitude) && (*south..=*north).contains(&latitude)
    })
}

pub fn outside_of(streets: Vec<Street>, bounds: &[[f64; 4]]) -> Vec<Street> {
    let mut kept = Vec::with_capacity(streets.len());
    for street in streets {
        if !street.points.iter().any(|point| is_inside(bounds, *point)) {
            kept.push(street);
            continue;
        }
        let runs = street.points.split(|point| is_inside(bounds, *point));
        for points in runs.filter(|run| run.len() > 1) {
            kept.push(Street {
                points: points.to_vec(),
                ..street.clone()
            });
        }
    }
    kept
}

#[cfg(test)]
mod tests;
