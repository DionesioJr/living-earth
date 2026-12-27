use earth_core::vegetation::{Species, TREE_VARIANTS};

use super::broadleaf::Detail;
use super::library::{Library, MODELS};
use super::mesh::ModelVertex;
use super::textures::Textures;
use crate::layers::vertex_layout;
use crate::renderer::Gpu;

const AZIMUTHS: u32 = 8;
const ELEVATIONS: u32 = 3;
const TILE: u32 = 128;
const WIDTH: u32 = TILE * AZIMUTHS;
const HEIGHT: u32 = TILE * ELEVATIONS;
const OVERSAMPLING: u32 = 2;
const LEVELS: u32 = 6;
const FORMATS: [wgpu::TextureFormat; 2] = [
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Rgba8Unorm,
];

pub struct Impostors {
    pub color: wgpu::TextureView,
    pub normal: wgpu::TextureView,
}

struct Baker<'a> {
    gpu: &'a Gpu,
    module: wgpu::ShaderModule,
    sampler: wgpu::Sampler,
}

fn texture(
    gpu: &Gpu,
    size: (u32, u32),
    layers: u32,
    levels: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("impostors"),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: layers,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        texture_binding_view_dimension: None,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

fn level_view(texture: &wgpu::Texture, layer: u32, level: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2),
        base_array_layer: layer,
        array_layer_count: Some(1),
        base_mip_level: level,
        mip_level_count: Some(1),
        ..Default::default()
    })
}

fn attachment(view: &wgpu::TextureView) -> Option<wgpu::RenderPassColorAttachment<'_>> {
    Some(wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            store: wgpu::StoreOp::Store,
        },
    })
}

impl Baker<'_> {
    fn pipeline(
        &self,
        entries: (&str, &str),
        buffers: &[Option<wgpu::VertexBufferLayout>],
        formats: &[wgpu::TextureFormat],
        has_depth: bool,
    ) -> wgpu::RenderPipeline {
        let targets: Vec<_> = formats
            .iter()
            .map(|format| Some(wgpu::ColorTargetState::from(*format)))
            .collect();
        self.gpu
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("impostor bake"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &self.module,
                    entry_point: Some(entries.0),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: Default::default(),
                depth_stencil: has_depth.then(|| wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &self.module,
                    entry_point: Some(entries.1),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: crate::startup::cache::get(),
            })
    }

    fn blit(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        from: &wgpu::TextureView,
        to: &wgpu::TextureView,
    ) {
        let group = self
            .gpu
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(from),
                    },
                ],
            });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("impostor mip"),
            color_attachments: &[attachment(to)],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

pub fn bake(
    gpu: &Gpu,
    library: &Library,
    vertices: &wgpu::Buffer,
    indices: &wgpu::Buffer,
    textures: &Textures,
) -> Impostors {
    let device = &gpu.device;
    let baker = Baker {
        gpu,
        module: device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("impostor bake"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../../shaders/vegetation_palm.wgsl"),
                    include_str!("../../shaders/vegetation_bake.wgsl")
                )
                .into(),
            ),
        }),
        sampler: device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("impostor bake"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        }),
    };
    let bark_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("impostor bark"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let attributes = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x2
    ];
    let trees = baker.pipeline(
        ("vertex_main", "fragment_main"),
        &[Some(vertex_layout::<ModelVertex>(&attributes))],
        &FORMATS,
        true,
    );
    let filters = FORMATS
        .map(|format| baker.pipeline(("vertex_blit", "fragment_blit"), &[], &[format], false));
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("impostor bake"),
        layout: &trees.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&textures.leaf_color),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&textures.bark_color),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&baker.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&bark_sampler),
            },
        ],
    });
    let large = (WIDTH * OVERSAMPLING, HEIGHT * OVERSAMPLING);
    let sheets = FORMATS.map(|format| texture(gpu, large, 1, 1, format));
    let depth = texture(gpu, large, 1, 1, wgpu::TextureFormat::Depth32Float)
        .create_view(&Default::default());
    let atlases =
        FORMATS.map(|format| texture(gpu, (WIDTH, HEIGHT), MODELS as u32, LEVELS, format));
    let sheet_views = [0, 1].map(|map| sheets[map].create_view(&Default::default()));
    let side = (TILE * OVERSAMPLING) as f32;
    for model in 0..MODELS as u32 {
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("impostor bake"),
                color_attachments: &[attachment(&sheet_views[0]), attachment(&sheet_views[1])],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&trees);
            pass.set_bind_group(0, &group, &[]);
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
            let is_palm = model as usize / usize::from(TREE_VARIANTS) == Species::Palm as usize;
            let detail = if is_palm {
                Detail::Reduced
            } else {
                Detail::Near
            };
            let part = library.part(model as usize, detail);
            for view in 0..AZIMUTHS * ELEVATIONS {
                let (column, row) = ((view % AZIMUTHS) as f32, (view / AZIMUTHS) as f32);
                pass.set_viewport(column * side, row * side, side, side, 0.0, 1.0);
                let instance = model * AZIMUTHS * ELEVATIONS + view;
                pass.draw_indexed(part.indices.clone(), 0, instance..instance + 1);
            }
        }
        for map in 0..2 {
            let atlas = &atlases[map];
            let mut from = sheet_views[map].clone();
            for level in 0..LEVELS {
                let to = level_view(atlas, model, level);
                baker.blit(&mut encoder, &filters[map], &from, &to);
                from = to;
            }
        }
        gpu.queue.submit([encoder.finish()]);
    }
    debug_assert_eq!(MODELS, Species::ALL.len() * usize::from(TREE_VARIANTS));
    let [color, normal] = atlases.map(|atlas| {
        atlas.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
    });
    Impostors { color, normal }
}
