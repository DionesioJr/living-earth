use super::super::style::{Balcony, Fill, Opening as Kind, WindowCrown};
use super::super::{FacadeStyle, StyleBook};
use super::plan::{Head, JOINERY, Opening, Paint, Plan, STONE, TRIM};
use super::walls::ReliefWall;

pub(super) fn lay_out(plan: &mut Plan, wall: &ReliefWall, styles: &StyleBook) {
    let style = styles.get(((wall.data() >> 3) & 63) as u16);
    let height = wall.height_m();
    let length = wall.length_m();
    let parapet = style.parapet_m as f32;
    let stretch = (height - parapet).max(1.0) / (style.nominal_height_m() as f32).max(1.0);
    let bay = style.bay_m as f32;
    let count = (length / bay + 0.5).floor().max(1.0) as u32;
    let cell = length / count as f32;
    let mut bottom = 0.0;
    for (level, floor) in style.floors.iter().enumerate() {
        let storey_bottom = bottom as f32 * stretch;
        let storey = floor.height_m as f32 * stretch;
        bottom += floor.height_m;
        if floor.opening == Kind::None {
            continue;
        }
        let centre_width = floor.centre_width_m as f32;
        let has_centre = centre_width > 0.0 && length > centre_width + 0.6;
        let mut has_placed_centre = false;
        for column in 0..count {
            let cell_centre = (column as f32 + 0.5) * cell;
            let mut centre = cell_centre;
            let mut half = (floor.width_m as f32 * 0.5).min(cell * 0.44);
            let is_centre = has_centre
                && (cell_centre - length * 0.5).abs() < (centre_width + cell) * 0.5 - 0.05;
            if is_centre {
                if has_placed_centre {
                    continue;
                }
                has_placed_centre = true;
                centre = length * 0.5;
                half = centre_width * 0.5;
            }
            if floor.opening == Kind::Ribbon {
                half = cell * 0.5 - 0.02;
            }
            if length <= half * 2.0 + 0.2 {
                continue;
            }
            let sill = floor.sill_m as f32 * stretch;
            let top = (floor.top_m as f32 * stretch).min(storey - 0.18);
            let mut opening = Opening::new(
                [centre - half, centre + half],
                [storey_bottom + sill.max(0.03), storey_bottom + top],
                if floor.fill == Fill::Void { 0.55 } else { 0.24 },
            );
            opening.head = match floor.opening {
                Kind::Arch => Head::Round,
                Kind::Segment => Head::Segment,
                _ => Head::Flat,
            };
            opening.reveal = paint(style.trim.0);
            if matches!(floor.fill, Fill::Door | Fill::Shutter) {
                opening.back = JOINERY;
            }
            if opening.v[1] > height - parapet + 0.02 || !plan.open(opening) {
                continue;
            }
            dress(
                plan,
                style,
                &opening,
                floor.opening,
                floor.fill,
                floor.crown,
                floor.balcony,
                sill,
            );
        }
        if style.pilasters && level > 0 {
            for column in 0..=count {
                let at = column as f32 * cell;
                let u = [at - 0.15, at + 0.15];
                let is_clear = plan
                    .openings
                    .iter()
                    .all(|opening| opening.u[1] <= u[0] || opening.u[0] >= u[1]);
                if is_clear {
                    plan.ledge(
                        u,
                        [storey_bottom + 0.1, storey_bottom + storey - 0.16],
                        0.07,
                        paint(style.trim.0),
                    );
                }
            }
        }
    }
    if parapet > 0.0 {
        plan.band(
            [height - 0.14, height + 0.012],
            0.11,
            STONE,
            paint(style.trim.0),
        );
    }
    if style.plinth_m > 0.0 {
        plinth(plan, style, wall);
    }
}

#[allow(clippy::too_many_arguments)]
fn dress(
    plan: &mut Plan,
    style: &FacadeStyle,
    opening: &Opening,
    kind: Kind,
    fill: Fill,
    crown: WindowCrown,
    balcony: Balcony,
    sill: f32,
) {
    let [u0, u1] = opening.u;
    let [v0, v1] = opening.v;
    let trim = paint(style.trim.0);
    let frame = paint(style.frame.0);
    let spring = match opening.head {
        Head::Round => v1 - (u1 - u0) / 2.0,
        Head::Segment => v1 - (u1 - u0) * 0.15,
        Head::Flat => v0 + (v1 - v0) * 0.74,
    };
    if fill == Fill::Door || fill == Fill::Shutter {
        plan.leaves(opening, spring, fill == Fill::Shutter, frame);
        plan.inside(
            opening,
            [u0, u1],
            [spring - 0.035, spring + 0.035],
            TRIM,
            frame,
        );
    }
    if fill == Fill::Glass {
        let middle = (u0 + u1) / 2.0;
        plan.inside(opening, [u0, u0 + 0.055], [v0, spring], TRIM, frame);
        plan.inside(opening, [u1 - 0.055, u1], [v0, spring], TRIM, frame);
        plan.inside(opening, [u0, u1], [v0, v0 + 0.07], TRIM, frame);
        plan.inside(
            opening,
            [u0, u1],
            [spring - 0.035, spring + 0.035],
            TRIM,
            frame,
        );
        plan.inside(
            opening,
            [middle - 0.03, middle + 0.03],
            [v0, spring],
            TRIM,
            frame,
        );
    }
    if kind == Kind::Ribbon {
        return;
    }
    if sill > 0.3 && balcony == Balcony::None {
        plan.ledge([u0 - 0.12, u1 + 0.12], [v0 - 0.11, v0], 0.12, trim);
    }
    if crown != WindowCrown::None {
        let low = v1 + 0.2;
        plan.ledge([u0 - 0.2, u1 + 0.2], [low, low + 0.09], 0.13, trim);
        plan.ledge([u0 - 0.03, u1 + 0.03], [low + 0.09, low + 0.2], 0.08, trim);
    }
}

fn plinth(plan: &mut Plan, style: &FacadeStyle, wall: &ReliefWall) {
    let top = style.plinth_m as f32;
    let color = paint(style.plinth.0);
    let mut left = wall.span[0];
    let mut doors: Vec<[f32; 2]> = plan
        .openings
        .iter()
        .filter(|opening| opening.v[0] < top)
        .map(|opening| opening.u)
        .collect();
    doors.sort_by(|a, b| a[0].total_cmp(&b[0]));
    doors.push([wall.span[1], wall.span[1]]);
    for [start, end] in doors {
        plan.ledge([left, start], [-0.1, top], 0.05, color);
        left = end;
    }
}

fn paint(channels: [u8; 3]) -> Paint {
    Paint::Linear(channels.map(|channel| {
        let value = f32::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }))
}
