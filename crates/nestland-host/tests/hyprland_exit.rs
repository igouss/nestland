mod common;

use std::path::PathBuf;
use std::time::Duration;

use common::{Nest, Proc};
use nestland_host::hyprland_config::Rgb;
use nestland_host::lifecycle::{EndReason, Exit, LifecycleEvent};
use nestland_host::offer::Modifier;

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_killed_hyprland_ends_the_session_and_leaves_nothing() {
    let dir: PathBuf = common::test_dir("exit");
    let mut nest: Nest = Nest::start(common::config(
        "exit-session",
        320,
        200,
        Rgb::new(0, 0, 0),
        &[Modifier::LINEAR],
    ));
    nest.wait_running();
    nest.launch(common::interactive_shell(&dir.join("client.log")));
    let spawned: Vec<Proc> = common::descendants_of_this_process();
    let runtime_dir: PathBuf = nest.session.runtime_dir().to_path_buf();
    let pid: i32 = i32::try_from(nest.session.hyprland_pid()).expect("pid");
    assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
    nest.pump_until("the session to end", Duration::from_secs(10), |nest: &mut Nest| {
        nest.lifecycle.len() >= 2
    });
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        (
            nest.lifecycle.clone(),
            common::still_alive(&spawned),
            runtime_dir.exists()
        ),
        (
            vec![
                LifecycleEvent::Running,
                LifecycleEvent::Ended(EndReason::HyprlandExited(Exit::Signal(9)))
            ],
            Vec::new(),
            false
        )
    );
}
