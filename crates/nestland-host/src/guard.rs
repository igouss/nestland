use std::fmt;
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _};
use std::path::{Path, PathBuf};

use crate::offer::DeviceId;

pub const DRI_DIR: &str = "/dev/dri";
const DRM_MAJOR: u32 = 226;

#[derive(Debug)]
pub enum GuardError {
    ForeignDevice { node: PathBuf },
    UnknownDevice { node: PathBuf },
    Unreadable { path: PathBuf, error: io::Error },
}

impl fmt::Display for GuardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GuardError::ForeignDevice { node } => write!(
                f,
                "refusing to start: {} belongs to another GPU and would be opened by Mesa's device enumeration; hide it (see scripts/guarded-run)",
                node.display()
            ),
            GuardError::UnknownDevice { node } => {
                write!(
                    f,
                    "refusing to start: cannot tell which GPU {} belongs to",
                    node.display()
                )
            }
            GuardError::Unreadable { path, error } => write!(f, "cannot inspect {}: {error}", path.display()),
        }
    }
}

impl std::error::Error for GuardError {}

pub fn ensure_only_device(main: DeviceId) -> Result<(), GuardError> {
    ensure_only_device_in(Path::new(DRI_DIR), main)
}

pub fn ensure_only_device_in(dri: &Path, main: DeviceId) -> Result<(), GuardError> {
    let main_parent: PathBuf = device_parent(main).ok_or_else(|| GuardError::UnknownDevice {
        node: PathBuf::from(format!("{}:{}", libc::major(main.0), libc::minor(main.0))),
    })?;
    let entries: fs::ReadDir = fs::read_dir(dri).map_err(|error: io::Error| GuardError::Unreadable {
        path: dri.to_path_buf(),
        error,
    })?;
    for entry in entries.flatten() {
        let node: PathBuf = entry.path();
        let Ok(metadata) = fs::metadata(&node) else {
            continue;
        };
        if !is_drm_node(&metadata) {
            continue;
        }
        match device_parent(DeviceId(metadata.rdev())) {
            Some(parent) if parent == main_parent => {}
            Some(_) => return Err(GuardError::ForeignDevice { node }),
            None => return Err(GuardError::UnknownDevice { node }),
        }
    }
    Ok(())
}

fn is_drm_node(metadata: &Metadata) -> bool {
    metadata.file_type().is_char_device() && libc::major(metadata.rdev()) == DRM_MAJOR
}

fn device_parent(id: DeviceId) -> Option<PathBuf> {
    fs::canonicalize(format!(
        "/sys/dev/char/{}:{}/device",
        libc::major(id.0),
        libc::minor(id.0)
    ))
    .ok()
}
