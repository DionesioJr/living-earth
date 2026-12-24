use std::fmt;
use std::io::{Error, ErrorKind, Read};
use std::path::{Path, PathBuf};

use flate2::read::ZlibDecoder;
use serde::de::DeserializeOwned;

#[derive(Debug)]
pub enum DataError {
    Read { path: PathBuf, detail: String },
    InvalidMetadata { path: PathBuf, detail: String },
    InvalidContent { path: PathBuf, detail: String },
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (problem, path, detail) = match self {
            Self::Read { path, detail } => ("Não foi possível ler", path, detail),
            Self::InvalidMetadata { path, detail } => ("Metadados inválidos em", path, detail),
            Self::InvalidContent { path, detail } => ("Conteúdo inválido em", path, detail),
        };
        write!(f, "{problem} {}: {detail}", path.display())
    }
}

impl std::error::Error for DataError {}

fn read_failure(path: &Path, error: Error) -> DataError {
    DataError::Read {
        path: path.to_path_buf(),
        detail: error.to_string(),
    }
}

pub(crate) fn read(path: &Path) -> Result<Vec<u8>, DataError> {
    std::fs::read(path).map_err(|error| read_failure(path, error))
}

pub(crate) fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, DataError> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(read_failure(path, error)),
    }
}

pub(crate) fn inflate(compressed: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    let mut raw = Vec::new();
    ZlibDecoder::new(compressed)
        .take(limit as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|error| format!("falha ao descompactar ({error})"))?;
    if raw.len() > limit {
        return Err(format!("mais de {limit} bytes descompactados"));
    }
    Ok(raw)
}

pub(crate) fn inflate_exact(compressed: &[u8], length: usize) -> Result<Vec<u8>, String> {
    let raw = inflate(compressed, length)?;
    if raw.len() != length {
        return Err(format!(
            "esperados {length} bytes, encontrados {}",
            raw.len()
        ));
    }
    Ok(raw)
}

pub(crate) fn parse_metadata<T: DeserializeOwned>(
    path: &Path,
    bytes: &[u8],
    problem: impl Fn(&T) -> Option<String>,
) -> Result<T, DataError> {
    let invalid = |detail| DataError::InvalidMetadata {
        path: path.to_path_buf(),
        detail,
    };
    let metadata = serde_json::from_slice(bytes).map_err(|error| invalid(error.to_string()))?;
    match problem(&metadata) {
        Some(detail) => Err(invalid(detail)),
        None => Ok(metadata),
    }
}

pub(crate) fn open_layers<T: DeserializeOwned>(
    folders: Vec<PathBuf>,
    problem: impl Fn(&T) -> Option<String>,
) -> Result<Vec<(PathBuf, T)>, DataError> {
    let mut layers = Vec::new();
    for folder in folders {
        let path = folder.join("metadata.json");
        if let Some(bytes) = read_optional(&path)? {
            layers.push((folder, parse_metadata(&path, &bytes, &problem)?));
        }
    }
    Ok(layers)
}

pub(crate) fn region_folders(regions: &Path, dataset: &str) -> Result<Vec<PathBuf>, DataError> {
    let entries = match std::fs::read_dir(regions) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(read_failure(regions, error)),
    };
    let mut folders = entries
        .map(|entry| entry.map(|found| found.path().join(dataset)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| read_failure(regions, error))?;
    folders.sort();
    Ok(folders)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Write;
    use std::sync::atomic::{AtomicU32, Ordering};

    use flate2::Compression;
    use flate2::write::ZlibEncoder;

    use super::*;

    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let root = std::env::temp_dir().join(format!(
                "earth-core-data-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&root).unwrap();
            Self(root)
        }

        pub fn write(&self, name: &str, content: &[u8]) {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub fn deflate(raw: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(raw).unwrap();
        encoder.finish().unwrap()
    }

    pub fn real_data() -> PathBuf {
        std::env::var_os("EARTH_DATA").map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
            PathBuf::from,
        )
    }

    #[test]
    fn inflates_only_the_expected_length() {
        let compressed = deflate(&[7; 10]);
        assert_eq!(inflate_exact(&compressed, 10).unwrap(), vec![7; 10]);
        assert!(inflate_exact(&compressed, 9).is_err());
        assert!(inflate_exact(&compressed, 11).is_err());
        assert!(inflate_exact(b"lixo", 10).is_err());
    }

    #[test]
    fn missing_files_and_folders_are_not_errors() {
        let folder = Folder::new();
        assert!(read_optional(&folder.0.join("nada.bin")).unwrap().is_none());
        assert!(
            region_folders(&folder.0.join("nada"), "water")
                .unwrap()
                .is_empty()
        );
        assert!(matches!(
            read(&folder.0.join("nada.bin")),
            Err(DataError::Read { .. })
        ));
    }
}
