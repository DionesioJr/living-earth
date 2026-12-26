use crate::renderer::Gpu;

const SIZE: u32 = 512;
const MIP_LEVELS: u32 = SIZE.ilog2() + 1;

macro_rules! layers {
    ($suffix:literal) => {
        [
            include_bytes!(concat!("../../../../assets/facades/pbr/plaster_", $suffix)).as_slice(),
            include_bytes!(concat!("../../../../assets/facades/pbr/ceramic_", $suffix)).as_slice(),
            include_bytes!(concat!("../../../../assets/facades/pbr/metal_", $suffix)).as_slice(),
            include_bytes!(concat!("../../../../assets/facades/pbr/brick_", $suffix)).as_slice(),
            include_bytes!(concat!("../../../../assets/facades/pbr/concrete_", $suffix)).as_slice(),
            include_bytes!(concat!("../../../../assets/facades/pbr/wood_", $suffix)).as_slice(),
        ]
    };
}

pub fn albedo(gpu: &Gpu) -> wgpu::TextureView {
    upload(
        gpu,
        &layers!("albedo.png"),
        wgpu::TextureFormat::Rgba8UnormSrgb,
    )
}

pub fn surface(gpu: &Gpu) -> wgpu::TextureView {
    upload(
        gpu,
        &layers!("surface.png"),
        wgpu::TextureFormat::Rgba8Unorm,
    )
}

fn rgba(bytes: &[u8]) -> Vec<u8> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .expect("embedded facade material");
    let size = reader.output_buffer_size().expect("facade material size");
    let mut pixels = vec![0; size];
    let info = reader
        .next_frame(&mut pixels)
        .expect("embedded facade material");
    assert_eq!((info.width, info.height), (SIZE, SIZE));
    pixels.truncate(info.buffer_size());
    match info.color_type {
        png::ColorType::Rgb => pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|[red, green, blue]| [*red, *green, *blue, u8::MAX])
            .collect(),
        _ => pixels,
    }
}

fn halved(pixels: &[u8], size: usize) -> Vec<u8> {
    let half = size / 2;
    let mut smaller = Vec::with_capacity(half * half * 4);
    for row in 0..half {
        for column in 0..half {
            let start = (row * 2 * size + column * 2) * 4;
            for channel in 0..4 {
                let sum: u32 = [0, 4, size * 4, size * 4 + 4]
                    .iter()
                    .map(|step| u32::from(pixels[start + step + channel]))
                    .sum();
                smaller.push(((sum + 2) / 4) as u8);
            }
        }
    }
    smaller
}

fn upload(gpu: &Gpu, files: &[&[u8]], format: wgpu::TextureFormat) -> wgpu::TextureView {
    let extent = |size, layers| wgpu::Extent3d {
        width: size,
        height: size,
        depth_or_array_layers: layers,
    };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("facade surfaces"),
        size: extent(SIZE, files.len() as u32),
        mip_level_count: MIP_LEVELS,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        texture_binding_view_dimension: None,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, bytes) in (0_u32..).zip(files) {
        let mut pixels = rgba(bytes);
        for level in 0..MIP_LEVELS {
            let size = SIZE >> level;
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size * 4),
                    rows_per_image: Some(size),
                },
                extent(size, 1),
            );
            if size > 1 {
                pixels = halved(&pixels, size as usize);
            }
        }
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}
