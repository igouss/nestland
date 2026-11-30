mod common;

use std::time::Duration;

use common::Outer;
use nestland_host::Window;
use nestland_host::hyprland_config::Rgb;
use nestland_host::readback::Image;

const CHROME: Rgb = Rgb::new(0x2a, 0x1f, 0x3d);
const NEST: Rgb = Rgb::new(0x3c, 0x9a, 0x56);
const SETTLE: Duration = Duration::from_millis(1500);

const TOOLBAR_HEIGHT: u32 = 36;

fn nest_corner(offset: u32) -> (Option<Rgb>, String) {
    let mut outer: Outer = Outer::start(&format!("corner-{offset}"), 800, 600);
    let (_, window): (u32, Window) = outer.launch_app(&["--background", "3c9a56", "--modifier", "linear"]);
    outer.wait_for_log("the nest is running", common::APP_TIMEOUT);
    outer.pump_for(SETTLE);
    let (x, y) = common::window_point(&window, 0.0, 0.0);
    (
        outer.read_latest().pixel(x + offset, y + TOOLBAR_HEIGHT + offset),
        outer.app_log(),
    )
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn the_nest_has_rounded_corners() {
    let (corner, log) = nest_corner(1);
    assert_eq!(corner, Some(CHROME), "app log:\n{log}");
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn inside_its_rounded_corner_the_nest_shows_its_colour() {
    let (inside, log) = nest_corner(8);
    assert_eq!(inside, Some(NEST), "app log:\n{log}");
}

fn nest_and_toolbar(modifier: &str) -> (Option<Rgb>, Option<Rgb>, String) {
    let mut outer: Outer = Outer::start(&format!("frames-{modifier}"), 800, 600);
    let (_, window): (u32, Window) = outer.launch_app(&["--background", "3c9a56", "--modifier", modifier]);
    outer.wait_for_log("the nest is running", common::APP_TIMEOUT);
    outer.pump_for(SETTLE);
    let image: Image = outer.read_latest();
    let (nest_x, nest_y) = common::window_point(&window, 0.5, 0.6);
    let (bar_x, bar_y) = common::window_point(&window, 0.0, 0.0);
    (
        image.pixel(nest_x, nest_y),
        image.pixel(bar_x + 4, bar_y + 4),
        outer.app_log(),
    )
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_linear_nest_shows_its_background_where_the_surface_is() {
    let (nest, _, log) = nest_and_toolbar("linear");
    assert_eq!(nest, Some(NEST), "app log:\n{log}");
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn the_toolbar_shows_the_chrome_colour() {
    let (_, toolbar, log) = nest_and_toolbar("linear");
    assert_eq!(toolbar, Some(CHROME), "app log:\n{log}");
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_y_tiled_nest_shows_its_background() {
    let (nest, _, log) = nest_and_toolbar("y-tiled");
    assert_eq!(nest, Some(NEST), "app log:\n{log}");
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_ccs_nest_shows_its_background() {
    let (nest, _, log) = nest_and_toolbar("y-tiled-ccs");
    assert_eq!(nest, Some(NEST), "app log:\n{log}");
}
