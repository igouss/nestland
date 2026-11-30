mod common;

use std::path::PathBuf;

use common::{Nest, Proc};
use nestland_host::hyprland_config::Rgb;
use nestland_host::offer::Modifier;

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn dropping_the_session_leaves_no_process_and_no_directory() {
    let dir: PathBuf = common::test_dir("drop");
    let mut nest: Nest = Nest::start(common::config(
        "drop-session",
        320,
        200,
        Rgb::new(0, 0, 0),
        &[Modifier::LINEAR],
    ));
    nest.wait_running();
    nest.launch(common::interactive_shell(&dir.join("client.log")));
    let spawned: Vec<Proc> = common::descendants_of_this_process();
    let runtime_dir: PathBuf = nest.session.runtime_dir().to_path_buf();
    drop(nest);
    assert_eq!(
        (common::still_alive(&spawned), runtime_dir.exists(), spawned.len() >= 3),
        (Vec::new(), false, true)
    );
}
