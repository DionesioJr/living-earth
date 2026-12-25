use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use earth_core::data_file::DataError;
use earth_core::landmarks::Landmarks;
use earth_core::search::{Found, SearchIndex};

pub const RESULT_LIMIT: usize = 10;

pub struct PlaceSearch {
    index: Option<SearchIndex>,
    incoming: Receiver<Result<Option<SearchIndex>, DataError>>,
    is_loading: bool,
    pub problem: Option<String>,
}

impl PlaceSearch {
    pub fn start(folder: PathBuf, regions: PathBuf) -> Self {
        let (sender, incoming) = channel();
        thread::spawn(move || {
            let index = Landmarks::load(&regions)
                .and_then(|landmarks| SearchIndex::open(&folder, &landmarks));
            sender.send(index)
        });
        Self {
            index: None,
            incoming,
            is_loading: true,
            problem: None,
        }
    }

    pub fn receive(&mut self) -> bool {
        if !self.is_loading {
            return false;
        }
        match self.incoming.try_recv() {
            Ok(Ok(index)) => self.index = index,
            Ok(Err(error)) => self.problem = Some(error.to_string()),
            Err(TryRecvError::Disconnected) => {
                self.problem = Some("A leitura da busca de lugares parou".to_owned());
            }
            Err(TryRecvError::Empty) => return false,
        }
        self.is_loading = false;
        true
    }

    pub fn is_loading(&self) -> bool {
        self.is_loading
    }

    pub fn attribution(&self) -> Option<&str> {
        self.index.as_ref().map(|index| index.attribution.as_str())
    }

    pub fn find(&self, text: &str) -> Vec<Found> {
        self.index
            .as_ref()
            .map_or_else(Vec::new, |index| index.find(text, RESULT_LIMIT))
    }

    pub fn unavailable(&self) -> Option<&'static str> {
        if self.is_loading {
            Some("Carregando a busca de lugares...")
        } else if self.index.is_none() {
            Some("Busca indisponível: falta o índice em data/places/search")
        } else {
            None
        }
    }
}
