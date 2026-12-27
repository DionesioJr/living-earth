use super::CityDetailsBlock;
use crate::layers::lamps::{Lamp, shine};

impl CityDetailsBlock {
    pub fn lamps(&self, exaggeration: f64) -> impl Iterator<Item = Lamp> + '_ {
        let [east, north, up] = self.axes.map(|axis| axis.as_dvec3());
        self.placements.iter().filter_map(move |placement| {
            let shine = shine(placement.kind)?;
            let [x, y, z] = placement.position.map(f64::from);
            let (sin, cos) = f64::from(placement.heading).sin_cos();
            let height = f64::from(placement.ground) * exaggeration + z + shine.height_m;
            let head = self.center
                + east * (x + sin * shine.forward_m)
                + north * (y + cos * shine.forward_m)
                + up * height;
            Some(Lamp {
                head,
                kind: placement.kind,
            })
        })
    }
}
