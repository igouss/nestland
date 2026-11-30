mod common;

use std::time::{Duration, Instant};

use common::{Outer, Proc};
use nestland_host::Window;

const EXIT_TIMEOUT: Duration = Duration::from_secs(10);

fn with_a_client(name: &str) -> (Outer, u32, Vec<Proc>) {
    let mut outer: Outer = Outer::start(name, 800, 600);
    let (pid, _): (u32, Window) = outer.launch_app(&["--modifier", "linear", "--exec", "foot --config=/dev/null"]);
    outer.wait_for_log("launched foot", common::APP_TIMEOUT);
    outer.pump_for(Duration::from_secs(1));
    let procs: Vec<Proc> = common::descendants_of(pid);
    (outer, pid, procs)
}

fn wait_exit(outer: &mut Outer, pid: u32) {
    let until: Instant = Instant::now() + EXIT_TIMEOUT;
    while common::alive(pid) && Instant::now() < until {
        outer.pump_for(Duration::from_millis(50));
    }
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn the_app_runs_a_nested_hyprland_and_its_client() {
    let (_outer, _, procs) = with_a_client("close-before");
    let names: Vec<&str> = procs.iter().map(|proc: &Proc| proc.name.as_str()).collect();
    assert!(names.contains(&"Hyprland") && names.contains(&"foot"), "{names:?}");
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn closing_the_window_leaves_no_process_behind() {
    let (mut outer, pid, procs) = with_a_client("close");
    assert_eq!(outer.active_pid(), Some(i64::from(pid)));
    let reply: String = outer.dispatch("hl.dsp.window.close()");
    assert_eq!(reply, "ok");
    wait_exit(&mut outer, pid);
    assert_eq!(
        (common::alive(pid), common::still_alive(&procs)),
        (false, Vec::new()),
        "app log:\n{}",
        outer.app_log()
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn without_a_close_the_app_keeps_running() {
    let (mut outer, pid, _) = with_a_client("no-close");
    wait_exit(&mut outer, pid);
    assert!(common::alive(pid));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn terminating_the_app_leaves_no_process_behind() {
    let (mut outer, pid, procs) = with_a_client("terminate");
    outer.terminate_app(pid);
    assert_eq!(
        (common::alive(pid), common::still_alive(&procs)),
        (false, Vec::new()),
        "app log:\n{}",
        outer.app_log()
    );
}
