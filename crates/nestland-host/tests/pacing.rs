mod common;

use std::path::PathBuf;
use std::time::Duration;

use common::{Consumer, Nest};
use nestland_host::hyprland_config::Rgb;
use nestland_host::offer::Modifier;

const WINDOW: Duration = Duration::from_secs(2);

fn animated(name: &str, consumer: Consumer) -> Nest {
    let dir: PathBuf = common::test_dir(name);
    let mut nest: Nest = Nest::with_consumer(
        common::config(name, 320, 200, Rgb::new(0, 0, 0), &[Modifier::LINEAR]),
        consumer,
    );
    nest.wait_running();
    nest.launch(common::animated_client(&dir.join("client.log")));
    nest
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn without_presenting_the_nest_commits_no_new_frames() {
    let mut nest: Nest = animated("never-present", Consumer::NeverPresent);
    let before: usize = nest.frames.len();
    nest.pump_for(WINDOW);
    assert_eq!(nest.frames.len() - before, 0);
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn one_presentation_lets_the_nest_commit_one_frame() {
    let mut nest: Nest = animated("present-once", Consumer::NeverPresent);
    nest.pump_for(WINDOW);
    let before: usize = nest.frames.len();
    nest.session.presented().expect("presented");
    nest.pump_for(WINDOW);
    assert_eq!(nest.frames.len() - before, 1);
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn presenting_every_frame_lets_the_nest_animate() {
    let mut nest: Nest = animated("present-always", Consumer::ReleaseAndPresent);
    let before: usize = nest.frames.len();
    nest.pump_for(WINDOW);
    assert!(nest.frames.len() - before >= 20);
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn hyprland_recommits_its_first_buffer_once_without_a_frame_callback() {
    let mut nest: Nest = Nest::with_consumer(
        common::config("first-recommit", 320, 200, Rgb::new(0, 0, 0), &[Modifier::LINEAR]),
        Consumer::NeverPresent,
    );
    nest.wait_running();
    nest.pump_for(WINDOW);
    assert_eq!(
        nest.frames.iter().map(|frame| frame.buffer).collect::<Vec<_>>(),
        vec![nest.frames[0].buffer, nest.frames[0].buffer]
    );
}
