use glam::{DVec2, DVec3};

use super::super::roofs::RoofShape;
use super::{Corner, Look, MeshBuilder, SHORTEST_WALL_M, decimetres};

impl MeshBuilder {
    pub(super) fn add_covering(
        &mut self,
        outline: &[DVec2],
        pitched: RoofShape,
        [bottom, top]: [f64; 2],
        wall: Look,
        roof: Look,
    ) {
        match pitched {
            RoofShape::Pitched {
                corners,
                ridge,
                rise_m,
            } => {
                self.add_walls(&corners, [bottom, top], wall);
                self.add_pitched(corners, ridge, [top, top + rise_m], wall, roof);
            }
            RoofShape::Inset { inner, rise_m } => {
                self.add_walls(outline, [bottom, top], wall);
                let count = inner.len();
                for index in 0..count {
                    let next = (index + 1) % count;
                    let slope = [
                        outline[index].extend(top),
                        outline[next].extend(top),
                        inner[next].extend(top + rise_m),
                        inner[index].extend(top + rise_m),
                    ];
                    self.add_face(&slope, slope[0], roof, [0; 4]);
                }
                self.add_roof(&[inner], top + rise_m, roof);
            }
        }
    }

    pub(super) fn add_pitched(
        &mut self,
        [a, b, c, d]: [DVec2; 4],
        [near, far]: [DVec2; 2],
        [eave, crest]: [f64; 2],
        wall: Look,
        roof: Look,
    ) {
        let [low_a, low_b, low_c, low_d] = [a, b, c, d].map(|point| point.extend(eave));
        let [near_top, far_top] = [near, far].map(|point| point.extend(crest));
        let inside = ((near + far) / 2.0).extend(eave);
        let is_hipped = near.distance((a + d) / 2.0) > SHORTEST_WALL_M;
        let (end_look, facade) = if is_hipped {
            (roof, [0; 4])
        } else {
            let height = wall.facade.height_dm;
            (
                wall,
                [0, decimetres(a.distance(d)), height, wall.facade.packed()],
            )
        };
        self.add_face(&[low_a, low_b, far_top, near_top], inside, roof, [0; 4]);
        self.add_face(&[low_c, low_d, near_top, far_top], inside, roof, [0; 4]);
        self.add_face(&[low_b, low_c, far_top], inside, end_look, facade);
        self.add_face(&[low_d, low_a, near_top], inside, end_look, facade);
    }

    pub(super) fn add_roof(&mut self, rings: &[Vec<DVec2>], top: f64, look: Look) {
        let points: Vec<[f64; 2]> = rings
            .iter()
            .flatten()
            .map(|point| point.to_array())
            .collect();
        let holes: Vec<u32> = rings
            .iter()
            .scan(0, |count, ring| {
                *count += ring.len() as u32;
                Some(*count)
            })
            .take(rings.len() - 1)
            .collect();
        let mut triangles: Vec<u32> = Vec::new();
        self.earcut.earcut_slice(&points, &holes, &mut triangles);
        let first = self.corners.len() as u32;
        for [a, b, c] in triangles.as_chunks::<3>().0 {
            let [start, middle, end] =
                [a, b, c].map(|index| DVec2::from_array(points[*index as usize]));
            let is_counterclockwise = (middle - start).perp_dot(end - start) > 0.0;
            let (b, c) = if is_counterclockwise { (b, c) } else { (c, b) };
            self.indices.extend([a, b, c].map(|index| first + index));
        }
        self.corners.extend(points.iter().map(|point| Corner {
            position: DVec2::from_array(*point).extend(top),
            facade: [0; 4],
            above_ground: top - look.ground,
            normal: DVec3::Z,
            has_known_height: look.has_known_height,
            color: look.color,
        }));
    }
}
