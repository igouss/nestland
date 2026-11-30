use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::os::fd::{FromRawFd as _, OwnedFd};
use std::os::unix::fs::DirBuilderExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::lifecycle::Exit;

const CLIENT_ENV_REMOVED: [&str; 8] = [
    "WAYLAND_DISPLAY",
    "WAYLAND_SOCKET",
    "HYPRLAND_INSTANCE_SIGNATURE",
    "HYPRLAND_CMD",
    "DISPLAY",
    "XDG_ACTIVATION_TOKEN",
    "DESKTOP_STARTUP_ID",
    "GHOSTTY_SURFACE_ID",
];
const PRIVATE_DIRS: [&str; 5] = ["home", "config", "cache", "data", "state"];
const LONGEST_NESTED_SOCKET_SUFFIX: usize = "/hypr//.socket2.sock".len() + 64;
const UNIX_SOCKET_PATH_MAX: usize = 107;
const REAP_TIMEOUT: Duration = Duration::from_secs(2);
const REAP_POLL: Duration = Duration::from_millis(5);

static NEXT_SCRATCH: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub(crate) struct Scratch {
    root: PathBuf,
}

impl Scratch {
    pub(crate) fn create(parent: &Path) -> io::Result<Scratch> {
        let pid: u32 = std::process::id();
        loop {
            let n: u64 = NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed);
            let root: PathBuf = parent.join(format!("nl-{pid}-{n}"));
            if root.as_os_str().len() + LONGEST_NESTED_SOCKET_SUFFIX > UNIX_SOCKET_PATH_MAX {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "scratch parent {} is too long for the nested Hyprland's socket paths",
                        parent.display()
                    ),
                ));
            }
            match fs::DirBuilder::new().mode(0o700).create(&root) {
                Ok(()) => {
                    let scratch: Scratch = Scratch { root };
                    for sub in PRIVATE_DIRS {
                        fs::DirBuilder::new().mode(0o700).create(scratch.root.join(sub))?;
                    }
                    return Ok(scratch);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    pub(crate) fn runtime_dir(&self) -> &Path {
        &self.root
    }

    fn dir(&self, sub: &str) -> PathBuf {
        self.root.join(sub)
    }

    pub(crate) fn remove(&self) -> io::Result<()> {
        match fs::remove_dir_all(&self.root) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}

fn output(log: Option<&Path>) -> io::Result<(Stdio, Stdio)> {
    match log {
        Some(path) => {
            let file: File = File::options().create(true).append(true).open(path)?;
            Ok((Stdio::from(file.try_clone()?), Stdio::from(file)))
        }
        None => Ok((Stdio::null(), Stdio::null())),
    }
}

fn own_group_and_die_with_parent(command: &mut Command) {
    command.process_group(0);
    unsafe {
        command.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

pub(crate) struct HyprlandLaunch<'a> {
    pub binary: &'a Path,
    pub config: &'a Path,
    pub host_socket_name: &'a str,
    pub log: Option<&'a Path>,
}

pub(crate) fn spawn_hyprland(scratch: &Scratch, launch: &HyprlandLaunch<'_>) -> io::Result<Child> {
    let (stdout, stderr) = output(launch.log)?;
    let mut command: Command = Command::new(launch.binary);
    command
        .arg("--config")
        .arg(launch.config)
        .env_clear()
        .env(
            "PATH",
            std::env::var_os("PATH").unwrap_or_else(|| OsString::from("/usr/local/bin:/usr/bin")),
        )
        .env("HOME", scratch.dir("home"))
        .env("XDG_RUNTIME_DIR", scratch.runtime_dir())
        .env("XDG_CONFIG_HOME", scratch.dir("config"))
        .env("XDG_CACHE_HOME", scratch.dir("cache"))
        .env("XDG_DATA_HOME", scratch.dir("data"))
        .env("XDG_STATE_HOME", scratch.dir("state"))
        .env("WAYLAND_DISPLAY", launch.host_socket_name)
        .env("HYPRLAND_NO_SD_VARS", "1")
        .env("HYPRLAND_NO_SD_NOTIFY", "1")
        .env("LIBSEAT_BACKEND", "seatd")
        .env("SEATD_SOCK", scratch.runtime_dir().join("no-seatd.sock"))
        .env("LANG", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr);
    own_group_and_die_with_parent(&mut command);
    command.spawn()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientCommand {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub log: Option<PathBuf>,
}

pub(crate) fn spawn_client(client: &ClientCommand, nested_socket: &Path) -> io::Result<Child> {
    let (stdout, stderr) = output(client.log.as_deref())?;
    let mut command: Command = Command::new(&client.program);
    command.args(&client.args);
    for key in CLIENT_ENV_REMOVED {
        command.env_remove(key);
    }
    command
        .env("WAYLAND_DISPLAY", nested_socket)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr);
    own_group_and_die_with_parent(&mut command);
    command.spawn()
}

pub(crate) fn pidfd(child: &Child) -> io::Result<OwnedFd> {
    let pid: libc::pid_t =
        libc::pid_t::try_from(child.id()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let fd: libc::c_long = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd: i32 = i32::try_from(fd).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

pub(crate) fn exit_of(status: std::process::ExitStatus) -> Exit {
    use std::os::unix::process::ExitStatusExt as _;
    match (status.code(), status.signal()) {
        (Some(code), _) => Exit::Code(code),
        (None, Some(signal)) => Exit::Signal(signal),
        (None, None) => Exit::Code(-1),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Proc {
    pid: i32,
    start_time: u64,
}

fn read_proc(pid: i32) -> Option<(Proc, i32)> {
    let stat: String = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let close: usize = stat.rfind(')')?;
    let rest: Vec<&str> = stat.get(close + 2..)?.split(' ').collect();
    let parent: i32 = rest.get(1)?.parse().ok()?;
    let start_time: u64 = rest.get(19)?.parse().ok()?;
    Some((Proc { pid, start_time }, parent))
}

fn descendants(roots: &[i32]) -> Vec<Proc> {
    let all: Vec<(Proc, i32)> = fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry: fs::DirEntry| entry.file_name().to_string_lossy().parse::<i32>().ok())
        .filter_map(read_proc)
        .collect();
    let mut found: Vec<Proc> = Vec::new();
    let mut frontier: HashSet<i32> = roots.iter().copied().collect();
    while !frontier.is_empty() {
        let next: Vec<Proc> = all
            .iter()
            .filter(|(proc, ppid): &&(Proc, i32)| frontier.contains(ppid) && !found.contains(proc))
            .map(|(proc, _): &(Proc, i32)| proc.clone())
            .collect();
        frontier = next.iter().map(|proc: &Proc| proc.pid).collect();
        found.extend(next);
    }
    found
}

fn alive(proc: &Proc) -> bool {
    read_proc(proc.pid).is_some_and(|(now, _): (Proc, i32)| now.start_time == proc.start_time)
}

fn signal_group(child: &Child) {
    if let Ok(pgid) = libc::pid_t::try_from(child.id()) {
        unsafe {
            libc::kill(-pgid, libc::SIGKILL);
        }
    }
}

fn reap(child: &mut Child) {
    let deadline: Instant = Instant::now() + REAP_TIMEOUT;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => std::thread::sleep(REAP_POLL),
        }
    }
}

pub(crate) fn terminate(children: &mut [Child]) {
    let roots: Vec<i32> = children
        .iter()
        .filter_map(|child: &Child| i32::try_from(child.id()).ok())
        .collect();
    let tree: Vec<Proc> = descendants(&roots);
    for child in children.iter() {
        signal_group(child);
    }
    for proc in tree.iter().filter(|proc: &&Proc| alive(proc)) {
        unsafe {
            libc::kill(proc.pid, libc::SIGKILL);
        }
    }
    for child in children.iter_mut() {
        reap(child);
    }
}
