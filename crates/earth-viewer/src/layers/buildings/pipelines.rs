use bytemuck::{Pod, Zeroable};
use earth_core::buildings::{BuildingVertex, ReliefVertex};
use glam::Vec3;

use crate::layers::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct BlockInstance {
    pub offset: Vec3,
    pub height_reach: f32,
    pub east: Vec3,
    pub north: Vec3,
    pub up: Vec3,
    pub near_reach: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct NearInstance {
    pub offset: Vec3,
    pub up: Vec3,
    pub reach: f32,
}

#[derive(Clone)]
pub struct ReliefPipelines {
    pub(super) relief: wgpu::RenderPipeline,
    pub(super) ordered: Option<OrderedPipelines>,
}

#[derive(Clone)]
pub(super) struct OrderedPipelines {
    pub solid_depth: wgpu::RenderPipeline,
    pub solid_paint: wgpu::RenderPipeline,
    pub block_depth: wgpu::RenderPipeline,
    pub block_paint: wgpu::RenderPipeline,
    pub fading_blocks: wgpu::RenderPipeline,
}

impl ReliefPipelines {
    pub(super) fn casting(factory: &PipelineFactory, facades: &wgpu::BindGroupLayout) -> Self {
        Self {
            relief: relief_only(factory, facades, SurfaceKind::Opaque),
            ordered: None,
        }
    }

    pub fn new(factory: &PipelineFactory, facades: &wgpu::BindGroupLayout) -> Self {
        let relief = |surface| relief_only(factory, facades, surface);
        std::thread::scope(|scope| {
            let solid_paint = scope.spawn(|| relief(SurfaceKind::Exact));
            let block_paint = scope.spawn(|| blocks(factory, facades, false, SurfaceKind::Exact));
            let fading = scope.spawn(|| blocks(factory, facades, true, SurfaceKind::Opaque));
            let main = relief(SurfaceKind::Cutout);
            let solid_depth = relief(SurfaceKind::DepthOnly);
            let block_depth = blocks(factory, facades, false, SurfaceKind::DepthOnly);
            let ordered = match (solid_paint.join(), block_paint.join(), fading.join()) {
                (Ok(solid_paint), Ok(block_paint), Ok(fading_blocks)) => Some(OrderedPipelines {
                    solid_depth,
                    solid_paint,
                    block_depth,
                    block_paint,
                    fading_blocks,
                }),
                _ => None,
            };
            Self {
                relief: main,
                ordered,
            }
        })
    }
}

pub(super) fn blocks(
    factory: &PipelineFactory,
    facades: &wgpu::BindGroupLayout,
    fades_near: bool,
    surface: SurfaceKind,
) -> wgpu::RenderPipeline {
    let vertex_attributes = wgpu::vertex_attr_array![
        0 => Snorm16x4, 1 => Snorm8x4, 7 => Unorm8x4, 8 => Uint16x4
    ];
    let block_attributes = wgpu::vertex_attr_array![
        2 => Float32x3, 3 => Float32, 4 => Float32x3, 5 => Float32x3, 6 => Float32x3,
        9 => Float32
    ];
    macro_rules! painted {
        ($fades:literal, $glass:literal) => {
            concat!(
                $fades,
                include_str!("../../shaders/facades.wgsl"),
                include_str!("../../shaders/facade_dressing.wgsl"),
                include_str!("../../shaders/facades_historic.wgsl"),
                include_str!("../../shaders/facades_house.wgsl"),
                include_str!("../../shaders/yard_surfaces.wgsl"),
                include_str!("../../shaders/facade_surface.wgsl"),
                include_str!($glass),
                include_str!("../../shaders/buildings.wgsl")
            )
        };
    }
    let painted_source = match (factory.casts, fades_near) {
        (true, _) => painted!(
            "const FADES_NEAR: bool = false;\n",
            "../../shaders/facade_glass_shadow.wgsl"
        ),
        (false, true) => painted!(
            "const FADES_NEAR: bool = true;\n",
            "../../shaders/facade_glass.wgsl"
        ),
        (false, false) => painted!(
            "const FADES_NEAR: bool = false;\n",
            "../../shaders/facade_glass.wgsl"
        ),
    };
    factory.build_with(
        PipelineSpec {
            source: painted_source,
            uses_tiles: false,
            buffers: &[
                Some(vertex_layout::<BuildingVertex>(&vertex_attributes)),
                Some(instance_layout::<BlockInstance>(&block_attributes)),
            ],
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: Some(wgpu::Face::Back),
            surface,
        },
        facades,
    )
}

fn relief_only(
    factory: &PipelineFactory,
    facades: &wgpu::BindGroupLayout,
    surface: SurfaceKind,
) -> wgpu::RenderPipeline {
    let near_attributes = wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Snorm8x4, 2 => Snorm8x4, 3 => Float32x2, 4 => Float32,
        5 => Float32x4, 6 => Uint32x4, 7 => Unorm8x4, 8 => Unorm8x4
    ];
    let near_instance = wgpu::vertex_attr_array![9 => Float32x3, 10 => Float32x3, 11 => Float32];
    macro_rules! detailed {
        ($fades:literal) => {
            concat!(
                $fades,
                include_str!("../../shaders/facades.wgsl"),
                include_str!("../../shaders/facade_dressing.wgsl"),
                include_str!("../../shaders/facades_historic.wgsl"),
                include_str!("../../shaders/facades_house.wgsl"),
                include_str!("../../shaders/yard_surfaces.wgsl"),
                include_str!("../../shaders/facade_surface.wgsl"),
                include_str!("../../shaders/facade_glass.wgsl"),
                include_str!("../../shaders/facade_details.wgsl"),
                include_str!("../../shaders/facade_relief.wgsl")
            )
        };
    }
    let near_source = match (factory.casts, surface == SurfaceKind::Cutout) {
        (true, _) => include_str!("../../shaders/facade_relief_shadow.wgsl"),
        (false, true) => detailed!("const FADES_RELIEF: bool = true;\n"),
        (false, false) => detailed!("const FADES_RELIEF: bool = false;\n"),
    };
    factory.build_with(
        PipelineSpec {
            source: near_source,
            uses_tiles: false,
            buffers: &[
                Some(vertex_layout::<ReliefVertex>(&near_attributes)),
                Some(instance_layout::<NearInstance>(&near_instance)),
            ],
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: Some(wgpu::Face::Back),
            surface,
        },
        facades,
    )
}
