const HOUSE_KIND: u16 = 4;

pub(super) const IRON_FENCE_FINISH: u16 = 1;
pub(super) const STONE_FINISH: u16 = 3;
pub(super) const YARD_FLOOR_FINISH: u16 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    Front,
    Side,
    Back,
    Blind,
    Shop,
    Plain,
    Gate,
    Roof,
}

pub(super) fn house_code(role: Role, finish: u16, floors_bits: u16, seed: u32) -> u16 {
    HOUSE_KIND
        | (role as u16) << 3
        | finish << 6
        | floors_bits << 8
        | ((seed >> 8) as u16 & 63) << 10
}
