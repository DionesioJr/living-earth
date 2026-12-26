use std::collections::{HashMap, HashSet};

use earth_core::vector_tiles::{Street, StreetClass};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Grade,
    Change,
    Meeting,
    Overlap,
    Edge,
    Cover,
}

#[derive(Clone)]
pub struct Finding {
    kind: Kind,
    size: f64,
    latitude: f64,
    longitude: f64,
    class: StreetClass,
    bridge: bool,
    name: String,
}

impl Finding {
    pub fn new(kind: Kind, size: f64, latitude: f64, longitude: f64, street: &Street) -> Self {
        Self {
            kind,
            size,
            latitude,
            longitude,
            class: street.class,
            bridge: street.bridge,
            name: street
                .name
                .clone()
                .unwrap_or_else(|| format!("via {}", street.id)),
        }
    }

    fn cause(&self) -> &'static str {
        match (self.kind, self.bridge) {
            (Kind::Grade, true) | (Kind::Change, true) => "ponte: rampa ou quebra do tabuleiro",
            (Kind::Grade, false) => "relevo íngreme ou degrau do modelo de terreno",
            (Kind::Change, false) => "quebra do greide (terreno em degraus de 1 m)",
            (Kind::Meeting, true) => "ponte cortada em trechos",
            (Kind::Meeting, false) => "alturas diferentes no mesmo nó",
            (Kind::Overlap, _) => "pistas sobrepostas em alturas diferentes",
            (Kind::Edge, _) if self.size > 0.0 => "degrau escuro na borda (encosta)",
            (Kind::Edge, _) => "terreno acima da borda (encosta)",
            (Kind::Cover, _) => "terreno cobre o asfalto",
        }
    }

    fn weight(&self) -> f64 {
        match self.kind {
            Kind::Grade => (self.size - 0.15).max(0.0) * 3.0,
            Kind::Change => self.size * 20.0,
            Kind::Meeting | Kind::Overlap => self.size * 4.0,
            Kind::Edge => self.size.abs() - 0.15,
            Kind::Cover => self.size,
        }
    }
}

type Level = (bool, i32);

#[derive(Default)]
pub struct Totals {
    pub uncovered: usize,
    grades: Vec<f64>,
    changes: Vec<f64>,
    edges: Vec<f64>,
    covers: Vec<f64>,
    overlaps: Vec<f64>,
    ends: HashMap<([u64; 2], Level), (f64, f64, Finding)>,
    steep: HashMap<String, (f64, f64)>,
    worst: Vec<Finding>,
}

impl Totals {
    fn keep(&mut self, finding: Finding) {
        if finding.weight() > 0.05 {
            self.worst.push(finding);
            if self.worst.len() > 6_000 {
                self.trim(2_000);
            }
        }
    }

    fn trim(&mut self, count: usize) {
        self.worst.sort_by(|a, b| b.weight().total_cmp(&a.weight()));
        let mut seen = HashSet::new();
        self.worst.retain(|finding| {
            let cell = (
                (finding.latitude * 1_000.0) as i64,
                (finding.longitude * 1_000.0) as i64,
                finding.kind as u8,
            );
            seen.insert(cell)
        });
        self.worst.truncate(count);
    }

    pub fn grade(&mut self, finding: Finding, length: f64) {
        self.grades.push(finding.size);
        let total = self
            .steep
            .entry(format!("{:?}", finding.class))
            .or_default();
        total.1 += length;
        if finding.size > 0.15 {
            total.0 += length;
            self.keep(finding);
        }
    }

    pub fn change(&mut self, finding: Finding) {
        self.changes.push(finding.size);
        self.keep(finding);
    }

    pub fn edge(&mut self, finding: Finding) {
        self.edges.push(finding.size);
        self.keep(finding);
    }

    pub fn cover(&mut self, finding: Finding) {
        self.covers.push(finding.size);
        self.keep(finding);
    }

    pub fn overlap(&mut self, finding: Finding) {
        self.overlaps.push(finding.size);
        self.keep(finding);
    }

    pub fn end(&mut self, [longitude, latitude]: [f64; 2], level: Level, finding: Finding) {
        let height = finding.size;
        let key = ([longitude.to_bits(), latitude.to_bits()], level);
        let entry = self.ends.entry(key).or_insert((height, height, finding));
        entry.0 = entry.0.min(height);
        entry.1 = entry.1.max(height);
    }

    pub fn merge(&mut self, other: Self) {
        self.uncovered += other.uncovered;
        self.grades.extend(other.grades);
        self.changes.extend(other.changes);
        self.edges.extend(other.edges);
        self.covers.extend(other.covers);
        self.overlaps.extend(other.overlaps);
        for (key, (low, high, finding)) in other.ends {
            let entry = self.ends.entry(key).or_insert((low, high, finding));
            entry.0 = entry.0.min(low);
            entry.1 = entry.1.max(high);
        }
        for (class, (steep, all)) in other.steep {
            let total = self.steep.entry(class).or_default();
            total.0 += steep;
            total.1 += all;
        }
        self.worst.extend(other.worst);
        self.trim(2_000);
    }

    pub fn print(mut self, tiles: usize) {
        println!(
            "blocos: {tiles}, {} fora da cobertura do relevo (sem medida contra o terreno)",
            self.uncovered
        );
        let mut meetings = Vec::new();
        for (low, high, finding) in std::mem::take(&mut self.ends).into_values() {
            let mut finding = finding;
            finding.size = high - low;
            meetings.push(finding.size);
            self.keep(finding);
        }
        distribution(
            "salto no mesmo nó, pontas de vias e blocos (m)",
            meetings,
            &[0.02, 0.1, 0.5],
        );
        distribution(
            "salto entre pistas sobrepostas (m)",
            self.overlaps.clone(),
            &[0.02, 0.1, 0.5],
        );
        distribution("rampa (m/m)", self.grades.clone(), &[0.08, 0.15, 0.25]);
        distribution(
            "mudança de rampa por metro (1/m)",
            self.changes.clone(),
            &[0.002, 0.01, 0.05],
        );
        distribution(
            "borda da pista acima do terreno (m)",
            self.edges.clone(),
            &[0.15, 0.35, 1.0],
        );
        distribution(
            "borda da pista abaixo do terreno (m)",
            self.edges.iter().map(|value| -value).collect(),
            &[0.15, 0.35, 1.0],
        );
        distribution(
            "terreno acima do asfalto no eixo (m)",
            self.covers.clone(),
            &[0.0, 0.1, 0.5],
        );
        println!("rampa acima de 15% por classe (km / km total):");
        let mut classes: Vec<_> = self.steep.iter().collect();
        classes.sort_by(|a, b| a.0.cmp(b.0));
        for (class, (steep, all)) in classes {
            println!("  {class}: {:.2} / {:.1}", steep / 1000.0, all / 1000.0);
        }
        self.trim(2_000);
        println!("30 piores lugares (até 5 por causa):");
        let mut shown: HashMap<&str, usize> = HashMap::new();
        let mut count = 0;
        for finding in &self.worst {
            let used = shown.entry(finding.cause()).or_default();
            if *used >= 5 || count >= 30 {
                continue;
            }
            *used += 1;
            count += 1;
            println!(
                "  {:.7} {:.7} {:.3} {} | {} ({:?})",
                finding.latitude,
                finding.longitude,
                finding.size,
                finding.cause(),
                finding.name,
                finding.class,
            );
        }
    }
}

fn distribution(title: &str, mut values: Vec<f64>, limits: &[f64]) {
    values.sort_by(f64::total_cmp);
    let count = values.len().max(1);
    let at = |share: f64| values.get(((count - 1) as f64 * share) as usize).copied();
    print!(
        "{title}: n={} mediana={:.4} p95={:.4} p99={:.4} máx={:.3}",
        values.len(),
        at(0.5).unwrap_or(0.0),
        at(0.95).unwrap_or(0.0),
        at(0.99).unwrap_or(0.0),
        at(1.0).unwrap_or(0.0),
    );
    for limit in limits {
        let over = values.len() - values.partition_point(|value| value <= limit);
        print!(
            " | >{limit}: {over} ({:.2}%)",
            100.0 * over as f64 / count as f64
        );
    }
    println!();
}
