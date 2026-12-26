use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

const MAGIC: &[u8; 8] = b"TERRAPC1";
const HEADER_BYTES: usize = 24;

struct Active {
    cache: wgpu::PipelineCache,
    path: PathBuf,
    saved: Mutex<u64>,
}

static ACTIVE: OnceLock<Active> = OnceLock::new();

pub fn get() -> Option<&'static wgpu::PipelineCache> {
    ACTIVE.get().map(|active| &active.cache)
}

pub fn open(device: &wgpu::Device, adapter: &wgpu::AdapterInfo, folder: &Path) {
    if !device.features().contains(wgpu::Features::PIPELINE_CACHE) {
        return;
    }
    let Some(name) = wgpu::util::pipeline_cache_key(adapter) else {
        return;
    };
    let path = folder.join(name);
    let data = std::fs::read(&path).ok().and_then(|file| unpack(&file));
    let descriptor = wgpu::PipelineCacheDescriptor {
        label: Some("pipelines"),
        data: data.as_deref(),
        fallback: true,
    };
    let cache = unsafe { device.create_pipeline_cache(&descriptor) };
    let saved = data.as_deref().map_or(0, checksum);
    let _ = ACTIVE.set(Active {
        cache,
        path,
        saved: Mutex::new(saved),
    });
}

pub fn save() {
    let Some(active) = ACTIVE.get() else {
        return;
    };
    let mut saved = active.saved.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(data) = active.cache.get_data() else {
        return;
    };
    let current = checksum(&data);
    if current == *saved {
        return;
    }
    match write(&active.path, &pack(&data)) {
        Ok(()) => *saved = current,
        Err(error) => eprintln!("Aviso: o cache da placa de vídeo não foi salvo: {error}"),
    }
}

fn write(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let partial = path.with_extension("partial");
    std::fs::write(&partial, contents)?;
    std::fs::rename(partial, path)
}

fn pack(data: &[u8]) -> Vec<u8> {
    let mut file = Vec::with_capacity(HEADER_BYTES + data.len());
    file.extend_from_slice(MAGIC);
    file.extend_from_slice(&(data.len() as u64).to_le_bytes());
    file.extend_from_slice(&checksum(data).to_le_bytes());
    file.extend_from_slice(data);
    file
}

fn unpack(file: &[u8]) -> Option<Vec<u8>> {
    let (header, data) = file.split_at_checked(HEADER_BYTES)?;
    let number = |from: usize| Some(u64::from_le_bytes(header[from..from + 8].try_into().ok()?));
    let is_whole = header.starts_with(MAGIC)
        && number(8)? == data.len() as u64
        && number(16)? == checksum(data);
    is_whole.then(|| data.to_vec())
}

fn checksum(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_cache_comes_back_whole() {
        let data = vec![7_u8; 4096];
        assert_eq!(unpack(&pack(&data)), Some(data));
    }

    #[test]
    fn damaged_short_or_foreign_files_are_ignored() {
        let packed = pack(b"pipelines");
        let mut flipped = packed.clone();
        *flipped.last_mut().unwrap() ^= 1;
        let mut older = packed.clone();
        older[7] = b'0';
        for file in [
            &flipped[..],
            &older,
            &packed[..packed.len() - 1],
            &packed[..10],
            &[],
        ] {
            assert_eq!(unpack(file), None);
        }
    }
}
