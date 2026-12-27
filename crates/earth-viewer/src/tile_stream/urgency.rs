use glam::DVec3;

use super::{Job, tile_center};

const CASTER_REACH_M: f64 = 1_200.0;

pub fn is_in_view(offset: DVec3, frustum_normals: &[DVec3; 5], radius_m: f64) -> bool {
    frustum_normals
        .iter()
        .all(|normal| normal.dot(offset) > -radius_m)
}

pub fn by_urgency(
    jobs: Vec<Job>,
    eye: DVec3,
    frustum_normals: &[DVec3; 5],
    radius_m: f64,
) -> (Vec<Job>, usize) {
    let mut ranked: Vec<(u8, bool, Job)> = jobs
        .into_iter()
        .map(|job| {
            let offset = tile_center(job.0) - eye;
            let is_seen = is_in_view(offset, frustum_normals, radius_m);
            let is_needed = is_seen || offset.length() < radius_m + CASTER_REACH_M;
            let is_ahead = frustum_normals[4].dot(offset) >= 0.0;
            let rank = match (is_seen, is_ahead) {
                (true, _) => 0,
                (false, true) => 1,
                (false, false) => 2,
            };
            (rank, is_needed, job)
        })
        .collect();
    ranked.sort_by_key(|(rank, _, _)| *rank);
    let needed = ranked.iter().filter(|(_, is_needed, _)| *is_needed).count();
    (ranked.into_iter().map(|(_, _, job)| job).collect(), needed)
}

#[cfg(test)]
mod tests {
    use earth_core::geodesy::Geodetic;
    use earth_core::tile::TileId;

    use super::super::TILE_RADIUS_M;
    use super::*;

    #[test]
    fn what_is_seen_loads_first_and_what_is_far_behind_is_not_waited_for() {
        let below = TileId::containing(14, -8.12, -34.899);
        let frame = Geodetic::new(-8.12, -34.899, 40.0).enu_frame();
        let north = frame.north;
        let normals = [frame.east, north, north, north, north];
        let [ahead, behind, aside] = [(0, -4), (0, 4), (-4, -1)]
            .map(|(east, south)| (below.neighbor(east, south).unwrap(), 0));
        let jobs = vec![behind, aside, ahead];
        let (ordered, needed) = by_urgency(jobs, frame.origin, &normals, TILE_RADIUS_M);
        assert_eq!(ordered, [ahead, aside, behind]);
        assert_eq!(needed, 1);
    }
}
