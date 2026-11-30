#![allow(dead_code)]

pub mod keys;

use std::collections::HashMap;
use std::fs;
use std::io::{Read as _, Write as _};
use std::os::unix::fs::MetadataExt as _;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use nestland_host::buffers::BufferId;
use nestland_host::event::{Cursor, DmabufDescription, Event, Frame};
use nestland_host::geometry::OutputSize;
use nestland_host::hyprland_config::{Rgb, Scale};
use nestland_host::input::Input;
use nestland_host::lifecycle::LifecycleEvent;
use nestland_host::offer::{DeviceId, DmabufOffer, FormatModifier, Fourcc, Modifier};
use nestland_host::readback::{Image, Readback};
use nestland_host::{ClientCommand, Session, SessionConfig, Window};

pub const STEP: Duration = Duration::from_millis(20);
pub const START_TIMEOUT: Duration = Duration::from_secs(20);
pub const APP_TIMEOUT: Duration = Duration::from_secs(30);
pub const KEY_GAP: Duration = Duration::from_millis(15);

pub fn render_node() -> PathBuf {
    std::env::var_os("NESTLAND_RENDER_NODE").map_or_else(|| PathBuf::from("/dev/dri/renderD128"), PathBuf::from)
}

pub fn main_device() -> DeviceId {
    DeviceId(fs::metadata(render_node()).expect("render node").rdev())
}

pub fn test_dir(name: &str) -> PathBuf {
    let stamp: u128 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since: Duration| since.as_nanos());
    let dir: PathBuf = PathBuf::from("/var/tmp").join(format!("nestland-app-{stamp}-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("test dir");
    dir
}

pub struct Outer {
    pub session: Session,
    pub dir: PathBuf,
    pub buffers: HashMap<BufferId, DmabufDescription>,
    pub frames: Vec<Frame>,
    pub lifecycle: Vec<LifecycleEvent>,
    held: Option<BufferId>,
    watch: Option<Watch>,
    apps: Vec<u32>,
    pub cursors: Vec<String>,
}

pub struct Watch {
    point: (u32, u32),
    readback: Readback,
    pub samples: Vec<Option<Rgb>>,
}

impl Outer {
    pub fn start(name: &str, width: u32, height: u32) -> Outer {
        Outer::start_scaled(name, width, height, Scale::ONE)
    }

    pub fn start_scaled(name: &str, width: u32, height: u32, scale: Scale) -> Outer {
        let dir: PathBuf = test_dir(name);
        let offer: DmabufOffer = DmabufOffer::new(
            main_device(),
            [Fourcc::XRGB8888, Fourcc::ARGB8888].map(|fourcc: Fourcc| FormatModifier {
                fourcc,
                modifier: Modifier::LINEAR,
            }),
        )
        .expect("offer");
        let mut config: SessionConfig = SessionConfig::new(OutputSize::new(width, height).expect("size"), offer);
        config.background = Rgb::new(0x10, 0x10, 0x10);
        config.scale = scale;
        config.scratch_parent = PathBuf::from("/var/tmp");
        config.hyprland_log = Some(dir.join("outer-hyprland.log"));
        config.start_timeout = START_TIMEOUT;
        let mut outer: Outer = Outer {
            session: Session::start(config).expect("outer session"),
            dir,
            buffers: HashMap::new(),
            frames: Vec::new(),
            lifecycle: Vec::new(),
            held: None,
            watch: None,
            apps: Vec::new(),
            cursors: Vec::new(),
        };
        outer.pump_until("the outer session to run", START_TIMEOUT, |outer: &mut Outer| {
            outer.lifecycle.contains(&LifecycleEvent::Running)
        });
        outer
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Lifecycle(event) => self.lifecycle.push(event),
            Event::BufferAdded { id, dmabuf } => {
                self.buffers.insert(id, dmabuf);
            }
            Event::Frame(frame) => {
                let id: BufferId = frame.buffer;
                if let (Some(watch), Some(description)) = (self.watch.as_mut(), self.buffers.get(&id)) {
                    let sample: Option<Rgb> = watch
                        .readback
                        .read(description)
                        .ok()
                        .and_then(|image: Image| image.pixel(watch.point.0, watch.point.1));
                    watch.samples.push(sample);
                }
                self.frames.push(frame);
                if let Some(previous) = self.held.replace(id).filter(|previous: &BufferId| *previous != id) {
                    let _ = self.session.release(previous);
                }
                let _ = self.session.presented();
            }
            Event::BufferRemoved(id) => {
                self.buffers.remove(&id);
            }
            Event::Cursor(cursor) => self.cursors.push(cursor_kind(&cursor)),
        }
    }

    fn pump_once(&mut self) -> bool {
        match self.session.events().recv_timeout(STEP) {
            Ok(event) => {
                self.handle(event);
                true
            }
            Err(RecvTimeoutError::Timeout) => true,
            Err(RecvTimeoutError::Disconnected) => false,
        }
    }

    pub fn pump_for(&mut self, duration: Duration) {
        let until: Instant = Instant::now() + duration;
        while Instant::now() < until && self.pump_once() {}
    }

    pub fn pump_until(&mut self, what: &str, timeout: Duration, mut done: impl FnMut(&mut Outer) -> bool) {
        let until: Instant = Instant::now() + timeout;
        while !done(self) {
            assert!(Instant::now() < until, "timed out after {timeout:?} waiting for {what}");
            assert!(
                self.pump_once(),
                "outer session ended while waiting for {what}: {:?}",
                self.lifecycle
            );
        }
    }

    pub fn launch_app(&mut self, args: &[&str]) -> (u32, Window) {
        self.launch_program(env!("CARGO_BIN_EXE_nestland"), args)
    }

    pub fn launch_program(&mut self, program: &str, args: &[&str]) -> (u32, Window) {
        let pid: u32 = self
            .session
            .launch(ClientCommand {
                program: program.into(),
                args: args.iter().map(|arg: &&str| std::ffi::OsString::from(*arg)).collect(),
                log: Some(self.dir.join("app.log")),
            })
            .expect("launch the app");
        self.apps.push(pid);
        self.pump_until("the app window to map", APP_TIMEOUT, |outer: &mut Outer| {
            outer.window_of(pid).is_some()
        });
        let window: Window = self.window_of(pid).expect("app window");
        (pid, window)
    }

    pub fn window_of(&self, pid: u32) -> Option<Window> {
        self.session
            .windows()
            .ok()?
            .into_iter()
            .find(|window: &Window| window.pid == i64::from(pid))
    }

    pub fn read_latest(&self) -> Image {
        let frame: &Frame = self.frames.last().expect("a frame");
        let description: &DmabufDescription = self.buffers.get(&frame.buffer).expect("latest buffer");
        Readback::new(&render_node())
            .expect("readback")
            .read(description)
            .expect("read latest frame")
    }

    pub fn watch(&mut self, point: (u32, u32)) {
        self.watch = Some(Watch {
            point,
            readback: Readback::new(&render_node()).expect("readback"),
            samples: Vec::new(),
        });
    }

    pub fn samples(&self) -> Vec<Option<Rgb>> {
        self.watch
            .as_ref()
            .map_or_else(Vec::new, |watch: &Watch| watch.samples.clone())
    }

    pub fn wait_for_log(&mut self, needle: &str, timeout: Duration) {
        self.pump_until(needle, timeout, |outer: &mut Outer| outer.app_log().contains(needle));
    }

    pub fn app_log(&self) -> String {
        fs::read_to_string(self.dir.join("app.log")).unwrap_or_default()
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

impl Outer {
    pub fn send(&mut self, inputs: &[Input]) {
        for input in inputs {
            self.session.input(*input).expect("input");
            self.pump_for(KEY_GAP);
        }
    }

    pub fn active_pid(&self) -> Option<i64> {
        self.session
            .active_window()
            .ok()
            .flatten()
            .map(|window: Window| window.pid)
    }

    pub fn dispatch(&self, request: &str) -> String {
        let hypr: PathBuf = self.session.runtime_dir().join("hypr");
        let instance: PathBuf = fs::read_dir(&hypr)
            .expect("the outer nest's hypr directory")
            .flatten()
            .map(|entry: fs::DirEntry| entry.path())
            .find(|path: &PathBuf| path.join(".socket.sock").exists())
            .expect("the outer nest's IPC socket");
        let mut stream: UnixStream = UnixStream::connect(instance.join(".socket.sock")).expect("connect");
        stream
            .write_all(format!("dispatch {request}").as_bytes())
            .expect("send");
        let mut reply: String = String::new();
        let _ = stream.read_to_string(&mut reply);
        reply
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: i32,
    pub start_time: u64,
    pub name: String,
}

fn read_proc(pid: i32) -> Option<(Proc, i32)> {
    let stat: String = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let open: usize = stat.find('(')?;
    let close: usize = stat.rfind(')')?;
    let name: String = stat.get(open + 1..close)?.to_owned();
    let rest: Vec<&str> = stat.get(close + 2..)?.split(' ').collect();
    if rest.first() == Some(&"Z") {
        return None;
    }
    let parent: i32 = rest.get(1)?.parse().ok()?;
    let start_time: u64 = rest.get(19)?.parse().ok()?;
    Some((Proc { pid, start_time, name }, parent))
}

pub fn descendants_of(root: u32) -> Vec<Proc> {
    let all: Vec<(Proc, i32)> = fs::read_dir("/proc")
        .expect("/proc")
        .flatten()
        .filter_map(|entry: fs::DirEntry| entry.file_name().to_string_lossy().parse::<i32>().ok())
        .filter_map(read_proc)
        .collect();
    let mut found: Vec<Proc> = Vec::new();
    let mut frontier: Vec<i32> = vec![i32::try_from(root).expect("pid")];
    while !frontier.is_empty() {
        let next: Vec<Proc> = all
            .iter()
            .filter(|(proc, parent): &&(Proc, i32)| frontier.contains(parent) && !found.contains(proc))
            .map(|(proc, _): &(Proc, i32)| proc.clone())
            .collect();
        frontier = next.iter().map(|proc: &Proc| proc.pid).collect();
        found.extend(next);
    }
    found
}

pub fn still_alive(procs: &[Proc]) -> Vec<Proc> {
    procs
        .iter()
        .filter(|proc: &&Proc| {
            read_proc(proc.pid).is_some_and(|(now, _): (Proc, i32)| now.start_time == proc.start_time)
        })
        .cloned()
        .collect()
}

pub fn alive(pid: u32) -> bool {
    i32::try_from(pid).ok().and_then(read_proc).is_some()
}

fn cursor_kind(cursor: &Cursor) -> String {
    match cursor {
        Cursor::Hidden => "hidden".to_owned(),
        Cursor::Named(name) => format!("named {name}"),
        Cursor::Image(_) => "image".to_owned(),
        Cursor::Buffer(_) => "buffer".to_owned(),
    }
}

pub fn window_point(window: &Window, fx: f64, fy: f64) -> (u32, u32) {
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let point: (u32, u32) = (
        (window.at.0 as f64 + window.size.0 as f64 * fx) as u32,
        (window.at.1 as f64 + window.size.1 as f64 * fy) as u32,
    );
    point
}

pub fn exists(path: &Path) -> bool {
    path.exists()
}

pub const APP_EXIT_TIMEOUT: Duration = Duration::from_secs(5);

impl Outer {
    pub fn terminate_app(&mut self, pid: u32) {
        let target: i32 = i32::try_from(pid).expect("pid");
        unsafe { libc::kill(target, libc::SIGTERM) };
        let until: Instant = Instant::now() + APP_EXIT_TIMEOUT;
        while alive(pid) && Instant::now() < until {
            self.pump_for(STEP);
        }
    }
}

impl Drop for Outer {
    fn drop(&mut self) {
        for pid in std::mem::take(&mut self.apps) {
            if alive(pid) {
                self.terminate_app(pid);
            }
        }
    }
}
