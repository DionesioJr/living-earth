use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use earth_core::geodesy::Geodetic;
use earth_core::ground_color::{ColorTile, GroundColorStore};
use earth_core::tile::TileId;
use glam::{DVec3, Vec4};

pub const RINGS: usize = 3;
pub const SLOTS_PER_SIDE: u32 = 4;
const SEEN_BELOW_M: f64 = 6_000.0;
const DEGREE_M: f64 = 111_320.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RingWindow {
    pub rings: [Vec4; RINGS],
    pub east: Vec4,
    pub north: Vec4,
    pub loaded: [u32; 4],
}

pub struct RingTile {
    pub ring: usize,
    pub slot: (u32, u32),
    pub content: ColorTile,
}

pub struct GroundFrame {
    pub window: RingWindow,
    pub tiles: Vec<RingTile>,
    pub detail: Option<PathBuf>,
}

type Answer = (usize, TileId, Result<Option<ColorTile>, String>);

struct Slot {
    tile: TileId,
    is_loaded: bool,
}

pub struct GroundRings {
    fine_level: Option<u8>,
    detail: Option<PathBuf>,
    requests: Sender<(usize, TileId)>,
    answers: Receiver<Answer>,
    slots: HashMap<(usize, u32, u32), Slot>,
    waiting: usize,
    pub problem: Option<String>,
}

impl GroundRings {
    pub fn start(store: Arc<GroundColorStore>) -> Self {
        let (requests, incoming) = channel::<(usize, TileId)>();
        let (outgoing, answers) = channel();
        let fine_level = store.finest_level();
        let detail = store.detail_textures();
        thread::spawn(move || {
            for (ring, tile) in incoming {
                let found = store.tile(tile).map_err(|error| error.to_string());
                if outgoing.send((ring, tile, found)).is_err() {
                    return;
                }
            }
        });
        Self {
            fine_level,
            detail,
            requests,
            answers,
            slots: HashMap::new(),
            waiting: 0,
            problem: None,
        }
    }

    pub fn is_loading(&self) -> bool {
        self.waiting > 0
    }

    pub fn frame(&mut self, eye: Geodetic) -> GroundFrame {
        let mut window = RingWindow::default();
        let mut tiles = Vec::new();
        let detail = self.detail.take();
        let Some(fine_level) = self.fine_level else {
            return GroundFrame {
                window,
                tiles,
                detail,
            };
        };
        let degrees = 180.0 / f64::from(TileId::rows(fine_level));
        let width_m = degrees * DEGREE_M * eye.latitude_deg.to_radians().cos().max(0.01);
        let height_m = degrees * DEGREE_M;
        let up = eye.up();
        let east = DVec3::Z.cross(up).normalize_or(DVec3::Y);
        let north = up.cross(east);
        window.east = (east / width_m).as_vec3().extend(width_m as f32);
        window.north = (north / height_m).as_vec3().extend(height_m as f32);
        let across = (eye.longitude_deg + 180.0) / degrees;
        let down = (90.0 - eye.latitude_deg) / degrees;
        for ring in 0..RINGS {
            let scale = f64::from(1_u32 << ring);
            let (x, y) = (across / scale, down / scale);
            let half = f64::from(SLOTS_PER_SIDE / 2);
            let (first_x, first_y) = ((x - half).round(), (y - half).round());
            let wrap = |value: f64| value.rem_euclid(f64::from(SLOTS_PER_SIDE)) as f32;
            window.rings[ring] =
                Vec4::new(wrap(x), wrap(y), (first_x - x) as f32, (first_y - y) as f32);
            if eye.height_m < SEEN_BELOW_M {
                let level = fine_level - ring as u8;
                self.want(ring, level, first_x as i64, first_y as i64);
            }
        }
        while let Ok((ring, tile, found)) = self.answers.try_recv() {
            self.waiting -= 1;
            let slot = (tile.x % SLOTS_PER_SIDE, tile.y % SLOTS_PER_SIDE);
            let Some(kept) = self.slots.get_mut(&(ring, slot.0, slot.1)) else {
                continue;
            };
            if kept.tile != tile {
                continue;
            }
            match found {
                Ok(Some(content)) => {
                    kept.is_loaded = true;
                    tiles.push(RingTile {
                        ring,
                        slot,
                        content,
                    });
                }
                Ok(None) => {}
                Err(problem) => self.problem = Some(problem),
            }
        }
        for ((ring, across, down), slot) in &self.slots {
            if slot.is_loaded && eye.height_m < SEEN_BELOW_M {
                window.loaded[*ring] |= 1 << (down * SLOTS_PER_SIDE + across);
            }
        }
        GroundFrame {
            window,
            tiles,
            detail,
        }
    }

    fn want(&mut self, ring: usize, level: u8, first_x: i64, first_y: i64) {
        let columns = i64::from(TileId::columns(level));
        let rows = i64::from(TileId::rows(level));
        for down in 0..i64::from(SLOTS_PER_SIDE) {
            for across in 0..i64::from(SLOTS_PER_SIDE) {
                let y = first_y + down;
                if !(0..rows).contains(&y) {
                    continue;
                }
                let x = (first_x + across).rem_euclid(columns);
                let tile = TileId::new(level, x as u32, y as u32);
                let key = (ring, tile.x % SLOTS_PER_SIDE, tile.y % SLOTS_PER_SIDE);
                if self.slots.get(&key).is_some_and(|slot| slot.tile == tile) {
                    continue;
                }
                self.slots.insert(
                    key,
                    Slot {
                        tile,
                        is_loaded: false,
                    },
                );
                if self.requests.send((ring, tile)).is_ok() {
                    self.waiting += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_surrounds_the_eye_and_slots_wrap() {
        let mut rings = GroundRings::start(Arc::new(GroundColorStore::default()));
        rings.fine_level = Some(14);
        let eye = Geodetic::new(-8.12, -34.9, 100.0);
        let frame = rings.frame(eye);
        for ring in frame.window.rings {
            assert!((0.0..4.0).contains(&ring.x) && (0.0..4.0).contains(&ring.y));
            assert!((-2.5..=-1.5).contains(&ring.z) && (-2.5..=-1.5).contains(&ring.w));
        }
        assert_eq!(rings.slots.len(), 48);
        assert!(rings.is_loading());
    }

    #[test]
    fn hides_the_rings_when_seen_from_high_above() {
        let mut rings = GroundRings::start(Arc::new(GroundColorStore::default()));
        rings.fine_level = Some(14);
        rings.slots.insert(
            (0, 0, 0),
            Slot {
                tile: TileId::new(14, 0, 0),
                is_loaded: true,
            },
        );
        let high = rings.frame(Geodetic::new(-8.12, -34.9, 2.0 * SEEN_BELOW_M));
        assert_eq!(high.window.loaded, [0; 4]);
    }
}
