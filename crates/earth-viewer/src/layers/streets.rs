mod materials;

use bytemuck::{Pod, Zeroable};
use earth_core::cells::{self, Cell};
use earth_core::streets::{StreetMesh, StreetVertex, has_cycle_lane, is_estimated};
use glam::{DVec3, Vec3};

pub use materials::StreetDetail;
use materials::StreetMaterials;

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;
use crate::stats;
use crate::visibility::Sight;
use crate::visibility::hidden::{HiddenCells, new_block_id};

const MARKS_SEEN_FROM_M: f64 = 1_200.0;
const CELL_MARGIN_M: f64 = 20.0;
const WIDENING_PER_M: f64 = 0.004;
const BLOCK_SPAN_M: f64 = 1_800.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RibbonInstance {
    offset: Vec3,
    height_reach: f32,
    east: Vec3,
    north: Vec3,
    up: Vec3,
}

pub struct StreetRibbons {
    id: u64,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    cells: Vec<Cell>,
    center: DVec3,
    axes: [Vec3; 3],
    height_reach: f32,
    has_marks: bool,
    has_estimates: bool,
}

pub struct StreetLayer {
    pipeline: wgpu::RenderPipeline,
    materials: StreetMaterials,
}

impl StreetRibbons {
    pub fn upload(gpu: &Gpu, mesh: &StreetMesh) -> Option<Self> {
        let [east, north, up] = mesh.axes;
        let mut indices = mesh.indices.clone();
        let reach = mesh.reach.as_vec3();
        let cells = cells::group(&mut indices, 0, [Vec3::X, Vec3::Y], |index| {
            let position = mesh.vertices[index as usize].position;
            Vec3::from(position.map(|value| f32::from(value) / f32::from(i16::MAX))) * reach
        });
        (!indices.is_empty()).then(|| Self {
            id: new_block_id(),
            cells,
            vertices: gpu.vertex_buffer(&mesh.vertices),
            indices: gpu.index_buffer(&indices),
            center: mesh.center,
            axes: [east * mesh.reach.x, north * mesh.reach.y, up].map(|axis| axis.as_vec3()),
            height_reach: mesh.reach.z as f32,
            has_marks: mesh
                .vertices
                .iter()
                .any(|vertex| vertex.paint != 0 || has_cycle_lane(vertex.look)),
            has_estimates: mesh.vertices.iter().any(|vertex| is_estimated(vertex.look)),
        })
    }

    pub fn shows_marks_from(&self, eye: DVec3) -> bool {
        self.has_marks && eye.distance(self.center) < MARKS_SEEN_FROM_M
    }

    pub fn is_near(&self, eye: DVec3) -> bool {
        eye.distance(self.center) < MARKS_SEEN_FROM_M
    }

    pub fn shows_estimates_from(&self, eye: DVec3) -> bool {
        self.has_estimates && eye.distance(self.center) < MARKS_SEEN_FROM_M
    }

    pub fn bytes(&self) -> u64 {
        self.vertices.size() + self.indices.size()
    }
}

impl StreetLayer {
    pub fn new(factory: &PipelineFactory, gpu: &Gpu) -> Self {
        let materials = StreetMaterials::new(gpu);
        let vertex_attributes = wgpu::vertex_attr_array![
            0 => Snorm16x4, 1 => Snorm8x4, 2 => Float32, 3 => Sint16x2, 4 => Uint32
        ];
        let ribbon_attributes = wgpu::vertex_attr_array![
            5 => Float32x3, 6 => Float32, 7 => Float32x3, 8 => Float32x3, 9 => Float32x3
        ];
        let look_attributes = wgpu::vertex_attr_array![10 => Uint32];
        let mut attributes = vertex_attributes.to_vec();
        attributes.push(wgpu::VertexAttribute {
            offset: std::mem::offset_of!(StreetVertex, look) as u64,
            ..look_attributes[0]
        });
        let spec = PipelineSpec {
            source: concat!(
                include_str!("../shaders/ground.wgsl"),
                include_str!("../shaders/street_floor.wgsl"),
                include_str!("../shaders/street_wear.wgsl"),
                include_str!("../shaders/streets.wgsl")
            ),
            uses_tiles: false,
            buffers: &[
                Some(vertex_layout::<StreetVertex>(&attributes)),
                Some(instance_layout::<RibbonInstance>(&ribbon_attributes)),
            ],
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            surface: SurfaceKind::Opaque,
        };
        let pipeline = factory.build_with(spec, &materials.layout);
        Self {
            pipeline,
            materials,
        }
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        sight: &Sight,
        ribbons: &[&StreetRibbons],
        detail: StreetDetail,
        hidden: &mut HiddenCells,
    ) {
        if ribbons.is_empty() {
            return;
        }
        let instances: Vec<RibbonInstance> = ribbons
            .iter()
            .map(|ribbon| RibbonInstance {
                offset: (ribbon.center - sight.eye).as_vec3(),
                height_reach: ribbon.height_reach,
                east: ribbon.axes[0],
                north: ribbon.axes[1],
                up: ribbon.axes[2],
            })
            .collect();
        self.materials.set_detail(gpu, detail);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &self.materials.group, &[]);
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&instances).slice(..));
        for (index, ribbon) in (0_u32..).zip(ribbons) {
            let farthest = sight.eye.distance(ribbon.center) + BLOCK_SPAN_M;
            let margin = (CELL_MARGIN_M + farthest * WIDENING_PER_M) as f32;
            let place = (ribbon.id, ribbon.center, ribbon.axes);
            let runs = sight.unhidden_runs(place, &ribbon.cells, margin, Some(&mut *hidden));
            if runs.is_empty() {
                continue;
            }
            pass.set_vertex_buffer(0, ribbon.vertices.slice(..));
            pass.set_index_buffer(ribbon.indices.slice(..), wgpu::IndexFormat::Uint32);
            for run in runs {
                stats::draw_indexed(pass, run, 0, index..index + 1);
            }
        }
    }
}
