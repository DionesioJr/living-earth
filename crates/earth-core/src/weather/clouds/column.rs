#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Genus {
    Stratus,
    Stratocumulus,
    Cumulus,
    Cumulonimbus,
    Altocumulus,
    Altostratus,
    Cirrus,
    Cirrocumulus,
    Cirrostratus,
}

impl Genus {
    pub fn name(self) -> &'static str {
        match self {
            Self::Stratus => "estratos",
            Self::Stratocumulus => "estratocúmulos",
            Self::Cumulus => "cúmulos",
            Self::Cumulonimbus => "cúmulos-nimbos",
            Self::Altocumulus => "altocúmulos",
            Self::Altostratus => "altostratos",
            Self::Cirrus => "cirros",
            Self::Cirrocumulus => "cirrocúmulos",
            Self::Cirrostratus => "cirrostratos",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sounding {
    pub low_cover: f64,
    pub middle_cover: f64,
    pub high_cover: f64,
    pub convective_cover: f64,
    pub cape: f64,
    pub lifted_index: f64,
    pub rain_mm_h: f64,
    pub ceiling_m: Option<f64>,
    pub low_base_m: Option<f64>,
    pub low_top_m: Option<f64>,
    pub convective_base_m: Option<f64>,
    pub convective_top_m: Option<f64>,
    pub middle_base_m: Option<f64>,
    pub middle_top_m: Option<f64>,
    pub high_base_m: Option<f64>,
    pub high_top_m: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub cover: f64,
    pub base_m: f64,
    pub top_m: f64,
    pub form: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    pub low: Layer,
    pub middle: Layer,
    pub high: Layer,
    pub darkness: f64,
}

impl Layer {
    fn blend(&self, other: &Self, part: f64) -> Self {
        let mix = |a: f64, b: f64| a + (b - a) * part;
        let weight = |mine: f64, theirs: f64| {
            let (a, b) = (self.cover * (1.0 - part), other.cover * part);
            if a + b > 1e-6 {
                (mine * a + theirs * b) / (a + b)
            } else {
                mix(mine, theirs)
            }
        };
        Self {
            cover: mix(self.cover, other.cover),
            base_m: weight(self.base_m, other.base_m),
            top_m: weight(self.top_m, other.top_m),
            form: weight(self.form, other.form),
        }
    }
}

impl Column {
    pub fn blend(&self, other: &Self, part: f64) -> Self {
        Self {
            low: self.low.blend(&other.low, part),
            middle: self.middle.blend(&other.middle, part),
            high: self.high.blend(&other.high, part),
            darkness: self.darkness + (other.darkness - self.darkness) * part,
        }
    }

    pub fn low_genus(&self) -> Genus {
        match self.low.form {
            form if form < 1.0 / 6.0 => Genus::Stratus,
            form if form < 0.5 => Genus::Stratocumulus,
            form if form < 5.0 / 6.0 => Genus::Cumulus,
            _ => Genus::Cumulonimbus,
        }
    }

    pub fn middle_genus(&self) -> Genus {
        if self.middle.form < 0.5 {
            Genus::Altocumulus
        } else {
            Genus::Altostratus
        }
    }

    pub fn high_genus(&self) -> Genus {
        match self.high.form {
            form if form < 0.25 => Genus::Cirrus,
            form if form < 0.75 => Genus::Cirrocumulus,
            _ => Genus::Cirrostratus,
        }
    }
}

fn smoothstep(from: f64, to: f64, value: f64) -> f64 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f64, b: f64, part: f64) -> f64 {
    a + (b - a) * part
}

pub fn column(air: &Sounding) -> Column {
    let instability = smoothstep(50.0, 500.0, air.cape)
        .max(smoothstep(1.0, -3.0, air.lifted_index))
        .max(smoothstep(0.02, 0.2, air.convective_cover));
    let storm = smoothstep(1.5, 6.0, air.rain_mm_h)
        * smoothstep(400.0, 1200.0, air.cape)
        * air
            .convective_top_m
            .map_or(0.0, |top| smoothstep(5_000.0, 9_000.0, top));
    Column {
        low: low_layer(air, instability, storm),
        middle: middle_layer(air, instability),
        high: high_layer(air, instability),
        darkness: smoothstep(0.05, 4.0, air.rain_mm_h),
    }
}

fn low_layer(air: &Sounding, instability: f64, storm: f64) -> Layer {
    let cover = air
        .low_cover
        .max(air.convective_cover * storm)
        .clamp(0.0, 1.0);
    let lifting = instability * (1.0 - smoothstep(0.65, 0.85, cover));
    let spread = smoothstep(0.35, 0.75, cover) * (1.0 - 0.5 * lifting);
    let sheet = smoothstep(0.75, 0.97, cover) * (1.0 - instability);
    let stratiform = mix(1.0 / 3.0, 0.0, sheet);
    let form = mix(mix(2.0 / 3.0, stratiform, spread), 1.0, storm);

    let measured = air
        .ceiling_m
        .filter(|ceiling| *ceiling < 3_500.0)
        .or(air.low_base_m)
        .or(air.convective_base_m)
        .unwrap_or(900.0);
    let base_m = measured.clamp(250.0, 3_000.0);

    let reported = air.low_top_m.map_or(0.0, |top| top - base_m);
    let convective = air.convective_top_m.map_or(0.0, |top| top - base_m);
    let flat = reported.clamp(250.0, 600.0);
    let heaped = convective
        .max(reported)
        .max(600.0 + 900.0 * instability)
        .min(500.0 + 2_800.0 * cover)
        .min(2_800.0);
    let tower = convective.clamp(4_000.0, 12_000.0);
    let thickness = if form <= 2.0 / 3.0 {
        mix(flat, heaped, smoothstep(1.0 / 3.0, 2.0 / 3.0, form))
    } else {
        mix(heaped, tower, (form - 2.0 / 3.0) * 3.0)
    };
    Layer {
        cover,
        base_m,
        top_m: base_m + thickness,
        form,
    }
}

fn middle_layer(air: &Sounding, instability: f64) -> Layer {
    let cover = air.middle_cover.clamp(0.0, 1.0);
    let form = smoothstep(0.55, 0.95, cover) * (1.0 - 0.6 * instability);
    let base_m = air.middle_base_m.unwrap_or(4_500.0).clamp(3_200.0, 7_000.0);
    let reported = air.middle_top_m.map_or(0.0, |top| top - base_m);
    let thickness = mix(
        reported.clamp(250.0, 500.0),
        reported.clamp(800.0, 2_000.0),
        form,
    );
    Layer {
        cover,
        base_m,
        top_m: base_m + thickness,
        form,
    }
}

fn high_layer(air: &Sounding, instability: f64) -> Layer {
    let cover = air.high_cover.clamp(0.0, 1.0);
    let veil = smoothstep(0.65, 0.95, cover);
    let grains = 0.5 * smoothstep(0.3, 0.5, cover) * instability;
    let form = mix(grains, 1.0, veil);
    let base_m = air.high_base_m.unwrap_or(10_000.0).clamp(7_000.0, 15_000.0);
    let thickness = air
        .high_top_m
        .map_or(800.0, |top| (top - base_m).clamp(400.0, 2_000.0));
    Layer {
        cover,
        base_m,
        top_m: base_m + thickness,
        form,
    }
}
