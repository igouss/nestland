mod common;

use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::PathBuf;

use nestland_host::guard::{self, GuardError};
use nestland_host::offer::DeviceId;

fn dir_linking(name: &str, target: &str) -> PathBuf {
    let dir: PathBuf = common::test_dir(name);
    std::os::unix::fs::symlink(target, dir.join("node")).expect("symlink");
    dir
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a DRM render node")]
fn the_visible_nodes_all_belong_to_the_main_device() {
    assert!(guard::ensure_only_device(common::main_device()).is_ok());
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a DRM render node")]
fn an_empty_directory_is_accepted() {
    let dir: PathBuf = common::test_dir("guard-empty");
    assert!(guard::ensure_only_device_in(&dir, common::main_device()).is_ok());
}

fn device_with_a_parent_outside_drm() -> DeviceId {
    fs::read_dir("/sys/dev/char")
        .expect("sysfs")
        .flatten()
        .filter(|entry: &fs::DirEntry| entry.path().join("device").exists())
        .find_map(|entry: fs::DirEntry| {
            let name: String = entry.file_name().to_string_lossy().into_owned();
            let (major, minor) = name.split_once(':')?;
            let (major, minor): (u32, u32) = (major.parse().ok()?, minor.parse().ok()?);
            (major != 226).then(|| DeviceId(libc::makedev(major, minor)))
        })
        .expect("a non-DRM character device with a sysfs parent")
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a DRM render node")]
fn a_node_of_another_device_is_refused() {
    let dir: PathBuf = dir_linking("guard-foreign", &common::render_node().to_string_lossy());
    assert!(matches!(
        guard::ensure_only_device_in(&dir, device_with_a_parent_outside_drm()),
        Err(GuardError::ForeignDevice { .. })
    ));
}

#[test]
fn a_main_device_without_a_parent_is_refused() {
    let null: DeviceId = DeviceId(fs::metadata("/dev/null").expect("null").rdev());
    assert!(matches!(
        guard::ensure_only_device_in(&common::test_dir("guard-orphan"), null),
        Err(GuardError::UnknownDevice { .. })
    ));
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a DRM render node")]
fn a_character_device_outside_drm_is_ignored() {
    let dir: PathBuf = dir_linking("guard-null", "/dev/null");
    assert!(guard::ensure_only_device_in(&dir, common::main_device()).is_ok());
}
