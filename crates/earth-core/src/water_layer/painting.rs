use super::area::Area;
use super::atlas::{Features, TiledLayer};
use super::canvas::Canvas;
use super::mouths::Mouths;
use super::{MAIN_WORLD_RANK, WATER_TEXELS, WaterAtlas, WaterImage};
use crate::data_file::DataError;
use crate::tile::TileId;

const FIRST_DETAILED_LEVEL: u8 = 8;
const FIRST_FINE_WORLD_LEVEL: u8 = 5;
const RIVER_WIDTH_M: f64 = 12.0;
const CANAL_WIDTH_M: f64 = 6.0;
const STREAM_WIDTH_M: f64 = 3.0;
const HIDDEN_BELOW_TEXELS: f64 = 0.25;
const NARROWEST_TEXELS: f64 = 1.1;
const FAINTEST_LINE: f64 = 0.75;
const MAIN_WORLD_TEXELS: f64 = 1.8;
const WORLD_CANAL_WIDTH_M: f64 = 8.0;
const WORLD_WIDTHS_M: [(u32, f64); 3] = [(3, 60.0), (5, 40.0), (7, 20.0)];
const NARROWEST_WORLD_WIDTH_M: f64 = 10.0;
const LOWEST_RANK_BY_LEVEL: [(u8, u32); 2] = [(7, 7), (8, 9)];

#[derive(Clone, Copy)]
enum Source {
    Coarse,
    Detailed,
    Region,
}

pub struct Painted {
    pub image: WaterImage,
    pub problem: Option<DataError>,
}

impl WaterAtlas {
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
        let detailed: Vec<&TiledLayer> = self
            .tiled
            .iter()
            .filter(|layer| tile.level >= layer.level)
            .collect();
        if detailed.is_empty() {
            for layer in &self.layers {
                if layer.bounds.is_none() && layer.level == level {
                    self.draw(
                        &mut canvas,
                        self.features(layer),
                        Source::Coarse,
                        tile,
                        &mut problem,
                    );
                }
            }
        }
        for layer in detailed {
            let shift = tile.level - layer.level;
            let holder = TileId::new(layer.level, tile.x >> shift, tile.y >> shift);
            match self.tile_features(layer, holder) {
                Ok(features) => {
                    self.draw_features(&mut canvas, &features, Source::Detailed, tile.level)
                }
                Err(error) => {
                    problem.get_or_insert(error);
                }
            }
        }
        if tile.level >= FIRST_DETAILED_LEVEL {
            for layer in &self.layers {
                if let Some(area) = layer.bounds.filter(|area| area.touches(&tile_area)) {
                    canvas.clear(area);
                    self.draw(
                        &mut canvas,
                        self.features(layer),
                        Source::Region,
                        tile,
                        &mut problem,
                    );
                }
            }
        }
        let mask = mask.as_ref().map(|loaded| &loaded.mask);
        let mouths = mask.and_then(|mask| {
            Mouths::find(&self.masks, tile, mask).unwrap_or_else(|error| {
                problem = Some(error);
                None
            })
        });
        if mouths.is_none()
            && let Some(image) = canvas.uniform_image(mask)
        {
            return Painted { image, problem };
        }
        let sea = canvas.merge_mask(mask, mouths.as_ref());
        Painted {
            image: WaterImage::from_channels(&canvas.inland, &sea),
            problem,
        }
    }

    fn draw(
        &self,
        canvas: &mut Canvas,
        features: &Result<Features, String>,
        source: Source,
        tile: TileId,
        problem: &mut Option<DataError>,
    ) {
        match features {
            Ok(features) => self.draw_features(canvas, features, source, tile.level),
            Err(detail) => {
                problem.get_or_insert_with(|| DataError::InvalidContent {
                    path: "rivers".into(),
                    detail: detail.clone(),
                });
            }
        }
    }

    fn draw_features(&self, canvas: &mut Canvas, features: &Features, source: Source, level: u8) {
        let tile = Area::of_tile(canvas.bounds);
        let margin = canvas.bounds.size / WATER_TEXELS as f64 * MAIN_WORLD_TEXELS;
        let near = tile.widened(margin);
        for (area, bounds) in features.content.areas.iter().zip(&features.areas) {
            if bounds.touches(&tile) {
                canvas.fill(&area.rings);
            }
        }
        canvas.settle_surfaces();
        let lowest_rank = LOWEST_RANK_BY_LEVEL
            .iter()
            .find(|(shown, _)| *shown == level)
            .map_or(u32::MAX, |(_, rank)| *rank);
        for (river, bounds) in features.content.rivers.iter().zip(&features.lines) {
            if !bounds.widened(margin).touches(&near) || river.class == "lake_centerline" {
                continue;
            }
            let (width_texels, strength) = match source {
                Source::Coarse => {
                    let width = if river.rank <= MAIN_WORLD_RANK {
                        MAIN_WORLD_TEXELS
                    } else {
                        NARROWEST_TEXELS
                    };
                    (width, 1.0)
                }
                Source::Detailed => {
                    if river.rank > lowest_rank {
                        continue;
                    }
                    let texels = world_width_m(&river.class, river.rank) / canvas.texel_m;
                    (
                        texels.max(NARROWEST_TEXELS),
                        texels.clamp(FAINTEST_LINE, 1.0),
                    )
                }
                Source::Region => {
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
                }
            };
            canvas.stroke(&river.points, width_texels, strength as f32);
        }
    }
}

fn world_width_m(class: &str, rank: u32) -> f64 {
    if class == "canal" {
        return WORLD_CANAL_WIDTH_M;
    }
    WORLD_WIDTHS_M
        .iter()
        .find(|(highest, _)| rank <= *highest)
        .map_or(NARROWEST_WORLD_WIDTH_M, |(_, width)| *width)
}
