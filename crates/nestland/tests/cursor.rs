mod common;

use std::time::Duration;

use common::Outer;
use nestland_host::Window;
use nestland_host::hyprland_config::Rgb;
use nestland_host::input::Input;

const NEST: Rgb = Rgb::new(0x3c, 0x9a, 0x56);
const SETTLE: Duration = Duration::from_millis(1500);
const PROBE: (u32, u32) = (3, 6);

fn over_the_nest(move_pointer: bool) -> (Option<String>, Option<Rgb>, String) {
    let mut outer: Outer = Outer::start(if move_pointer { "cursor" } else { "no-cursor" }, 800, 600);
    let (_, window): (u32, Window) = outer.launch_app(&[
        "--background",
        "3c9a56",
        "--modifier",
        "linear",
        "--exec",
        "foot --config=/dev/null -o colors-dark.background=3c9a56",
    ]);
    outer.wait_for_log("the nest is running", common::APP_TIMEOUT);
    outer.pump_for(SETTLE);
    let (x, y) = common::window_point(&window, 0.5, 0.6);
    if move_pointer {
        outer.send(&[
            Input::PointerMotion {
                x: f64::from(x) - 1.0,
                y: f64::from(y) - 1.0,
            },
            Input::PointerMotion {
                x: f64::from(x),
                y: f64::from(y),
            },
        ]);
    }
    outer.pump_for(SETTLE);
    (
        outer.cursors.last().cloned(),
        outer.read_latest().pixel(x + PROBE.0, y + PROBE.1),
        outer.app_log(),
    )
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn over_the_nest_the_apps_own_pointer_is_hidden() {
    let (cursor, _, log) = over_the_nest(true);
    assert_eq!(cursor.as_deref(), Some("hidden"), "app log:\n{log}");
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn over_the_nest_the_nests_cursor_is_drawn() {
    let (_, pixel, log) = over_the_nest(true);
    assert_ne!(pixel, Some(NEST), "app log:\n{log}");
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn without_the_pointer_no_cursor_is_drawn() {
    let (_, pixel, log) = over_the_nest(false);
    assert_eq!(pixel, Some(NEST), "app log:\n{log}");
}
