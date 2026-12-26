use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Copy)]
pub enum Step {
    Data,
    Device,
    Terrain,
    Streets,
    Buildings,
    SkyAndText,
}

const STEPS: [(Step, &str, u32); 6] = [
    (Step::Data, "Abrindo os dados", 4),
    (Step::Device, "Ligando a placa de vídeo", 6),
    (Step::Terrain, "Preparando o terreno e a água", 12),
    (Step::Streets, "Preparando as ruas", 26),
    (Step::Buildings, "Preparando os prédios", 50),
    (Step::SkyAndText, "Preparando o céu e os textos", 2),
];

#[derive(Default)]
pub struct Progress {
    done: AtomicU32,
}

impl Progress {
    pub fn finish(&self, step: Step) {
        self.done.fetch_or(1 << step as u32, Ordering::Release);
    }

    fn is_done(&self, step: Step) -> bool {
        self.done.load(Ordering::Acquire) & (1 << step as u32) != 0
    }

    pub fn fraction(&self) -> f64 {
        let total: u32 = STEPS.iter().map(|(_, _, weight)| weight).sum();
        let done: u32 = STEPS
            .iter()
            .filter(|(step, _, _)| self.is_done(*step))
            .map(|(_, _, weight)| weight)
            .sum();
        f64::from(done) / f64::from(total)
    }

    pub fn label(&self) -> &'static str {
        STEPS
            .iter()
            .find(|(step, _, _)| !self.is_done(*step))
            .map_or("Abrindo o mapa", |(_, label, _)| label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_goes_from_empty_to_full_and_names_the_missing_step() {
        let progress = Progress::default();
        assert_eq!(progress.fraction(), 0.0);
        assert_eq!(progress.label(), "Abrindo os dados");
        progress.finish(Step::Data);
        progress.finish(Step::Terrain);
        assert_eq!(progress.label(), "Ligando a placa de vídeo");
        for (step, _, _) in STEPS {
            progress.finish(step);
        }
        assert_eq!(progress.fraction(), 1.0);
    }
}
