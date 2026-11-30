mod common;

use std::time::Duration;

use common::Outer;
use nestland_host::Window;
use nestland_host::hyprland_config::Rgb;

const NEST: Rgb = Rgb::new(0x3c, 0x9a, 0x56);
const SETTLE: Duration = Duration::from_millis(1500);

fn corner_after(grow: bool) -> (Option<Rgb>, String) {
    let mut outer: Outer = Outer::start(if grow { "resize" } else { "no-resize" }, 800, 600);
    let (pid, before): (u32, Window) =
        outer.launch_app(&["--size", "320x200", "--background", "3c9a56", "--modifier", "linear"]);
    outer.wait_for_log("the nest is running", common::APP_TIMEOUT);
    outer.pump_for(SETTLE);
    if grow {
        assert_eq!(outer.dispatch("hl.dsp.window.fullscreen()"), "ok");
        outer.pump_until("the app window to grow", common::APP_TIMEOUT, |outer: &mut Outer| {
            outer
                .window_of(pid)
                .is_some_and(|window: Window| window.size != before.size)
        });
    }
    outer.pump_for(SETTLE);
    let window: Window = outer.window_of(pid).expect("app window");
    let (x, y) = common::window_point(&window, 0.97, 0.97);
    (outer.read_latest().pixel(x, y), outer.app_log())
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn after_the_window_grows_the_nest_fills_it() {
    let (corner, log) = corner_after(true);
    assert_eq!(corner, Some(NEST), "app log:\n{log}");
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn the_nest_takes_the_size_of_its_area() {
    let (corner, log) = corner_after(false);
    assert_eq!(corner, Some(NEST), "app log:\n{log}");
}
