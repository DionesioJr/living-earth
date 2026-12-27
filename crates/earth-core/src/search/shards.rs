use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Deserialize;

use super::SearchIndex;
use crate::data_file::{DataError, inflate, read_optional};

const SHORTEST_PREFIX: usize = 3;
const CACHED_SHARDS: usize = 8;
const MAXIMUM_BYTES: usize = 64 * 1024 * 1024;
const PACK: &str = "shards.bin";

#[derive(Deserialize)]
struct ShardMetadata {
    shards: HashMap<String, (u64, u32)>,
}

type Cached = VecDeque<(String, Arc<SearchIndex>)>;

pub(super) struct Shards {
    folder: PathBuf,
    spans: HashMap<String, (u64, u32)>,
    cache: Mutex<Cached>,
}

impl Shards {
    pub(super) fn open(folder: &Path) -> Result<Option<Self>, DataError> {
        let path = folder.join("metadata.json");
        let Some(content) = read_optional(&path)? else {
            return Ok(None);
        };
        let metadata: ShardMetadata =
            serde_json::from_slice(&content).map_err(|error| DataError::InvalidMetadata {
                path,
                detail: error.to_string(),
            })?;
        Ok(Some(Self {
            folder: folder.to_path_buf(),
            spans: metadata.shards,
            cache: Mutex::default(),
        }))
    }

    fn name_for(&self, query: &str) -> Option<String> {
        if query.chars().count() < SHORTEST_PREFIX {
            return None;
        }
        let padded = format!("{query} ");
        let ends = padded
            .char_indices()
            .map(|(start, letter)| start + letter.len_utf8())
            .skip(SHORTEST_PREFIX - 1);
        ends.filter(|end| self.spans.contains_key(&padded[..*end]))
            .last()
            .map(|end| padded[..end].to_owned())
    }

    fn read(&self, (offset, length): (u64, u32)) -> std::io::Result<Vec<u8>> {
        let mut pack = File::open(self.folder.join(PACK))?;
        pack.seek(SeekFrom::Start(offset))?;
        let mut content = vec![0; length as usize];
        pack.read_exact(&mut content)?;
        Ok(content)
    }

    pub(super) fn for_query(&self, query: &str) -> Option<Arc<SearchIndex>> {
        let name = self.name_for(query)?;
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, index)) = cache.iter().find(|(cached, _)| *cached == name) {
            return Some(index.clone());
        }
        let raw = self.read(*self.spans.get(&name)?).ok()?;
        let text = String::from_utf8(inflate(&raw, MAXIMUM_BYTES).ok()?).ok()?;
        let index = Arc::new(SearchIndex::parse(String::new(), text).ok()?);
        cache.push_back((name, index.clone()));
        if cache.len() > CACHED_SHARDS {
            cache.pop_front();
        }
        Some(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate};

    #[test]
    fn finds_in_the_shard_of_the_typed_prefix() {
        let folder = Folder::new();
        folder.write(
            "metadata.json",
            br#"{"attribution":"a","encoding":"zlib-tsv"}"#,
        );
        folder.write(
            "places.bin",
            &deflate(
                "Aldeia Grande\tPE\tcity\t9\t600\t-8.0\t-35.0\taldeia grande\tbrasil\n".as_bytes(),
            ),
        );
        let shard =
            deflate("Aldeia\tGoa, Índia\tvillage\t0\t200\t15.5\t73.9\taldeia\tindia\n".as_bytes());
        let spans = format!(r#"{{"shards":{{"ald":[0,{}]}}}}"#, shard.len());
        folder.write("world/metadata.json", spans.as_bytes());
        folder.write("world/shards.bin", &shard);
        let index = SearchIndex::open(&folder.0, &Default::default())
            .unwrap()
            .unwrap();
        let names: Vec<String> = index
            .find("aldeia", 10)
            .into_iter()
            .map(|found| found.name)
            .collect();
        assert_eq!(names, ["Aldeia", "Aldeia Grande"]);
        assert_eq!(index.find("al", 10).len(), 1);
    }
}
