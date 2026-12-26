use earth_core::city_details::WireVertex;

use crate::layers::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};

pub fn pipeline<T: bytemuck::Pod>(
    factory: &PipelineFactory,
    instance_attributes: &[wgpu::VertexAttribute],
) -> wgpu::RenderPipeline {
    let vertex_attributes = wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Float32, 2 => Float32x3, 3 => Float32
    ];
    factory.build(PipelineSpec {
        source: include_str!("../../shaders/wires.wgsl"),
        uses_tiles: false,
        buffers: &[
            Some(vertex_layout::<WireVertex>(&vertex_attributes)),
            Some(instance_layout::<T>(instance_attributes)),
        ],
        topology: wgpu::PrimitiveTopology::TriangleList,
        cull_mode: None,
        surface: SurfaceKind::Overlay,
    })
}
