use earth_core::buildings::UNKNOWN_HEIGHT_M;

use super::Viewer;
use crate::format;

impl Viewer {
    pub(super) fn heights_text(&self) -> String {
        let (latitude, longitude) = self.camera.focus();
        let is_estimated = self.buildings.source().metadata().any(|metadata| {
            metadata.contains(latitude, longitude) && metadata.estimated_heights.is_some()
        });
        if is_estimated {
            "Onde não há medição, a altura dos prédios é estimada".to_owned()
        } else {
            let height = format::number(UNKNOWN_HEIGHT_M, 0);
            format!("Prédios em cinza: sem altura na fonte, marcados com {height} m")
        }
    }
}
