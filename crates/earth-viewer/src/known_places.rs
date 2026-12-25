use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use earth_core::data_file::DataError;
use earth_core::geodesy::Geodetic;
use earth_core::landmarks::{Landmark, LandmarkKind, Landmarks};

use crate::names::{NameStyle, NamedPoint};

const CELL_DEGREES: f64 = 0.02;
const CELLS_AROUND: i32 = 3;
const PROMINENT: u8 = 70;
const FAMOUS: u8 = 90;
const FAMOUS_HEAD_START: u32 = 25;
const HIGHEST_EYE_M: f64 = 8_000.0;

type Cell = (i32, i32);

pub struct KnownPlaces {
    cells: HashMap<Cell, Vec<NamedPoint>>,
    attributions: Vec<String>,
    incoming: Receiver<Result<Landmarks, DataError>>,
    is_loading: bool,
    pub problem: Option<String>,
}

pub fn regions_folder(regions: &Path) -> PathBuf {
    std::env::var_os("EARTH_LANDMARKS").map_or_else(
        || regions.to_path_buf(),
        |data| PathBuf::from(data).join("regions"),
    )
}

impl KnownPlaces {
    pub fn start(regions: PathBuf) -> Self {
        let (sender, incoming) = channel();
        thread::spawn(move || sender.send(Landmarks::load(&regions)));
        Self {
            cells: HashMap::new(),
            attributions: Vec::new(),
            incoming,
            is_loading: true,
            problem: None,
        }
    }

    pub fn receive(&mut self) {
        if !self.is_loading {
            return;
        }
        match self.incoming.try_recv() {
            Ok(Ok(landmarks)) => {
                for place in &landmarks.places {
                    self.cells
                        .entry(cell(place.latitude, place.longitude))
                        .or_default()
                        .push(named_point(place));
                }
                self.attributions = landmarks.attributions;
            }
            Ok(Err(error)) => self.problem = Some(error.to_string()),
            Err(TryRecvError::Disconnected) => {
                self.problem = Some("A leitura dos lugares conhecidos parou".to_owned());
            }
            Err(TryRecvError::Empty) => return,
        }
        self.is_loading = false;
    }

    pub fn is_loading(&self) -> bool {
        self.is_loading
    }

    pub fn attributions(&self) -> &[String] {
        &self.attributions
    }

    pub fn near(&self, eye: Geodetic) -> impl Iterator<Item = &NamedPoint> {
        let (row, column) = cell(eye.latitude_deg, eye.longitude_deg);
        let around = -CELLS_AROUND..=CELLS_AROUND;
        let is_low = eye.height_m < HIGHEST_EYE_M;
        around
            .clone()
            .flat_map(move |north| around.clone().map(move |east| (row + north, column + east)))
            .filter(move |_| is_low)
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
    }
}

fn cell(latitude: f64, longitude: f64) -> Cell {
    (
        (latitude / CELL_DEGREES).floor() as i32,
        (longitude / CELL_DEGREES).floor() as i32,
    )
}

fn named_point(place: &Landmark) -> NamedPoint {
    let is_prominent = place.prominence >= PROMINENT;
    let head_start = if place.prominence >= FAMOUS {
        FAMOUS_HEAD_START
    } else {
        0
    };
    let (priority, reach_m, prominent_reach_m) = match place.kind {
        LandmarkKind::Sight => (112, 3_000.0, 6_000.0),
        LandmarkKind::Hospital => (125, 2_800.0, 4_000.0),
        LandmarkKind::Shopping => (137, 2_800.0, 4_000.0),
        LandmarkKind::School => (150, 1_100.0, 2_200.0),
        LandmarkKind::Square => (162, 1_300.0, 2_500.0),
        LandmarkKind::Church => (174, 1_100.0, 2_200.0),
        LandmarkKind::Restaurant => (310, 450.0, 700.0),
        LandmarkKind::Hotel => (322, 450.0, 700.0),
        LandmarkKind::Shop => (334, 450.0, 700.0),
    };
    NamedPoint::new(
        &place.name,
        [place.longitude, place.latitude],
        priority - head_start + u32::from(100_u8.saturating_sub(place.prominence) / 10),
        if is_prominent {
            prominent_reach_m
        } else {
            reach_m
        },
        NameStyle::Landmark(place.kind),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(kind: LandmarkKind, prominence: u8) -> NamedPoint {
        named_point(&Landmark {
            name: "Lugar".to_owned(),
            area: "Recife".to_owned(),
            kind,
            prominence,
            latitude: -8.06,
            longitude: -34.87,
        })
    }

    #[test]
    fn sights_come_first_and_from_farther_than_shops() {
        let sight = place(LandmarkKind::Sight, 90);
        let hospital = place(LandmarkKind::Hospital, 90);
        let shop = place(LandmarkKind::Shop, 90);
        assert!(sight.priority < hospital.priority && hospital.priority < shop.priority);
        let high = Geodetic::new(-8.06, -34.87, 1_500.0).to_ecef();
        assert!(sight.is_visible_from(high));
        assert!(!shop.is_visible_from(high));
        assert!(shop.is_visible_from(Geodetic::new(-8.06, -34.87, 300.0).to_ecef()));
    }
}
