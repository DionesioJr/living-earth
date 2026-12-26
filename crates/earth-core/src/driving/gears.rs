const TOP_OF_GEAR_M_S: [f64; 5] = [11.0, 19.0, 28.0, 37.0, 47.0];
const SHIFT_UP_SHARE: f64 = 0.85;
const SHIFT_DOWN_SHARE: f64 = 0.6;
const STOPPED_M_S: f64 = 0.1;
const IDLE_RPM: f64 = 850.0;
const RPM_SPAN: f64 = 5_600.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gear {
    #[default]
    Neutral,
    Reverse,
    Forward(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gearbox {
    pub gear: Gear,
    pub rpm: f64,
}

impl Gear {
    pub fn label(self) -> String {
        match self {
            Self::Neutral => "N".to_owned(),
            Self::Reverse => "R".to_owned(),
            Self::Forward(number) => format!("{number}ª"),
        }
    }
}

impl Gearbox {
    pub(super) fn follow(&mut self, speed_m_s: f64) {
        let speed = speed_m_s.abs();
        let (gear, top) = if speed < STOPPED_M_S {
            (Gear::Neutral, TOP_OF_GEAR_M_S[0])
        } else if speed_m_s < 0.0 {
            (Gear::Reverse, TOP_OF_GEAR_M_S[0])
        } else {
            let mut index = match self.gear {
                Gear::Forward(number) => usize::from(number) - 1,
                _ => 0,
            };
            while index + 1 < TOP_OF_GEAR_M_S.len()
                && speed > TOP_OF_GEAR_M_S[index] * SHIFT_UP_SHARE
            {
                index += 1;
            }
            while index > 0 && speed < TOP_OF_GEAR_M_S[index - 1] * SHIFT_DOWN_SHARE {
                index -= 1;
            }
            (Gear::Forward(index as u8 + 1), TOP_OF_GEAR_M_S[index])
        };
        self.gear = gear;
        self.rpm = IDLE_RPM + RPM_SPAN * (speed / top).min(1.0);
    }
}
