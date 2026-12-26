use glam::{DVec2, DVec3};

use super::super::Facade;
use super::super::runs::Run;
use super::{Corner, Look, MeshBuilder, SHORTEST_WALL_M, decimetres};

impl MeshBuilder {
    pub(super) fn add_run(&mut self, run: &Run, [bottom, top]: [f64; 2], style: u16, look: Look) {
        let facade = Facade {
            style,
            ..look.facade
        };
        let length = decimetres(run.length_m);
        for edge in &run.edges {
            let first = self.corners.len() as u32;
            let normal = edge.outward().extend(0.0);
            let [from, to] = [edge.along_m, edge.along_m + edge.length()].map(decimetres);
            for (point, along, height) in [
                (edge.start, from, bottom),
                (edge.end, to, bottom),
                (edge.end, to, top),
                (edge.start, from, top),
            ] {
                self.corners.push(Corner {
                    facade: [along, length, facade.height_dm, facade.packed()],
                    position: point.extend(height),
                    above_ground: height - look.ground,
                    normal,
                    has_known_height: look.has_known_height,
                    color: look.color,
                });
            }
            self.indices
                .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
        }
    }

    pub(super) fn add_walls(&mut self, ring: &[DVec2], [bottom, top]: [f64; 2], look: Look) {
        for (index, start) in ring.iter().enumerate() {
            let end = ring[(index + 1) % ring.len()];
            let along = end - *start;
            if along.length() < SHORTEST_WALL_M {
                continue;
            }
            let normal = DVec2::new(along.y, -along.x).normalize().extend(0.0);
            let first = self.corners.len() as u32;
            let length = decimetres(along.length());
            for (point, along_m, height) in [
                (*start, 0, bottom),
                (end, length, bottom),
                (end, length, top),
                (*start, 0, top),
            ] {
                self.corners.push(Corner {
                    facade: [along_m, length, look.facade.height_dm, look.facade.packed()],
                    position: point.extend(height),
                    above_ground: height - look.ground,
                    normal,
                    has_known_height: look.has_known_height,
                    color: look.color,
                });
            }
            self.indices
                .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
        }
    }

    pub(super) fn add_face(
        &mut self,
        points: &[DVec3],
        inside: DVec3,
        look: Look,
        facade: [u16; 4],
    ) {
        let normal = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalize_or_zero();
        let centre = points.iter().sum::<DVec3>() / points.len() as f64;
        let is_reversed = if normal.z.abs() > 1e-6 {
            normal.z < 0.0
        } else {
            normal.dot(centre - inside) < 0.0
        };
        let outward = if is_reversed { -normal } else { normal };
        self.add_polygon(points, inside, outward, look, facade);
    }

    pub(super) fn add_polygon(
        &mut self,
        points: &[DVec3],
        inside: DVec3,
        outward: DVec3,
        look: Look,
        facade: [u16; 4],
    ) {
        let cross = (points[1] - points[0]).cross(points[2] - points[0]);
        let is_reversed = if cross.length_squared() > 1e-12 {
            cross.dot(outward) < 0.0
        } else {
            (points[0] - inside).dot(outward) < 0.0
        };
        let first = self.corners.len() as u32;
        for point in points {
            self.corners.push(Corner {
                position: *point,
                above_ground: point.z - look.ground,
                normal: outward,
                has_known_height: look.has_known_height,
                color: look.color,
                facade,
            });
        }
        for index in 1..points.len() as u32 - 1 {
            let order = if is_reversed {
                [0, index + 1, index]
            } else {
                [0, index, index + 1]
            };
            self.indices.extend(order.map(|corner| first + corner));
        }
    }
}
