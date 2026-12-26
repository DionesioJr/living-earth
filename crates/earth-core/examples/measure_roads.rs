use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use earth_core::geodesy::Geodetic;
use earth_core::streets::{ROAD_LIFT_M, Section, drawn_sections, surface_lift_m};
use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;
use earth_core::vector_tiles::{Street, StreetStore};
use glam::DVec2;

#[path = "measure_roads/report.rs"]
mod report;

use report::{Finding, Kind, Totals};

const LEVEL: u8 = 14;
const CELL_M: f64 = 24.0;
const THREADS: usize = 3;
const COVERED_LEVEL: u8 = 12;
const HIGHEST_ORDER: f64 = 17.0;

struct Ribbon<'a> {
    street: &'a Street,
    sections: Vec<Section>,
}

type Grid = HashMap<(i32, i32), Vec<(usize, usize)>>;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let data = PathBuf::from(arguments.next().expect("informe a pasta data"));
    let by_class = arguments
        .next()
        .is_some_and(|flag| flag == "--lift-by-class");
    let regions = data.join("regions");
    let streets_root = std::env::var_os("EARTH_STREETS").map_or(regions.clone(), PathBuf::from);
    let terrain = TerrainStore::open(&data.join("terrain"), &regions).expect("relevo");
    let store = StreetStore::open(&streets_root).expect("ruas");
    let tiles = tiles_of(&streets_root.join("recife/streets"));
    let next = AtomicUsize::new(0);
    let totals = Mutex::new(Totals::default());
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                while let Some(&tile) = tiles.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut own = Totals::default();
                    measure(tile, &store, &terrain, by_class, &mut own);
                    totals.lock().unwrap().merge(own);
                }
            });
        }
    });
    totals.into_inner().unwrap().print(tiles.len());
}

fn tiles_of(folder: &std::path::Path) -> Vec<TileId> {
    let mut tiles = Vec::new();
    for column in std::fs::read_dir(folder).expect("pasta de blocos") {
        let path = column.unwrap().path();
        let Some(x) = path
            .file_name()
            .and_then(|name| name.to_str()?.parse().ok())
        else {
            continue;
        };
        for file in std::fs::read_dir(&path).unwrap() {
            let name = file.unwrap().path();
            if let Some(y) = name
                .file_stem()
                .and_then(|stem| stem.to_str()?.parse().ok())
            {
                tiles.push(TileId::new(LEVEL, x, y));
            }
        }
    }
    tiles.sort();
    tiles
}

fn lift_of(street: &Street, by_class: bool) -> f64 {
    let order = street.class.draw_order();
    if by_class {
        ROAD_LIFT_M + ROAD_LIFT_M * f64::from(order) / HIGHEST_ORDER
    } else {
        surface_lift_m(order)
    }
}

fn measure(
    tile: TileId,
    store: &StreetStore,
    terrain: &TerrainStore,
    by_class: bool,
    totals: &mut Totals,
) {
    let content = store.load(tile).expect("bloco de ruas");
    let bounds = tile.bounds();
    let (latitude, longitude) = (bounds.latitude(0.5), bounds.longitude(0.5));
    let finest = terrain
        .catalog()
        .finest_level(latitude, longitude)
        .unwrap_or(0);
    let is_covered = finest >= COVERED_LEVEL;
    let ground_tile = TileId::containing(finest.min(LEVEL), latitude, longitude);
    let heights = terrain.load(ground_tile).heightfield;
    let ground = |latitude, longitude| {
        let (column, row) = ground_tile.bounds().fractions(latitude, longitude);
        heights.sample(column, row)
    };
    let frame = earth_core::streets::tile_frame(tile);
    let place = |at: DVec2| {
        let point = frame.origin + frame.east * at.x + frame.north * at.y;
        Geodetic::from_ecef(point)
    };
    let ribbons: Vec<Ribbon> = content
        .streets
        .iter()
        .filter(|street| !street.tunnel)
        .map(|street| {
            let lift = lift_of(street, by_class);
            let mut sections = drawn_sections(&frame, street, &ground);
            for section in &mut sections {
                let above = place(section.position).height_m + lift;
                section.centre_m += above;
                section.left_m += above;
                section.right_m += above;
            }
            Ribbon { street, sections }
        })
        .filter(|ribbon| ribbon.sections.len() > 1)
        .collect();
    let mut grid = Grid::new();
    for (index, ribbon) in ribbons.iter().enumerate() {
        for (piece, pair) in ribbon.sections.windows(2).enumerate() {
            let reach = DVec2::splat(ribbon.street.width_m() / 2.0);
            let low = pair[0].position.min(pair[1].position) - reach;
            let high = pair[0].position.max(pair[1].position) + reach;
            for x in (low.x / CELL_M).floor() as i32..=(high.x / CELL_M).floor() as i32 {
                for y in (low.y / CELL_M).floor() as i32..=(high.y / CELL_M).floor() as i32 {
                    grid.entry((x, y)).or_default().push((index, piece));
                }
            }
        }
    }
    for (index, ribbon) in ribbons.iter().enumerate() {
        let street = ribbon.street;
        let half = street.width_m() / 2.0;
        let lift = lift_of(street, by_class);
        let sections = &ribbon.sections;
        let finding = |kind, size: f64, at: DVec2| {
            let at = place(at);
            Finding::new(kind, size, at.latitude_deg, at.longitude_deg, street)
        };
        let mut before: Option<(f64, f64)> = None;
        for pair in sections.windows(2) {
            let length = pair[0].position.distance(pair[1].position);
            if length < 1.0 {
                continue;
            }
            let grade = (pair[1].centre_m - pair[0].centre_m) / length;
            totals.grade(finding(Kind::Grade, grade.abs(), pair[0].position), length);
            if let Some((last, last_length)) = before {
                let change = (grade - last).abs() / ((length + last_length) / 2.0);
                totals.change(finding(Kind::Change, change, pair[0].position));
            }
            before = Some((grade, length));
        }
        for (at, section) in [
            (0, &sections[0]),
            (sections.len() - 1, &sections[sections.len() - 1]),
        ] {
            let point = street.points[if at == 0 { 0 } else { street.points.len() - 1 }];
            let height = section.centre_m;
            let level = (street.bridge, street.layer);
            totals.end(
                point,
                level,
                finding(Kind::Meeting, height, section.position),
            );
        }
        totals.uncovered += usize::from(!is_covered && index == 0);
        for section in sections {
            for shift in [1.0, -1.0] {
                let edge = section.position + section.side * half * shift;
                let at = place(edge);
                let above =
                    section.edge_m(shift) - lift - ground(at.latitude_deg, at.longitude_deg);
                if is_covered && !street.bridge {
                    totals.edge(finding(Kind::Edge, above, edge));
                }
            }
            if is_covered && !street.bridge {
                let at = place(section.position);
                let cover = ground(at.latitude_deg, at.longitude_deg) - section.centre_m;
                totals.cover(finding(Kind::Cover, cover, section.position));
            }
            for share in [0.0, 0.9, -0.9] {
                let at = section.along_side(share * half);
                let own =
                    section.centre_m + (section.edge_m(share) - section.centre_m) * share.abs();
                if let Some(jump) = overlapped(&ribbons, &grid, index, at, own) {
                    totals.overlap(finding(Kind::Overlap, jump, at));
                }
            }
        }
    }
}

fn overlapped(ribbons: &[Ribbon], grid: &Grid, index: usize, at: DVec2, own: f64) -> Option<f64> {
    let street = ribbons[index].street;
    let cell = (
        (at.x / CELL_M).floor() as i32,
        (at.y / CELL_M).floor() as i32,
    );
    let mut worst: Option<f64> = None;
    for &(other, piece) in grid.get(&cell).map_or(&[][..], Vec::as_slice) {
        let over = &ribbons[other];
        let same_level = over.street.layer == street.layer && over.street.bridge == street.bridge;
        if other == index || !same_level {
            continue;
        }
        let [a, b] = [&over.sections[piece], &over.sections[piece + 1]];
        let along = b.position - a.position;
        let t = (at - a.position).dot(along) / along.length_squared();
        if !(0.0..=1.0).contains(&t) {
            continue;
        }
        let lateral = along.normalize_or_zero().perp_dot(at - a.position);
        let over_half = over.street.width_m() / 2.0;
        if lateral.abs() >= over_half - 0.2 {
            continue;
        }
        let centre = a.centre_m + (b.centre_m - a.centre_m) * t;
        let side = a.edge_m(lateral) + (b.edge_m(lateral) - a.edge_m(lateral)) * t;
        let height = centre + (side - centre) * lateral.abs() / over_half;
        let jump = (height - own).abs();
        worst = Some(worst.map_or(jump, |found| found.max(jump)));
    }
    worst
}
