mod common;

use std::path::PathBuf;
use std::time::Duration;

use common::{Nest, keys};
use nestland_host::Window;
use nestland_host::hyprland_config::Rgb;
use nestland_host::input::Input;
use nestland_host::offer::Modifier;

const BACKGROUND: Rgb = Rgb::new(0x20, 0x20, 0x40);
const TYPING_SETTLE: Duration = Duration::from_millis(1500);

fn nest(name: &str) -> (Nest, PathBuf) {
    let dir: PathBuf = common::test_dir(name);
    let mut nest: Nest = Nest::start(common::config(name, 640, 400, BACKGROUND, &[Modifier::LINEAR]));
    nest.wait_running();
    (nest, dir)
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_fresh_nest_has_no_windows() {
    let (nest, _) = nest("no-windows");
    assert_eq!(nest.windows(), Vec::<Window>::new());
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_launched_client_appears_in_the_nested_window_list() {
    let (mut nest, dir) = nest("launch");
    let pid: u32 = nest.launch(common::interactive_shell(&dir.join("client.log")));
    assert_eq!(
        nest.windows().iter().map(|w: &Window| w.pid).collect::<Vec<i64>>(),
        vec![i64::from(pid)]
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_launched_client_leaves_the_real_desktop_untouched() {
    let before: Result<usize, String> = common::real_desktop_window_count();
    let (mut nest, dir) = nest("real-desktop");
    nest.launch(common::interactive_shell(&dir.join("client.log")));
    assert_eq!(common::real_desktop_window_count(), before);
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn typed_text_reaches_the_focused_client() {
    let (mut nest, dir) = nest("typing");
    nest.launch(common::interactive_shell(&dir.join("client.log")));
    let marker: PathBuf = dir.join("typed");
    nest.send(&keys::typed(&format!("touch {}\n", marker.display())));
    nest.pump_for(TYPING_SETTLE);
    assert!(marker.exists());
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn without_typing_no_marker_appears() {
    let (mut nest, dir) = nest("not-typing");
    nest.launch(common::interactive_shell(&dir.join("client.log")));
    nest.pump_for(TYPING_SETTLE);
    assert!(!dir.join("typed").exists());
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn the_callers_modifier_state_shifts_a_key() {
    let (mut nest, dir) = nest("modifiers");
    nest.launch(common::interactive_shell(&dir.join("client.log")));
    let mut inputs: Vec<Input> = keys::typed(&format!("touch {}/", dir.display()));
    inputs.extend(keys::shifted_by_modifier_state('m'));
    inputs.extend(keys::typed("\n"));
    nest.send(&inputs);
    nest.pump_for(TYPING_SETTLE);
    assert!(dir.join("M").exists());
}

fn two_clients(name: &str) -> (Nest, Window, Window) {
    let (mut nest, dir) = nest(name);
    nest.launch(common::interactive_shell(&dir.join("first.log")));
    nest.launch(common::interactive_shell(&dir.join("second.log")));
    let active: Window = nest.active().expect("an active window");
    let other: Window = nest
        .windows()
        .into_iter()
        .find(|w: &Window| w.address != active.address)
        .expect("a second window");
    (nest, active, other)
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn pointer_motion_moves_focus_to_the_window_under_it() {
    let (mut nest, _, other) = two_clients("pointer");
    let (x, y) = common::centre(&other);
    nest.send(&[
        Input::PointerMotion { x: x - 1.0, y: y - 1.0 },
        Input::PointerMotion { x, y },
    ]);
    nest.pump_for(common::SETTLE);
    assert_eq!(nest.active().map(|w: Window| w.address), Some(other.address));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn without_pointer_motion_focus_stays() {
    let (mut nest, active, _) = two_clients("no-pointer");
    nest.pump_for(common::SETTLE);
    assert_eq!(nest.active().map(|w: Window| w.address), Some(active.address));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn pointer_motion_over_a_client_delivers_a_cursor() {
    let (mut nest, _, other) = two_clients("cursor");
    let (x, y) = common::centre(&other);
    nest.send(&[Input::PointerMotion { x, y }]);
    nest.pump_for(common::SETTLE);
    assert!(!nest.cursors.is_empty());
}
