use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use earth_core::lod::TileDetail;
use earth_core::mesh::GroundGrid;
use earth_core::tile::TileId;

use crate::layers::tiles::{GroundBuffer, TileMesh};
use crate::loader::{LoadedTile, TileContent};
use crate::renderer::Gpu;

const KEPT_GROUND_ROWS: usize = 96;

struct Request {
    gpu: Gpu,
    id: TileId,
    tile: LoadedTile,
    mesh: Box<TileContent>,
}

pub struct UploadedTile {
    pub id: TileId,
    pub mesh: TileMesh,
    pub detail: TileDetail,
    pub tile: LoadedTile,
}

pub struct Uploader {
    requests: Sender<Request>,
    finished: Receiver<UploadedTile>,
    in_flight: HashSet<TileId>,
}

impl Uploader {
    pub fn start() -> Self {
        let (requests, incoming) = channel::<Request>();
        let (outgoing, finished) = channel();
        thread::spawn(move || {
            let mut rows: HashMap<(u8, u32), GroundBuffer> = HashMap::new();
            for request in incoming {
                let row = (request.id.level, request.id.y);
                if rows.len() >= KEPT_GROUND_ROWS && !rows.contains_key(&row) {
                    rows.clear();
                }
                let ground = rows
                    .entry(row)
                    .or_insert_with(|| request.gpu.upload_ground(&GroundGrid::build(request.id)));
                let has_relief = request.tile.source_level.is_some();
                let (mesh, water, cover) = *request.mesh;
                let uploaded = UploadedTile {
                    id: request.id,
                    mesh: request.gpu.upload(
                        &mesh,
                        &water,
                        cover.as_ref(),
                        ground.clone(),
                        has_relief,
                    ),
                    detail: mesh.detail,
                    tile: request.tile,
                };
                if outgoing.send(uploaded).is_err() {
                    return;
                }
            }
        });
        Self {
            requests,
            finished,
            in_flight: HashSet::new(),
        }
    }

    pub fn upload(&mut self, gpu: &Gpu, id: TileId, tile: LoadedTile, mesh: Box<TileContent>) {
        let request = Request {
            gpu: gpu.clone(),
            id,
            tile,
            mesh,
        };
        if self.requests.send(request).is_ok() {
            self.in_flight.insert(id);
        }
    }

    pub fn next_finished(&mut self) -> Option<UploadedTile> {
        let uploaded = self.finished.try_recv().ok()?;
        self.in_flight.remove(&uploaded.id);
        Some(uploaded)
    }

    pub fn is_uploading(&self, id: TileId) -> bool {
        self.in_flight.contains(&id)
    }
}
