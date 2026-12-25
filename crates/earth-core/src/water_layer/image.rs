use super::WATER_TEXELS;

#[derive(Debug, PartialEq)]
pub struct WaterImage {
    pub size: usize,
    pub mips: Vec<Vec<u8>>,
}

impl WaterImage {
    pub fn uniform(inland: u8, sea: u8) -> Self {
        Self {
            size: 1,
            mips: vec![vec![inland, sea]],
        }
    }

    pub fn has_inland_water(&self) -> bool {
        self.mips[0].iter().step_by(2).any(|inland| *inland > 0)
    }

    pub(super) fn from_channels(inland: &[f32], sea: &[u8]) -> Self {
        let is_uniform = sea.iter().all(|value| *value == sea[0]);
        if is_uniform && inland.iter().all(|value| *value <= 0.0) {
            return Self::uniform(0, sea[0]);
        }
        let base: Vec<u8> = inland
            .iter()
            .zip(sea)
            .flat_map(|(inland, sea)| [(inland.clamp(0.0, 1.0) * 255.0).round() as u8, *sea])
            .collect();
        let mut mips = vec![base];
        let mut size = WATER_TEXELS;
        while size > 1 {
            let finer = &mips[mips.len() - 1];
            let half = size / 2;
            let coarser = (0..half * half * 2)
                .map(|index| {
                    let (texel, channel) = (index / 2, index % 2);
                    let (column, row) = (texel % half * 2, texel / half * 2);
                    let at = |right: usize, down: usize| {
                        u32::from(finer[((row + down) * size + column + right) * 2 + channel])
                    };
                    ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8
                })
                .collect();
            mips.push(coarser);
            size = half;
        }
        Self {
            size: WATER_TEXELS,
            mips,
        }
    }
}
