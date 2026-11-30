mod common;

use std::time::Duration;

use common::Nest;
use nestland_host::geometry::OutputSize;
use nestland_host::hyprland_config::Rgb;
use nestland_host::lifecycle::LifecycleEvent;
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

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn after_a_resize_the_next_frames_have_the_new_size() {
    let mut nest: Nest = Nest::start(common::config("resize", 320, 200, BACKGROUND, &[Modifier::LINEAR]));
    nest.wait_running();
    nest.session
        .resize(OutputSize::new(400, 300).expect("size"))
        .expect("resize");
    nest.pump_until("a 400x300 frame", Duration::from_secs(10), |nest: &mut Nest| {
        nest.frames
            .last()
            .is_some_and(|frame| (frame.width, frame.height) == (400, 300))
    });
    assert_eq!(nest.read_latest().centre(), Some(BACKGROUND));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn without_a_resize_frames_keep_their_size() {
    let mut nest: Nest = Nest::start(common::config("no-resize", 320, 200, BACKGROUND, &[Modifier::LINEAR]));
    nest.wait_running();
    nest.pump_for(Duration::from_secs(1));
    assert_eq!((nest.latest().width, nest.latest().height), (320, 200));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_running_session_announces_no_end() {
    let mut nest: Nest = Nest::start(common::config("no-end", 320, 200, BACKGROUND, &[Modifier::LINEAR]));
    nest.wait_running();
    nest.pump_for(Duration::from_secs(1));
    assert_eq!(nest.lifecycle, vec![LifecycleEvent::Running]);
}
