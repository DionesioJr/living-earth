mod broadleaf;
mod crown;
mod draw;
mod impostors;
mod library;
mod mesh;
mod palm;
mod random;
pub(in crate::layers) mod steady;
pub(super) mod textures;

use bytemuck::{Pod, Zeroable};
use earth_core::vegetation::{TreeBlock, TreeGroup, TreeInstance};
use glam::{DVec3, Vec3};

pub use self::draw::TreeView;
pub(super) use self::draw::is_in_view;
use self::library::Library;
use self::mesh::ModelVertex;
pub use self::textures::CREDIT;
use self::textures::Textures;
use super::ground_plants::GroundPlantsLayer;
use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;

const LIGHT: &str = include_str!("../shaders/vegetation_light.wgsl");
const COMMON: &str = include_str!("../shaders/vegetation_common.wgsl");
const MESH: &str = include_str!("../shaders/vegetation.wgsl");
const PALM: &str = include_str!("../shaders/vegetation_palm.wgsl");
const IMPOSTOR: &str = include_str!("../shaders/vegetation_impostor.wgsl");
const ANISOTROPY: u16 = 4;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ClusterInstance {
    offset: Vec3,
    height_reach: f32,
    east: Vec3,
    north: Vec3,
    up: Vec3,
    fade: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Settings {
    mip_bias: f32,
    unused: [f32; 3],
}

pub struct TreeCluster {
    trees: wgpu::Buffer,
    instances: Vec<TreeInstance>,
    groups: Vec<TreeGroup>,
    detail: usize,
    center: DVec3,
    axes: [Vec3; 3],
    reach: DVec3,
}

pub struct VegetationLayer {
    trees: wgpu::RenderPipeline,
    shadows: wgpu::RenderPipeline,
    casters: wgpu::RenderPipeline,
    impostors: wgpu::RenderPipeline,
    library: Library,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    materials: wgpu::BindGroup,
    settings: wgpu::Buffer,
    plants: GroundPlantsLayer,
    chosen: std::cell::RefCell<Option<draw::Chosen>>,
}

impl TreeCluster {
    pub fn upload(gpu: &Gpu, block: TreeBlock, detail: usize) -> Option<Self> {
        let [east, north, up] = block.axes;
        (!block.trees.is_empty()).then(|| Self {
            trees: gpu.vertex_buffer(&block.trees),
            instances: block.trees,
            groups: block.groups,
            detail,
            center: block.center,
            axes: [east * block.reach.x, north * block.reach.y, up].map(|axis| axis.as_vec3()),
            reach: block.reach,
        })
    }

    pub fn bytes(&self) -> u64 {
        self.trees.size()
    }
}

fn material_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let array = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2Array,
        multisampled: false,
    };
    let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    let uniform = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let mut entries: Vec<_> = (0..6).map(|binding| entry(binding, array)).collect();
    entries.extend([entry(6, sampler), entry(7, sampler), entry(8, uniform)]);
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("vegetation"),
        entries: &entries,
    })
}

fn sampler(device: &wgpu::Device, mode: wgpu::AddressMode) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("vegetation"),
        address_mode_u: mode,
        address_mode_v: mode,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: ANISOTROPY,
        ..Default::default()
    })
}

impl VegetationLayer {
    pub fn new(factory: &PipelineFactory, gpu: &Gpu) -> Self {
        use wgpu::util::DeviceExt;
        let model_attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 9 => Float32x4, 10 => Float32x4, 11 => Float32x2
        ];
        let tree_attributes =
            wgpu::vertex_attr_array![1 => Snorm16x4, 2 => Unorm8x4, 8 => Snorm8x4];
        let cluster_attributes = wgpu::vertex_attr_array![
            3 => Float32x3, 4 => Float32, 5 => Float32x3, 6 => Float32x3, 7 => Float32x3,
            12 => Float32x4
        ];
        let device = &gpu.device;
        let layout = material_layout(device);
        let trees = Some(instance_layout::<TreeInstance>(&tree_attributes));
        let cluster = Some(wgpu::VertexBufferLayout {
            array_stride: 0,
            ..instance_layout::<ClusterInstance>(&cluster_attributes)
        });
        let mesh_buffers = [
            Some(vertex_layout::<ModelVertex>(&model_attributes)),
            trees.clone(),
            cluster.clone(),
        ];
        let mesh_source = [LIGHT, COMMON, PALM, MESH].join("\n");
        let mesh = |factory: &PipelineFactory, surface| {
            factory.build_with(
                PipelineSpec {
                    source: &mesh_source,
                    uses_tiles: false,
                    buffers: &mesh_buffers,
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    surface,
                },
                &layout,
            )
        };
        let impostors = factory.build_with(
            PipelineSpec {
                source: &[LIGHT, COMMON, IMPOSTOR].join("\n"),
                uses_tiles: false,
                buffers: &[trees.clone(), cluster.clone()],
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                cull_mode: None,
                surface: SurfaceKind::Cutout,
            },
            &layout,
        );
        let library = Library::build();
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("tree models"),
                contents,
                usage,
            })
        };
        let vertices = buffer(
            bytemuck::cast_slice(&library.models.vertices),
            wgpu::BufferUsages::VERTEX,
        );
        let indices = buffer(
            bytemuck::cast_slice(&library.models.indices),
            wgpu::BufferUsages::INDEX,
        );
        let textures = Textures::load(gpu);
        let baked = impostors::bake(gpu, &library, &vertices, &indices, &textures);
        let settings = buffer(
            bytemuck::bytes_of(&Settings::zeroed()),
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let clamped = sampler(device, wgpu::AddressMode::ClampToEdge);
        let repeated = sampler(device, wgpu::AddressMode::Repeat);
        let views = [
            &textures.leaf_color,
            &textures.leaf_normal,
            &textures.bark_color,
            &textures.bark_normal,
            &baked.color,
            &baked.normal,
        ];
        let mut entries: Vec<_> = (0..)
            .zip(views)
            .map(|(binding, view)| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            })
            .collect();
        entries.extend([
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::Sampler(&clamped),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::Sampler(&repeated),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: settings.as_entire_binding(),
            },
        ]);
        let materials = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vegetation"),
            layout: &layout,
            entries: &entries,
        });
        Self {
            trees: mesh(factory, SurfaceKind::Cutout),
            shadows: mesh(factory, SurfaceKind::Overlay),
            casters: mesh(&factory.casting(), SurfaceKind::Cutout),
            impostors,
            library,
            vertices,
            indices,
            materials,
            settings,
            plants: GroundPlantsLayer::new(factory, gpu),
            chosen: Default::default(),
        }
    }
}
