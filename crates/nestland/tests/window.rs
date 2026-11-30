mod common;

use std::time::Duration;

use common::Outer;
use nestland_host::Window;
use nestland_host::hyprland_config::Rgb;

const CHROME: Rgb = Rgb::new(0x2a, 0x1f, 0x3d);

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn the_app_window_shows_its_chrome_in_the_outer_nest() {
    let mut outer: Outer = Outer::start("chrome", 800, 600);
    let (_, window): (u32, Window) = outer.launch_app(&[]);
    outer.pump_for(Duration::from_secs(2));
    let (x, y) = common::window_point(&window, 0.5, 0.5);
    assert_eq!(
        outer.read_latest().pixel(x, y),
        Some(CHROME),
        "app log:\n{}",
        outer.app_log()
    );
}
