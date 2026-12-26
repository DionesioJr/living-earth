use serde::Deserialize;

use crate::buildings::SurfaceColor;
use crate::vector_tiles::LongitudeLatitude;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    Matte,
    Room,
    Glass,
    Water,
    Plants,
    Planks,
    Soffit,
    Sign,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    Near,
    Middle,
    #[default]
    Far,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ColumnForm {
    Straight,
    V,
    Y,
    Tree,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Facing {
    #[serde(rename = "+u")]
    UpU,
    #[serde(rename = "-u")]
    DownU,
    #[serde(rename = "+v")]
    UpV,
    #[serde(rename = "-v")]
    DownV,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Shape {
    Box {
        u: [f64; 2],
        v: [f64; 2],
        z: [f64; 2],
    },
    Loft {
        bottom: Vec<[f64; 2]>,
        top: Vec<[f64; 3]>,
        z: f64,
    },
    Drum {
        at: [f64; 2],
        radius: [f64; 2],
        z: [f64; 2],
        sides: u32,
    },
    Grid {
        u: [f64; 2],
        face: f64,
        depth: f64,
        z: f64,
        rows: u32,
        row_height: f64,
        cell_width: f64,
        fin: f64,
        slab: f64,
        glass: SurfaceColor,
        rail: SurfaceColor,
    },
    Columns {
        at: Vec<[f64; 2]>,
        form: ColumnForm,
        z: [f64; 2],
        radius: f64,
        #[serde(default)]
        spread: f64,
    },
    Glazing {
        from: [f64; 2],
        to: [f64; 2],
        z: [f64; 2],
        bay: f64,
        frame: SurfaceColor,
    },
    Slats {
        u: [f64; 2],
        v: [f64; 2],
        z: [f64; 2],
        count: u32,
        width: f64,
    },
    Rail {
        path: Vec<[f64; 2]>,
        z: f64,
        height: f64,
        frame: SurfaceColor,
    },
    Walkway {
        path: Vec<[f64; 2]>,
        width: f64,
        z: [f64; 2],
    },
    Sign {
        text: String,
        at: [f64; 3],
        facing: Facing,
        height: f64,
        stroke: f64,
    },
}

#[derive(Clone, Debug, Deserialize)]
pub struct Part {
    pub material: Material,
    pub color: SurfaceColor,
    #[serde(default)]
    pub reach: Reach,
    #[serde(default)]
    pub is_solid: bool,
    #[serde(default)]
    pub is_floating: bool,
    #[serde(default)]
    pub lean: f64,
    #[serde(flatten)]
    pub shape: Shape,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Remarkable {
    pub name: String,
    pub anchor: LongitudeLatitude,
    pub heading: f64,
    pub base_m: f64,
    #[serde(default)]
    pub replaces: Vec<String>,
    pub parts: Vec<Part>,
}
