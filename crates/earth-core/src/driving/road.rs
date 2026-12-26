use glam::DVec2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Surface {
    #[default]
    Asphalt,
    Setts,
    Earth,
    OffStreet,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Ground {
    pub height_m: f64,
    pub surface: Surface,
}

pub trait Road {
    fn ground(&self, at: DVec2, feet: f64) -> Ground;

    fn contact(&self, at: DVec2, from: DVec2, feet: f64, radius: f64) -> Option<DVec2>;

    fn is_water(&self, at: DVec2) -> bool;
}

pub(super) struct Grip {
    pub traction: f64,
    pub rolling: f64,
    pub top_speed_m_s: f64,
}

impl Surface {
    pub(super) fn grip(self) -> Grip {
        let (traction, rolling, top_speed_m_s) = match self {
            Self::Asphalt => (1.0, 0.013, f64::INFINITY),
            Self::Setts => (0.8, 0.022, f64::INFINITY),
            Self::Earth => (0.6, 0.04, 22.0),
            Self::OffStreet => (0.6, 0.08, 11.0),
        };
        Grip {
            traction,
            rolling,
            top_speed_m_s,
        }
    }
}
