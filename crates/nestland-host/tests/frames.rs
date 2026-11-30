mod common;

use std::time::Duration;

use common::Nest;
use nestland_host::hyprland_config::Rgb;
use nestland_host::offer::Modifier;

const BACKGROUND: Rgb = Rgb::new(0x12, 0x9a, 0x56);

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn the_background_colour_fills_the_frame() {
    let mut nest: Nest = Nest::start(common::config("background", 320, 200, BACKGROUND, &[Modifier::LINEAR]));
    nest.wait_running();
    nest.pump_for(Duration::from_millis(500));
    assert_eq!(nest.read_latest().centre(), Some(BACKGROUND));
}
