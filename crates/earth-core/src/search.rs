mod landmark_lines;
mod matching;
mod shards;

use std::path::Path;

use serde::Deserialize;

use crate::data_file::{DataError, inflate, read, read_optional};
use crate::landmarks::{LandmarkKind, Landmarks};
use shards::Shards;

pub use matching::normalize;

const FIELDS: usize = 9;
const MAXIMUM_BYTES: usize = 128 * 1024 * 1024;
const ENCODING: &str = "zlib-tsv";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoundKind {
    Continent,
    Country,
    Territory,
    State,
    City,
    Locality,
    Neighbourhood,
    Ocean,
    Sea,
    Island,
    Beach,
    Peak,
    Station,
    Village,
    Bay,
    Park,
    Airport,
    Landmark(LandmarkKind),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub region: String,
    pub kind: FoundKind,
    pub population: u64,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Deserialize)]
struct SearchMetadata {
    attribution: String,
    encoding: String,
}

#[derive(Clone, Copy)]
struct Span {
    start: u32,
    end: u32,
}

struct Entry {
    line: Span,
    keys: Span,
    context: Span,
    score: u16,
}

struct Word {
    text: Span,
    entry: u32,
}

pub struct SearchIndex {
    pub attribution: String,
    text: String,
    entries: Vec<Entry>,
    words: Vec<Word>,
    shards: Option<Box<Shards>>,
}

impl FoundKind {
    fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "continent" => Self::Continent,
            "country" => Self::Country,
            "territory" => Self::Territory,
            "state" => Self::State,
            "city" => Self::City,
            "locality" => Self::Locality,
            "neighbourhood" => Self::Neighbourhood,
            "ocean" => Self::Ocean,
            "sea" => Self::Sea,
            "island" => Self::Island,
            "beach" => Self::Beach,
            "peak" => Self::Peak,
            "station" => Self::Station,
            "village" => Self::Village,
            "bay" => Self::Bay,
            "park" => Self::Park,
            "airport" => Self::Airport,
            _ => return LandmarkKind::from_code(code).map(Self::Landmark),
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Continent => "continente",
            Self::Country => "país",
            Self::Territory => "território",
            Self::State => "estado",
            Self::City => "cidade",
            Self::Locality => "localidade",
            Self::Neighbourhood => "bairro",
            Self::Ocean => "oceano",
            Self::Sea => "mar",
            Self::Island => "ilha",
            Self::Beach => "praia",
            Self::Peak => "pico",
            Self::Station => "estação",
            Self::Village => "vila",
            Self::Bay => "baía",
            Self::Park => "parque",
            Self::Airport => "aeroporto",
            Self::Landmark(kind) => kind.word(),
        }
    }
}

impl Span {
    fn of(text: &str, part: &str) -> Self {
        let start = part.as_ptr() as usize - text.as_ptr() as usize;
        Self {
            start: start as u32,
            end: (start + part.len()) as u32,
        }
    }

    fn read(self, text: &str) -> &str {
        &text[self.start as usize..self.end as usize]
    }
}

impl SearchIndex {
    pub fn open(folder: &Path, landmarks: &Landmarks) -> Result<Option<Self>, DataError> {
        let path = folder.join("metadata.json");
        let Some(content) = read_optional(&path)? else {
            return Ok(None);
        };
        let metadata: SearchMetadata =
            serde_json::from_slice(&content).map_err(|error| DataError::InvalidMetadata {
                path: path.clone(),
                detail: error.to_string(),
            })?;
        if metadata.encoding != ENCODING {
            return Err(DataError::InvalidMetadata {
                path,
                detail: format!("codificação desconhecida: {}", metadata.encoding),
            });
        }
        let path = folder.join("places.bin");
        let invalid = |detail| DataError::InvalidContent {
            path: path.clone(),
            detail,
        };
        let raw = inflate(&read(&path)?, MAXIMUM_BYTES).map_err(invalid)?;
        let mut text = String::from_utf8(raw).map_err(|error| invalid(error.to_string()))?;
        landmark_lines::append(&mut text, landmarks);
        let attribution = std::iter::once(metadata.attribution)
            .chain(landmarks.attributions.iter().cloned())
            .collect::<Vec<_>>()
            .join("; ");
        let mut index = Self::parse(attribution, text).map_err(invalid)?;
        index.shards = Shards::open(&folder.join("world"))?.map(Box::new);
        Ok(Some(index))
    }

    fn parse(attribution: String, text: String) -> Result<Self, String> {
        let mut entries = Vec::new();
        let mut words = Vec::new();
        for line in text.lines() {
            let invalid = || format!("linha inválida: {line}");
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() != FIELDS || FoundKind::from_code(fields[2]).is_none() {
                return Err(invalid());
            }
            let entry = entries.len() as u32;
            words.extend(matching::words(fields[7]).map(|word| Word {
                text: Span::of(&text, word),
                entry,
            }));
            entries.push(Entry {
                line: Span::of(&text, line),
                keys: Span::of(&text, fields[7]),
                context: Span::of(&text, fields[8]),
                score: fields[4].parse().map_err(|_| invalid())?,
            });
        }
        let words = sorted(words, &text);
        Ok(Self {
            attribution,
            text,
            entries,
            words,
            shards: None,
        })
    }

    fn found(&self, entry: &Entry) -> Option<Found> {
        let mut fields = entry.line.read(&self.text).split('\t');
        let name = fields.next()?.to_owned();
        let region = fields.next()?.to_owned();
        let kind = FoundKind::from_code(fields.next()?)?;
        let population = fields.next()?.parse().ok()?;
        let mut coordinates = fields.skip(1).map(str::parse);
        Some(Found {
            name,
            region,
            kind,
            population,
            latitude: coordinates.next()?.ok()?,
            longitude: coordinates.next()?.ok()?,
        })
    }
}

fn sorted(words: Vec<Word>, text: &str) -> Vec<Word> {
    let head = |word: &Word| {
        let mut bytes = [0; 8];
        for (byte, letter) in bytes.iter_mut().zip(word.text.read(text).bytes()) {
            *byte = letter;
        }
        u64::from_be_bytes(bytes)
    };
    let mut keyed: Vec<(u64, Word)> = words.into_iter().map(|word| (head(&word), word)).collect();
    keyed.sort_unstable_by(|(a_head, a), (b_head, b)| {
        a_head
            .cmp(b_head)
            .then_with(|| a.text.read(text).cmp(b.text.read(text)))
    });
    keyed.into_iter().map(|(_, word)| word).collect()
}

#[cfg(test)]
mod tests;
