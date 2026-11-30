use std::fmt;
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

const TIMEOUT: Duration = Duration::from_secs(3);
const SOCKET: &str = ".socket.sock";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub address: String,
    pub pid: i64,
    pub class: String,
    pub title: String,
    pub at: (i64, i64),
    pub size: (i64, i64),
}

#[derive(Debug)]
pub enum IpcError {
    NotReady,
    Io(io::Error),
    Reply { request: &'static str, reply: String },
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IpcError::NotReady => f.write_str("the nested Hyprland has not created its IPC socket yet"),
            IpcError::Io(error) => write!(f, "nested Hyprland IPC: {error}"),
            IpcError::Reply { request, reply } => {
                write!(f, "nested Hyprland IPC {request}: unexpected reply {reply:?}")
            }
        }
    }
}

impl std::error::Error for IpcError {}

impl From<io::Error> for IpcError {
    fn from(error: io::Error) -> IpcError {
        IpcError::Io(error)
    }
}

fn pair(value: &Value, key: &str) -> Option<(i64, i64)> {
    let items: &Vec<Value> = value.get(key)?.as_array()?;
    Some((items.first()?.as_i64()?, items.get(1)?.as_i64()?))
}

fn window(value: &Value) -> Option<Window> {
    let address: String = value.get("address")?.as_str()?.to_owned();
    if address.is_empty() {
        return None;
    }
    Some(Window {
        address,
        pid: value.get("pid")?.as_i64()?,
        class: value.get("class")?.as_str()?.to_owned(),
        title: value.get("title")?.as_str()?.to_owned(),
        at: pair(value, "at")?,
        size: pair(value, "size")?,
    })
}

fn socket(runtime_dir: &Path) -> Result<PathBuf, IpcError> {
    fs::read_dir(runtime_dir.join("hypr"))
        .map_err(|_| IpcError::NotReady)?
        .flatten()
        .map(|entry: fs::DirEntry| entry.path().join(SOCKET))
        .find(|path: &PathBuf| path.exists())
        .ok_or(IpcError::NotReady)
}

fn request(runtime_dir: &Path, request: &'static str) -> Result<Value, IpcError> {
    let mut stream: UnixStream = UnixStream::connect(socket(runtime_dir)?)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.write_all(request.as_bytes())?;
    let mut reply: String = String::new();
    stream.read_to_string(&mut reply)?;
    serde_json::from_str(&reply).map_err(|_| IpcError::Reply { request, reply })
}

pub(crate) fn windows(runtime_dir: &Path) -> Result<Vec<Window>, IpcError> {
    let reply: Value = request(runtime_dir, "j/clients")?;
    match reply.as_array() {
        Some(items) => Ok(items.iter().filter_map(window).collect()),
        None => Err(IpcError::Reply {
            request: "j/clients",
            reply: reply.to_string(),
        }),
    }
}

pub(crate) fn active_window(runtime_dir: &Path) -> Result<Option<Window>, IpcError> {
    request(runtime_dir, "j/activewindow").map(|reply: Value| window(&reply))
}

pub(crate) fn nested_wayland_socket(runtime_dir: &Path) -> Option<PathBuf> {
    fs::read_dir(runtime_dir)
        .ok()?
        .flatten()
        .map(|entry: fs::DirEntry| entry.path())
        .find(|path: &PathBuf| {
            path.file_name()
                .and_then(|name: &std::ffi::OsStr| name.to_str())
                .is_some_and(|name: &str| {
                    name.starts_with("wayland-")
                        && Path::new(name)
                            .extension()
                            .is_none_or(|ext: &std::ffi::OsStr| ext != "lock")
                })
        })
}
