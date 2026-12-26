use glam::DVec2;

use super::super::builder::{Builder, Color, PLAIN, ring};
use super::{PropKind, at, block, column};

const IRON: Color = [0.022, 0.045, 0.035];
const PILLAR: Color = [0.55, 0.50, 0.39];
const CREAM: Color = [0.62, 0.56, 0.40];
const ROOF: Color = [0.28, 0.085, 0.04];
const RED: Color = [0.48, 0.035, 0.02];
const YELLOW: Color = [0.70, 0.45, 0.015];
const BLUE: Color = [0.02, 0.13, 0.42];
const GREY: Color = [0.30, 0.31, 0.32];
const WHITE: Color = [0.78, 0.77, 0.72];
const ORANGE: Color = [0.55, 0.16, 0.01];
const STONE: Color = [0.33, 0.33, 0.30];
const BRONZE: Color = [0.07, 0.10, 0.075];
const POOL: Color = [0.025, 0.09, 0.17];
const VERDIGRIS: Color = [0.10, 0.22, 0.14];
const BARK: Color = [0.17, 0.135, 0.11];
const LEAVES: Color = [0.045, 0.115, 0.028];

fn beam(
    builder: &mut Builder,
    start: [f64; 3],
    end: [f64; 3],
    width: f64,
    depth: f64,
    color: Color,
) {
    let ends = [start, end].map(|[x, y, z]| at(x, y, z));
    builder.beam(ends, width, depth, color, PLAIN);
}

fn disc(builder: &mut Builder, height: [f64; 2], radius: f64, sides: usize, color: Color) {
    builder.prism(
        &ring(DVec2::ZERO, radius, sides),
        at(0.0, 0.0, 0.0),
        height,
        color,
        PLAIN,
    );
}

fn gate(builder: &mut Builder) {
    for x in [-1.6, 1.6] {
        block(builder, [x, 0.0], [0.34, 0.34], [0.0, 2.3], PILLAR);
        block(builder, [x, 0.0], [0.46, 0.46], [2.3, 2.45], STONE);
        for index in 1..6 {
            let y = -f64::from(index) * 0.24;
            block(builder, [x, y], [0.04, 0.04], [0.15, 1.75], IRON);
        }
        for height in [0.3, 1.55] {
            beam(
                builder,
                [x, -0.1, height],
                [x, -1.35, height],
                0.05,
                0.06,
                IRON,
            );
        }
    }
}

fn gazebo(builder: &mut Builder) {
    for (x, y) in [(-1.6, -1.6), (1.6, -1.6), (1.6, 1.6), (-1.6, 1.6)] {
        column(builder, [x, y], [0.0, 2.6], 0.09, PILLAR);
    }
    for (index, width) in (0_i32..).zip([4.2, 3.2, 2.1, 1.0]) {
        let base = 2.6 + f64::from(index) * 0.28;
        block(
            builder,
            [0.0, 0.0],
            [width, width],
            [base, base + 0.28],
            ROOF,
        );
    }
}

fn bandstand(builder: &mut Builder) {
    disc(builder, [0.0, 0.9], 3.7, 8, PILLAR);
    disc(builder, [0.9, 1.0], 4.0, 8, STONE);
    let corners = ring(DVec2::ZERO, 3.5, 8);
    for (index, corner) in corners.iter().enumerate() {
        column(builder, [corner.x, corner.y], [1.0, 4.1], 0.09, IRON);
        let next = corners[(index + 1) % corners.len()];
        if index != 5 {
            beam(
                builder,
                [corner.x, corner.y, 1.85],
                [next.x, next.y, 1.85],
                0.08,
                0.07,
                IRON,
            );
            for share in [0.25, 0.5, 0.75] {
                let post = corner.lerp(next, share);
                column(builder, [post.x, post.y], [1.0, 1.85], 0.03, IRON);
            }
        }
    }
    disc(builder, [4.1, 4.4], 4.0, 8, CREAM);
    for (index, radius) in (0_i32..).zip([3.9, 3.0, 2.0, 1.0]) {
        let base = 4.4 + f64::from(index) * 0.32;
        disc(builder, [base, base + 0.32], radius, 8, IRON);
    }
    column(builder, [0.0, 0.0], [5.68, 6.5], 0.07, IRON);
}

fn swing(builder: &mut Builder, centre: f64) {
    for x in [-1.6, 1.6] {
        for y in [-0.9, 0.9] {
            beam(
                builder,
                [centre + x, y, 0.0],
                [centre + x, 0.0, 2.3],
                0.09,
                0.09,
                BLUE,
            );
        }
    }
    beam(
        builder,
        [centre - 1.65, 0.0, 2.25],
        [centre + 1.65, 0.0, 2.25],
        0.11,
        0.11,
        BLUE,
    );
    for x in [-0.6, 0.6] {
        for chain in [-0.22, 0.22] {
            column(
                builder,
                [centre + x + chain, 0.0],
                [0.55, 2.25],
                0.015,
                GREY,
            );
        }
        block(builder, [centre + x, 0.0], [0.5, 0.2], [0.5, 0.56], RED);
    }
}

fn playground(builder: &mut Builder) {
    swing(builder, -2.6);
    for x in [1.2, 2.4] {
        for y in [1.0, 2.2] {
            column(builder, [x, y], [0.0, 2.6], 0.07, RED);
        }
    }
    block(builder, [1.8, 1.6], [1.4, 1.4], [1.3, 1.42], YELLOW);
    block(builder, [1.8, 1.6], [1.6, 1.6], [2.6, 2.72], BLUE);
    beam(
        builder,
        [1.8, 0.9, 1.3],
        [1.8, -1.6, 0.25],
        0.6,
        0.07,
        YELLOW,
    );
    for index in 0..5 {
        let height = 0.22 * f64::from(index + 1);
        let y = 3.4 - 0.22 * f64::from(index + 1);
        block(builder, [1.8, y], [0.8, 0.1], [height, height + 0.06], GREY);
    }
    block(builder, [1.0, -2.6], [0.2, 0.3], [0.0, 0.5], BLUE);
    beam(
        builder,
        [-0.5, -2.6, 0.3],
        [2.5, -2.6, 0.75],
        0.22,
        0.07,
        ORANGE,
    );
}

fn gym(builder: &mut Builder) {
    for x in [-2.6, -1.4] {
        column(builder, [x, 1.2], [0.0, 2.3], 0.06, YELLOW);
    }
    beam(
        builder,
        [-2.6, 1.2, 2.2],
        [-1.4, 1.2, 2.2],
        0.05,
        0.05,
        GREY,
    );
    for x in [0.6, 1.2] {
        for y in [0.4, 2.0] {
            column(builder, [x, y], [0.0, 1.15], 0.05, BLUE);
        }
        beam(builder, [x, 0.4, 1.1], [x, 2.0, 1.1], 0.06, 0.06, YELLOW);
    }
    for x in [-2.2, 0.0, 2.2] {
        column(builder, [x, -1.3], [0.0, 1.35], 0.08, BLUE);
        for side in [-0.28, 0.28] {
            beam(
                builder,
                [x + side, -1.3, 1.3],
                [x + side * 1.5, -0.8, 0.3],
                0.07,
                0.07,
                YELLOW,
            );
            block(
                builder,
                [x + side * 1.5, -0.8],
                [0.2, 0.34],
                [0.22, 0.3],
                GREY,
            );
        }
    }
}

fn goal(builder: &mut Builder, width: f64, height: f64, depth: f64) {
    let half = width / 2.0;
    for x in [-half, half] {
        column(builder, [x, 0.0], [0.0, height], 0.06, WHITE);
        beam(
            builder,
            [x, 0.0, height - 0.04],
            [x, -depth, 0.05],
            0.035,
            0.035,
            GREY,
        );
    }
    beam(
        builder,
        [-half, 0.0, height],
        [half, 0.0, height],
        0.12,
        0.12,
        WHITE,
    );
    beam(
        builder,
        [-half, -depth, 0.05],
        [half, -depth, 0.05],
        0.035,
        0.035,
        GREY,
    );
    let strands = (width / 0.35) as i32;
    for index in 1..strands {
        let x = -half + width * f64::from(index) / f64::from(strands);
        beam(
            builder,
            [x, 0.0, height],
            [x, -depth, 0.05],
            0.012,
            0.012,
            GREY,
        );
    }
}

fn hoop(builder: &mut Builder) {
    column(builder, [0.0, -0.9], [0.0, 3.3], 0.09, GREY);
    beam(builder, [0.0, -0.9, 3.2], [0.0, 0.0, 3.25], 0.1, 0.1, GREY);
    block(builder, [0.0, 0.0], [1.8, 0.05], [2.9, 3.95], WHITE);
    let rim = ring(DVec2::new(0.0, 0.27), 0.23, 10);
    for (index, start) in rim.iter().enumerate() {
        let end = rim[(index + 1) % rim.len()];
        beam(
            builder,
            [start.x, start.y, 3.02],
            [end.x, end.y, 3.02],
            0.025,
            0.03,
            ORANGE,
        );
    }
}

fn net(builder: &mut Builder) {
    for x in [-4.6, 4.6] {
        column(builder, [x, 0.0], [0.0, 2.55], 0.06, GREY);
    }
    for height in [1.45, 1.7, 1.95, 2.2] {
        beam(
            builder,
            [-4.5, 0.0, height],
            [4.5, 0.0, height],
            0.012,
            0.015,
            IRON,
        );
    }
    beam(
        builder,
        [-4.5, 0.0, 2.38],
        [4.5, 0.0, 2.38],
        0.025,
        0.08,
        WHITE,
    );
}

fn sculpture(builder: &mut Builder) {
    block(builder, [0.0, 0.0], [1.3, 1.3], [0.0, 0.8], STONE);
    beam(
        builder,
        [-0.4, 0.0, 0.8],
        [0.3, 0.1, 2.1],
        0.35,
        0.35,
        BRONZE,
    );
    beam(
        builder,
        [0.45, -0.1, 0.8],
        [-0.15, 0.0, 2.5],
        0.28,
        0.28,
        BRONZE,
    );
    column(builder, [0.05, 0.05], [2.2, 2.75], 0.24, BRONZE);
}

fn baobab(builder: &mut Builder) {
    disc(builder, [0.0, 2.0], 2.3, 11, BARK);
    disc(builder, [2.0, 5.0], 2.05, 11, BARK);
    disc(builder, [5.0, 7.5], 1.7, 11, BARK);
    for index in 0..7 {
        let angle = f64::from(index) * 0.9;
        let (sin, cos) = angle.sin_cos();
        let reach = 3.6 + f64::from(index % 3);
        let tip = [cos * reach, sin * reach, 9.6 + f64::from(index % 2)];
        beam(builder, [cos * 1.0, sin * 1.0, 7.0], tip, 0.55, 0.55, BARK);
        let crown = DVec2::new(tip[0], tip[1]);
        for (height, radius) in [(0.2, 1.7), (0.8, 2.1), (1.5, 1.3)] {
            builder.prism(
                &ring(crown, radius, 8),
                at(0.0, 0.0, 0.0),
                [tip[2] + height - 0.3, tip[2] + height + 0.35],
                LEAVES,
                PLAIN,
            );
        }
    }
}

fn iron_fountain(builder: &mut Builder) {
    for (radius, height, color) in [(7.0, [0.0, 0.55], STONE), (3.0, [0.55, 0.9], IRON)] {
        let rim = ring(DVec2::ZERO, radius, 24);
        for (index, start) in rim.iter().enumerate() {
            let end = rim[(index + 1) % rim.len()];
            beam(
                builder,
                [start.x, start.y, height[0]],
                [end.x, end.y, height[0]],
                0.45,
                height[1] - height[0],
                color,
            );
        }
    }
    disc(builder, [0.0, 0.3], 6.8, 24, POOL);
    disc(builder, [0.3, 0.75], 2.9, 16, POOL);
    disc(builder, [0.75, 1.9], 0.9, 8, IRON);
    disc(builder, [1.9, 2.15], 2.0, 16, IRON);
    disc(builder, [2.15, 3.2], 0.55, 8, IRON);
    disc(builder, [3.2, 3.4], 1.25, 14, IRON);
    column(builder, [0.0, 0.0], [3.4, 7.6], 0.24, VERDIGRIS);
    disc(builder, [5.2, 5.35], 0.55, 10, IRON);
    disc(builder, [7.6, 7.85], 0.55, 10, IRON);
    column(builder, [0.0, 0.0], [7.85, 8.5], 0.16, PILLAR);
    for (x, y) in [(-0.7, 0.0), (0.7, 0.0), (0.0, -0.7), (0.0, 0.7)] {
        beam(builder, [0.0, 0.0, 7.5], [x, y, 7.9], 0.07, 0.07, IRON);
        column(builder, [x, y], [7.9, 8.25], 0.14, WHITE);
    }
}

pub(super) fn draw(builder: &mut Builder, kind: PropKind) {
    match kind {
        PropKind::Gate => gate(builder),
        PropKind::WasteBin => {
            column(builder, [0.0, -0.2], [0.0, 1.0], 0.04, GREY);
            column(builder, [0.0, 0.0], [0.45, 1.0], 0.22, ORANGE);
        }
        PropKind::Gazebo => gazebo(builder),
        PropKind::Bandstand => bandstand(builder),
        PropKind::Playground => playground(builder),
        PropKind::Gym => gym(builder),
        PropKind::Sculpture => sculpture(builder),
        PropKind::Goal => goal(builder, 3.0, 2.0, 1.0),
        PropKind::GoalLarge => goal(builder, 7.32, 2.44, 1.8),
        PropKind::Hoop => hoop(builder),
        PropKind::Net => net(builder),
        PropKind::Baobab => baobab(builder),
        PropKind::IronFountain => iron_fountain(builder),
        _ => {}
    }
}
