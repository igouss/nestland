mod common;

use std::time::Duration;

use common::Outer;
use nestland_host::Window;
use nestland_host::hyprland_config::Rgb;

const CHROME: Rgb = Rgb::new(0x2a, 0x1f, 0x3d);
const BLACK: Rgb = Rgb::new(0, 0, 0);
const NEST: Rgb = Rgb::new(0x3c, 0x9a, 0x56);
const RED: Rgb = Rgb::new(0xff, 0, 0);
const BLUE: Rgb = Rgb::new(0, 0, 0xff);
const SETTLE: Duration = Duration::from_millis(1500);
const ANIMATION: Duration = Duration::from_secs(3);
const BLINKER: &str = "foot --config=/dev/null -o colors-dark.background=ff0000 sh -c 'while :; do printf \"\\033]11;#ff0000\\007\"; sleep 0.04; printf \"\\033]11;#0000ff\\007\"; sleep 0.04; done'";

fn samples(modifier: &str, exec: Option<&str>, watch_for: Duration) -> Vec<Option<Rgb>> {
    let mut outer: Outer = Outer::start(&format!("first-{modifier}"), 640, 480);
    let mut args: Vec<&str> = vec!["--background", "3c9a56", "--modifier", modifier];
    args.extend(exec.iter().flat_map(|command: &&str| ["--exec", *command]));
    let (_, window): (u32, Window) = outer.launch_app(&args);
    outer.watch(common::window_point(&window, 0.5, 0.6));
    outer.wait_for_log("the nest is running", common::APP_TIMEOUT);
    outer.pump_for(watch_for);
    outer.samples()
}

fn first_frames(modifier: &str) -> (usize, Vec<Option<Rgb>>, bool) {
    let seen: Vec<Option<Rgb>> = samples(modifier, None, SETTLE);
    let black: usize = seen
        .iter()
        .filter(|sample: &&Option<Rgb>| **sample == Some(BLACK))
        .count();
    let shown: bool = seen.contains(&Some(NEST));
    let foreign: Vec<Option<Rgb>> = seen
        .into_iter()
        .filter(|sample: &Option<Rgb>| ![Some(CHROME), Some(BLACK), Some(NEST)].contains(sample))
        .collect();
    (black, foreign, shown)
}

fn animation(modifier: &str) -> (Vec<Option<Rgb>>, bool, bool) {
    let seen: Vec<Option<Rgb>> = samples(modifier, Some(BLINKER), ANIMATION);
    let red: bool = seen.contains(&Some(RED));
    let blue: bool = seen.contains(&Some(BLUE));
    let foreign: Vec<Option<Rgb>> = seen
        .into_iter()
        .filter(|sample: &Option<Rgb>| ![Some(CHROME), Some(BLACK), Some(NEST), Some(RED), Some(BLUE)].contains(sample))
        .collect();
    (foreign, red, blue)
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn linear_first_frames_show_only_hyprlands_own_black_frame_then_the_nest() {
    assert_eq!(first_frames("linear"), (1, Vec::new(), true));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn y_tiled_first_frames_show_only_hyprlands_own_black_frame_then_the_nest() {
    assert_eq!(first_frames("y-tiled"), (1, Vec::new(), true));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn ccs_first_frames_show_only_hyprlands_own_black_frame_then_the_nest() {
    assert_eq!(first_frames("y-tiled-ccs"), (1, Vec::new(), true));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn every_frame_of_a_linear_animation_is_one_of_its_colours() {
    assert_eq!(animation("linear"), (Vec::new(), true, true));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn every_frame_of_a_y_tiled_animation_is_one_of_its_colours() {
    assert_eq!(animation("y-tiled"), (Vec::new(), true, true));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn every_frame_of_a_ccs_animation_is_one_of_its_colours() {
    assert_eq!(animation("y-tiled-ccs"), (Vec::new(), true, true));
}
