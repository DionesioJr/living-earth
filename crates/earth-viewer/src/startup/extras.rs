use std::thread;

use super::later::{Later, Workers};
use crate::ground_surface::GroundSurface;
use crate::layers::airports::AirportLayer;
use crate::layers::ambient_occlusion::AmbientOcclusionLayer;
use crate::layers::buildings::BuildingLayer;
use crate::layers::city_details::CityDetailsLayer;
use crate::layers::clouds::{CloudLayer, CloudShade};
use crate::layers::railways::RailwayLayer;
use crate::layers::remarkable::RemarkableLayer;
use crate::layers::shadows::{ShadowLayer, ShadowMaps};
use crate::layers::sky::SkyLuts;
use crate::layers::snow::SnowTexture;
use crate::layers::vegetation::VegetationLayer;
use crate::layers::water::{CompleteSea, SeaLayouts};
use crate::layers::world_roads::WorldRoadLayer;
use crate::layers::{PipelineFactory, SAMPLES};
use crate::renderer::{Frame, Gpu};

#[derive(Clone)]
pub struct Kit {
    pub gpu: Gpu,
    pub format: wgpu::TextureFormat,
    pub layout: wgpu::BindGroupLayout,
    pub globals: wgpu::Buffer,
    pub globals_size: u64,
    pub sky: SkyLuts,
    pub ground: GroundSurface,
    pub cloud_shade: CloudShade,
    pub shadow_texture: wgpu::Texture,
    pub shadow_maps: ShadowMaps,
}

impl Kit {
    fn factory(&self) -> PipelineFactory<'_> {
        PipelineFactory::new(
            &self.gpu.device,
            self.format,
            &self.layout,
            &self.gpu.tile_layout,
            self.globals_size,
        )
    }

    fn later<T: Send + 'static>(&self, build: impl FnOnce(&Kit) -> T + Send + 'static) -> Later<T> {
        let kit = self.clone();
        Later::new(move || build(&kit))
    }

    fn shadows(&self) -> ShadowLayer {
        let snow = SnowTexture::empty(&self.gpu);
        let shared: Vec<_> = self
            .sky
            .entries()
            .into_iter()
            .chain(self.ground.bind_entries())
            .chain(self.cloud_shade.bind_entries())
            .collect();
        ShadowLayer::new(
            &self.factory(),
            &self.gpu,
            &self.layout,
            &snow,
            &shared,
            &self.shadow_texture,
            &self.shadow_maps,
        )
    }
}

pub struct Extras {
    pub shadows: Later<ShadowLayer>,
    pub occlusion: Later<AmbientOcclusionLayer>,
    pub airports: Later<AirportLayer>,
    pub city_details: Later<CityDetailsLayer>,
    pub railways: Later<RailwayLayer>,
    pub remarkable: Later<RemarkableLayer>,
    pub vegetation: Later<VegetationLayer>,
    pub clouds: Later<CloudLayer>,
    pub relief: Later<wgpu::RenderPipeline>,
    pub sea: Later<CompleteSea>,
    pub world_roads: Later<WorldRoadLayer>,
    workers: Option<Workers>,
}

macro_rules! each_piece {
    ($extras:ident, $piece:ident, $name:ident, $body:expr) => {{
        each_piece!(@one $extras, $piece, $name, $body, shadows, "sombras");
        each_piece!(@one $extras, $piece, $name, $body, occlusion, "sombra dos cantos");
        each_piece!(@one $extras, $piece, $name, $body, airports, "aeroportos");
        each_piece!(@one $extras, $piece, $name, $body, city_details, "mobiliário das ruas");
        each_piece!(@one $extras, $piece, $name, $body, railways, "trilhos");
        each_piece!(@one $extras, $piece, $name, $body, remarkable, "marcos da cidade");
        each_piece!(@one $extras, $piece, $name, $body, vegetation, "vegetação");
        each_piece!(@one $extras, $piece, $name, $body, clouds, "nuvens");
        each_piece!(@one $extras, $piece, $name, $body, relief, "relevo das fachadas");
        each_piece!(@one $extras, $piece, $name, $body, sea, "mar completo");
        each_piece!(@one $extras, $piece, $name, $body, world_roads, "estradas do mundo");
    }};
    (@one $extras:ident, $piece:ident, $name:ident, $body:expr, $field:ident, $label:literal) => {{
        let $piece = &mut $extras.$field;
        let $name = $label;
        $body;
    }};
}

impl Extras {
    pub fn new(kit: &Kit, facades: wgpu::BindGroupLayout, sea: SeaLayouts) -> Self {
        Self {
            shadows: kit.later(Kit::shadows),
            occlusion: kit.later(|kit| {
                AmbientOcclusionLayer::new(&kit.gpu.device, kit.format, &kit.layout, SAMPLES)
            }),
            airports: kit.later(|kit| AirportLayer::new(&kit.factory())),
            city_details: kit.later(|kit| CityDetailsLayer::new(&kit.factory())),
            railways: kit.later(|kit| RailwayLayer::new(&kit.factory())),
            remarkable: kit.later(|kit| RemarkableLayer::new(&kit.factory())),
            vegetation: kit.later(|kit| VegetationLayer::new(&kit.factory(), &kit.gpu)),
            clouds: kit
                .later(|kit| CloudLayer::new(&kit.factory(), &kit.globals, &kit.sky.entries())),
            relief: kit.later(move |kit| BuildingLayer::relief(&kit.factory(), &facades)),
            sea: kit
                .later(move |kit| CompleteSea::new(&kit.gpu.device, kit.format, &kit.layout, &sea)),
            world_roads: kit.later(|kit| WorldRoadLayer::new(&kit.factory())),
            workers: None,
        }
    }

    fn workers() -> Workers {
        let spare = thread::available_parallelism().map_or(2, |count| count.get() / 2);
        Workers::start(spare.clamp(1, 4))
    }

    pub fn advance(&mut self, frame: &Frame) -> Result<(), String> {
        let workers = self.workers.get_or_insert_with(Self::workers);
        let plants = &frame.plants;
        let environment = &frame.environment;
        let wanted = [
            (frame.shadows.is_some(), "sombras"),
            (frame.occlusion.is_some(), "sombra dos cantos"),
            (!frame.airports.is_empty(), "aeroportos"),
            (!frame.city_details.is_empty(), "mobiliário das ruas"),
            (!frame.railways.is_empty(), "trilhos"),
            (!frame.remarkable.is_empty(), "marcos da cidade"),
            (
                !frame.vegetation.is_empty()
                    || !plants.chunks.is_empty()
                    || !plants.carpets.is_empty(),
                "vegetação",
            ),
            (frame.clouds.is_some(), "nuvens"),
            (!frame.world_roads.is_empty(), "estradas do mundo"),
            (frame.facades.near.is_some(), "relevo das fachadas"),
            (
                environment.waves.wants_complete_sea(environment.sea),
                "mar completo",
            ),
        ];
        let mut adopted = 0;
        each_piece!(self, piece, name, {
            if wanted.contains(&(true, name)) {
                piece.request(workers);
            }
            adopted += u8::from(adopted == 0 && piece.adopt().map_err(|()| failure(name))?);
        });
        debug_assert!(adopted <= 1);
        Ok(())
    }

    pub fn finish_all(&mut self) -> Result<(), String> {
        let workers = self.workers.get_or_insert_with(Self::workers);
        each_piece!(self, piece, _name, piece.request(workers));
        each_piece!(self, piece, name, piece.wait().map_err(|()| failure(name))?);
        Ok(())
    }

    pub fn waiting(&mut self) -> Vec<&'static str> {
        let mut waiting = Vec::new();
        each_piece!(self, piece, name, {
            if piece.is_queued() {
                waiting.push(name);
            }
        });
        waiting
    }
}

fn failure(name: &str) -> String {
    format!("Não foi possível preparar: {name}")
}
