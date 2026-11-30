mod common;

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use common::{Consumer, Nest};
use nestland_host::buffers::BufferId;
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
    nest.pump_for(WINDOW);
    nest
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_superseded_buffer_the_consumer_holds_is_never_committed_again() {
    let nest: Nest = animated("held", Consumer::HoldFirstBuffer);
    let pinned: BufferId = nest.pinned.expect("a pinned buffer");
    let superseded: usize = nest
        .frames
        .iter()
        .position(|frame| frame.buffer != pinned)
        .expect("a newer buffer");
    assert!(nest.frames[superseded..].iter().all(|frame| frame.buffer != pinned));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn while_the_consumer_holds_a_superseded_buffer_the_nest_waits() {
    let mut nest: Nest = animated("held-waits", Consumer::HoldFirstBuffer);
    let before: usize = nest.frames.len();
    nest.pump_for(WINDOW);
    assert_eq!(nest.frames.len(), before);
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn releasing_the_held_buffer_lets_the_nest_animate_again() {
    let mut nest: Nest = animated("held-released", Consumer::HoldFirstBuffer);
    let before: usize = nest.frames.len();
    nest.release_pinned();
    nest.pump_for(WINDOW);
    assert!(nest.frames.len() - before >= 20);
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn released_buffers_are_committed_again() {
    let nest: Nest = animated("released", Consumer::ReleaseAndPresent);
    let distinct: HashSet<BufferId> = nest.frames.iter().map(|frame| frame.buffer).collect();
    assert!(distinct.len() < nest.frames.len());
}
