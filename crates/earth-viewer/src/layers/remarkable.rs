use bytemuck::{Pod, Zeroable};
use earth_core::cells::{self, Cell};
use earth_core::remarkable::{RemarkableMesh, RemarkableVertex};
use glam::{DVec3, Vec3};

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;
use crate::stats;
use crate::visibility::Sight;

const CELL_MARGIN_M: f32 = 5.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    offset: Vec3,
    east: Vec3,
    north: Vec3,
    up: Vec3,
}

pub struct RemarkableBlock {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    solid_cells: Vec<Cell>,
    glass_cells: Option<Cell>,
    center: DVec3,
    axes: [Vec3; 3],
}

pub struct RemarkableLayer {
    solid: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
}

impl RemarkableBlock {
    pub fn upload(gpu: &Gpu, mesh: &RemarkableMesh) -> Option<Self> {
        let place = |index: u32| {
            let vertex = &mesh.vertices[index as usize];
            Vec3::from(vertex.position) + Vec3::Z * vertex.ground
        };
        let mut indices = mesh.indices.clone();
        let (solid, glass) = indices.split_at_mut(mesh.glass_from as usize);
        let solid_cells = cells::group(solid, 0, [Vec3::X, Vec3::Y], place);
        let glass_cells = cells::whole(glass, mesh.glass_from, place);
        (!indices.is_empty()).then(|| Self {
            solid_cells,
            glass_cells,
            vertices: gpu.vertex_buffer(&mesh.vertices),
            indices: gpu.index_buffer(&indices),
            center: mesh.center,
            axes: mesh.axes.map(|axis| axis.as_vec3()),
        })
    }

    pub fn bytes(&self) -> u64 {
        self.vertices.size() + self.indices.size()
    }
}

impl RemarkableLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let vertex_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32, 2 => Snorm8x4, 3 => Uint8x4, 4 => Float32x4
        ];
        let instance_attributes = wgpu::vertex_attr_array![
            5 => Float32x3, 6 => Float32x3, 7 => Float32x3, 8 => Float32x3
        ];
        let pipeline = |entry, surface| {
            factory.build(PipelineSpec {
                source: entry,
                uses_tiles: false,
                buffers: &[
                    Some(vertex_layout::<RemarkableVertex>(&vertex_attributes)),
                    Some(instance_layout::<Instance>(&instance_attributes)),
                ],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                surface,
            })
        };
        Self {
            solid: pipeline(
                concat!(
                    include_str!("../shaders/remarkable.wgsl"),
                    include_str!("../shaders/remarkable_solid.wgsl")
                ),
                SurfaceKind::Opaque,
            ),
            glass: pipeline(
                concat!(
                    include_str!("../shaders/remarkable.wgsl"),
                    include_str!("../shaders/remarkable_glass.wgsl")
                ),
                SurfaceKind::Overlay,
            ),
        }
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        sight: &Sight,
        blocks: &[&RemarkableBlock],
    ) {
        Self::draw_parts(gpu, pass, sight, blocks, &self.solid, |block| {
            &block.solid_cells
        });
    }

    pub fn draw_glass(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        sight: &Sight,
        blocks: &[&RemarkableBlock],
    ) {
        Self::draw_parts(gpu, pass, sight, blocks, &self.glass, |block| {
            block.glass_cells.as_slice()
        });
    }

    fn draw_parts(
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        sight: &Sight,
        blocks: &[&RemarkableBlock],
        pipeline: &wgpu::RenderPipeline,
        part: impl Fn(&RemarkableBlock) -> &[Cell],
    ) {
        for block in blocks {
            let runs = sight.runs(block.center, block.axes, part(block), CELL_MARGIN_M);
            if runs.is_empty() {
                continue;
            }
            let [east, north, up] = block.axes;
            let instance = Instance {
                offset: (block.center - sight.eye).as_vec3(),
                east,
                north,
                up,
            };
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, block.vertices.slice(..));
            pass.set_vertex_buffer(1, gpu.vertex_buffer(&[instance]).slice(..));
            pass.set_index_buffer(block.indices.slice(..), wgpu::IndexFormat::Uint32);
            for run in runs {
                stats::draw_indexed(pass, run, 0, 0..1);
            }
        }
    }
}
