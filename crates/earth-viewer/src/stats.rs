use std::ops::Range;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

const MAIN: usize = 0;
const PASSES: usize = 4;

static PASS: AtomicUsize = AtomicUsize::new(MAIN);
static TRIANGLES: [AtomicU64; PASSES] = [const { AtomicU64::new(0) }; PASSES];
static CALLS: [AtomicU64; PASSES] = [const { AtomicU64::new(0) }; PASSES];
static TILES: AtomicU64 = AtomicU64::new(0);

pub fn draw_indexed(
    pass: &mut wgpu::RenderPass,
    indices: Range<u32>,
    base_vertex: i32,
    instances: Range<u32>,
) {
    let current = PASS.load(Ordering::Relaxed);
    let triangles = u64::from(indices.len() as u32 / 3) * u64::from(instances.len() as u32);
    TRIANGLES[current].fetch_add(triangles, Ordering::Relaxed);
    CALLS[current].fetch_add(1, Ordering::Relaxed);
    pass.draw_indexed(indices, base_vertex, instances);
}

fn enter(pass: usize) {
    PASS.store(pass, Ordering::Relaxed);
    TRIANGLES[pass].store(0, Ordering::Relaxed);
    CALLS[pass].store(0, Ordering::Relaxed);
}

pub fn begin_shadow(cascade: usize) {
    enter(1 + cascade);
}

pub fn begin_view() {
    enter(MAIN);
}

pub fn tile_loaded() {
    TILES.fetch_add(1, Ordering::Relaxed);
}

pub fn report(seconds: f64) {
    if std::env::var_os("EARTH_STATS").is_none() {
        return;
    }
    let read = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
    let shadows =
        |counters: &[AtomicU64; PASSES]| -> Vec<u64> { counters[1..].iter().map(read).collect() };
    println!(
        "Desenho: {seconds:.1} s até a imagem completa, {} blocos carregados, vista {} triângulos em {} chamadas, sombras {:?} triângulos em {:?} chamadas",
        read(&TILES),
        read(&TRIANGLES[MAIN]),
        read(&CALLS[MAIN]),
        shadows(&TRIANGLES),
        shadows(&CALLS),
    );
}
