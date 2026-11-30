mod common;

use std::time::{Duration, Instant};

use common::Outer;
use nestland_host::Window;

const WARM_UP: Duration = Duration::from_secs(3);
const MEASURE: Duration = Duration::from_secs(8);
const LOAD: &str = "foot --config=/dev/null sh -c 'while :; do printf \"\\033]11;#ff0000\\007\"; printf \"\\033]11;#0000ff\\007\"; done'";

fn bench(modifier: &str) {
    let mut outer: Outer = Outer::start(&format!("bench-{modifier}"), 1280, 800);
    let app: &str = env!("CARGO_BIN_EXE_nestland");
    let (_, _window): (u32, Window) = outer.launch_program(
        "env",
        &["NESTLAND_STATS=1", app, "--modifier", modifier, "--exec", LOAD],
    );
    outer.wait_for_log("launched foot", common::APP_TIMEOUT);
    outer.pump_for(WARM_UP);
    let before: usize = outer.frames.len();
    let lines_before: usize = outer.app_log().lines().count();
    let started: Instant = Instant::now();
    outer.pump_for(MEASURE);
    #[allow(clippy::cast_precision_loss)]
    let outer_fps: f64 = (outer.frames.len() - before) as f64 / started.elapsed().as_secs_f64();
    let log: String = outer.app_log();
    let stats: Vec<&str> = log
        .lines()
        .skip(lines_before)
        .filter(|line: &&str| line.contains("stats"))
        .collect();
    println!("bench {modifier}: outer_fps={outer_fps:.1}");
    for line in stats {
        println!("bench {modifier}: {line}");
    }
}

#[test]
#[ignore = "benchmark: cargo test --release -p nestland --test bench -- --ignored --test-threads=1 --nocapture"]
fn bench_linear() {
    bench("linear");
}

#[test]
#[ignore = "benchmark: cargo test --release -p nestland --test bench -- --ignored --test-threads=1 --nocapture"]
fn bench_x_tiled() {
    bench("x-tiled");
}

#[test]
#[ignore = "benchmark: cargo test --release -p nestland --test bench -- --ignored --test-threads=1 --nocapture"]
fn bench_y_tiled() {
    bench("y-tiled");
}

#[test]
#[ignore = "benchmark: cargo test --release -p nestland --test bench -- --ignored --test-threads=1 --nocapture"]
fn bench_y_tiled_ccs() {
    bench("y-tiled-ccs");
}
