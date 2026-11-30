use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::PathBuf;

use nestland_host::offer::DeviceId;

pub fn render_node() -> PathBuf {
    std::env::var_os("NESTLAND_RENDER_NODE").map_or_else(|| PathBuf::from("/dev/dri/renderD128"), PathBuf::from)
}

pub fn main_device() -> DeviceId {
    DeviceId(fs::metadata(render_node()).expect("render node").rdev())
}

pub fn test_dir(name: &str) -> PathBuf {
    let dir: PathBuf = PathBuf::from("/var/tmp").join(format!("nestland-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("test dir");
    dir
}
