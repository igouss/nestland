mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{Outer, keys};
use nestland_host::Window;
use nestland_host::hyprland_config::Scale;
use nestland_host::input::Input;

const SETTLE: Duration = Duration::from_millis(1500);

fn client_dir(name: &str) -> PathBuf {
    let dir: PathBuf = common::test_dir(name);
    fs::create_dir_all(&dir).expect("client dir");
    dir
}

fn shell_in(dir: &Path) -> String {
    format!("foot --config=/dev/null sh -c 'cd {} && exec sh'", dir.display())
}

fn app_with(name: &str, clients: &[&Path]) -> (Outer, Window) {
    app_scaled(name, clients, Scale::ONE)
}

fn app_scaled(name: &str, clients: &[&Path], scale: Scale) -> (Outer, Window) {
    let mut outer: Outer = Outer::start_scaled(name, 1800, 1200, scale);
    let mut owned: Vec<String> = vec!["--modifier".into(), "linear".into()];
    for dir in clients {
        owned.push("--exec".into());
        owned.push(shell_in(dir));
    }
    let argv: Vec<&str> = owned.iter().map(String::as_str).collect();
    let (_, window): (u32, Window) = outer.launch_app(&argv);
    outer.wait_for_log("the nest is running", common::APP_TIMEOUT);
    outer.pump_until("the clients to launch", common::APP_TIMEOUT, |outer: &mut Outer| {
        outer.app_log().matches("launched foot").count() == clients.len()
    });
    outer.pump_for(SETTLE);
    (outer, window)
}

fn motion_to(window: &Window, fx: f64, fy: f64, scale: f64) -> [Input; 2] {
    let (x, y) = common::window_point(window, fx, fy);
    [
        Input::PointerMotion {
            x: f64::from(x) * scale - 1.0,
            y: f64::from(y) * scale - 1.0,
        },
        Input::PointerMotion {
            x: f64::from(x) * scale,
            y: f64::from(y) * scale,
        },
    ]
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn text_typed_into_the_app_reaches_the_nested_client() {
    let dir: PathBuf = client_dir("typing-shell");
    let (mut outer, _) = app_with("typing", &[&dir]);
    outer.send(&keys::typed("touch typed\n"));
    outer.pump_for(SETTLE);
    assert!(dir.join("typed").exists(), "app log:\n{}", outer.app_log());
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn without_typing_no_marker_appears() {
    let dir: PathBuf = client_dir("not-typing-shell");
    let (mut outer, _) = app_with("not-typing", &[&dir]);
    outer.pump_for(SETTLE);
    assert!(!dir.join("typed").exists());
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn the_escape_chord_sends_the_keyboard_to_the_launcher() {
    let mut outer: Outer = Outer::start("escape", 900, 600);
    let marker: PathBuf = outer.path("launched");
    outer.launch_app(&["--modifier", "linear"]);
    outer.wait_for_log("the nest is running", common::APP_TIMEOUT);
    outer.pump_for(SETTLE);
    outer.send(&keys::ctrl_alt_g());
    outer.send(&keys::typed(&format!("touch {}\n", marker.display())));
    outer.pump_for(SETTLE);
    assert!(marker.exists(), "app log:\n{}", outer.app_log());
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn without_the_escape_chord_typing_stays_in_the_nest() {
    let mut outer: Outer = Outer::start("no-escape", 900, 600);
    let marker: PathBuf = outer.path("launched");
    outer.launch_app(&["--modifier", "linear"]);
    outer.wait_for_log("the nest is running", common::APP_TIMEOUT);
    outer.pump_for(SETTLE);
    outer.send(&keys::typed(&format!("touch {}\n", marker.display())));
    outer.pump_for(SETTLE);
    assert!(!marker.exists());
}

fn markers_after(name: &str, second_half: f64, scale: Scale) -> Vec<(bool, bool)> {
    let first: PathBuf = client_dir(&format!("{name}-first"));
    let second: PathBuf = client_dir(&format!("{name}-second"));
    let (mut outer, window) = app_scaled(name, &[&first, &second], scale);
    outer.send(&motion_to(&window, 0.25, 0.6, scale.get()));
    outer.pump_for(Duration::from_millis(500));
    outer.send(&keys::typed("touch one\n"));
    outer.pump_for(SETTLE);
    outer.send(&motion_to(&window, second_half, 0.6, scale.get()));
    outer.pump_for(Duration::from_millis(500));
    outer.send(&keys::typed("touch two\n"));
    outer.pump_for(SETTLE);
    ["one", "two"]
        .iter()
        .map(|marker: &&str| (first.join(marker).exists(), second.join(marker).exists()))
        .collect()
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn pointer_motion_to_the_other_half_moves_the_keyboard_to_the_other_client() {
    let markers: Vec<(bool, bool)> = markers_after("pointer-across", 0.75, Scale::ONE);
    assert!(
        markers == vec![(true, false), (false, true)] || markers == vec![(false, true), (true, false)],
        "{markers:?}"
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn pointer_motion_within_one_half_keeps_the_keyboard_on_its_client() {
    let markers: Vec<(bool, bool)> = markers_after("pointer-within", 0.3, Scale::ONE);
    assert!(
        markers == vec![(true, false), (true, false)] || markers == vec![(false, true), (false, true)],
        "{markers:?}"
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn at_scale_two_pointer_motion_to_the_other_half_moves_the_keyboard() {
    let markers: Vec<(bool, bool)> = markers_after("pointer-scaled", 0.75, Scale::new(2.0).expect("scale"));
    assert!(
        markers == vec![(true, false), (false, true)] || markers == vec![(false, true), (true, false)],
        "{markers:?}"
    );
}
