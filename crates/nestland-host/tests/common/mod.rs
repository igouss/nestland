#![allow(dead_code)]

pub mod dmabuf_client;
pub mod keys;

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::PathBuf;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use nestland_host::buffers::BufferId;
use nestland_host::event::{Cursor, DmabufDescription, Event, Frame};
use nestland_host::geometry::OutputSize;
use nestland_host::hyprland_config::Rgb;
use nestland_host::input::Input;
use nestland_host::lifecycle::LifecycleEvent;
use nestland_host::offer::{DeviceId, DmabufOffer, FormatModifier, Fourcc, Modifier};
use nestland_host::readback::{Image, Readback};
use nestland_host::{ClientCommand, Session, SessionConfig, Window};

pub const STEP: Duration = Duration::from_millis(20);
pub const START_TIMEOUT: Duration = Duration::from_secs(20);

pub fn render_node() -> PathBuf {
    std::env::var_os("NESTLAND_RENDER_NODE").map_or_else(|| PathBuf::from("/dev/dri/renderD128"), PathBuf::from)
}

pub fn main_device() -> DeviceId {
    DeviceId(fs::metadata(render_node()).expect("render node").rdev())
}

pub fn offer_of(modifiers: &[Modifier]) -> DmabufOffer {
    let fourccs: [Fourcc; 2] = [Fourcc::XRGB8888, Fourcc::ARGB8888];
    DmabufOffer::new(
        main_device(),
        fourccs.iter().flat_map(|fourcc: &Fourcc| {
            modifiers.iter().map(|modifier: &Modifier| FormatModifier {
                fourcc: *fourcc,
                modifier: *modifier,
            })
        }),
    )
    .expect("non-empty offer")
}

pub fn test_dir(name: &str) -> PathBuf {
    let stamp: u128 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since: Duration| since.as_nanos());
    let dir: PathBuf = PathBuf::from("/var/tmp").join(format!("nestland-test-{stamp}-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("test dir");
    dir
}

pub fn config(name: &str, width: u32, height: u32, background: Rgb, modifiers: &[Modifier]) -> SessionConfig {
    let dir: PathBuf = test_dir(name);
    let mut config: SessionConfig =
        SessionConfig::new(OutputSize::new(width, height).expect("size"), offer_of(modifiers));
    config.background = background;
    config.scratch_parent = PathBuf::from("/var/tmp");
    config.hyprland_log = Some(dir.join("hyprland.log"));
    config.start_timeout = START_TIMEOUT;
    config
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consumer {
    ReleaseAndPresent,
    HoldFirstBuffer,
    NeverPresent,
}

pub struct Nest {
    pub session: Session,
    pub buffers: HashMap<BufferId, DmabufDescription>,
    pub frames: Vec<Frame>,
    pub lifecycle: Vec<LifecycleEvent>,
    pub cursors: Vec<Cursor>,
    pub removed: Vec<BufferId>,
    pub consumer: Consumer,
    pub held: Option<BufferId>,
    pub pinned: Option<BufferId>,
}

impl Nest {
    pub fn start(config: SessionConfig) -> Nest {
        Nest::with_consumer(config, Consumer::ReleaseAndPresent)
    }

    pub fn with_consumer(config: SessionConfig, consumer: Consumer) -> Nest {
        Nest {
            session: Session::start(config).expect("session start"),
            buffers: HashMap::new(),
            frames: Vec::new(),
            lifecycle: Vec::new(),
            cursors: Vec::new(),
            removed: Vec::new(),
            consumer,
            held: None,
            pinned: None,
        }
    }

    fn on_frame(&mut self, frame: Frame) {
        let id: BufferId = frame.buffer;
        self.frames.push(frame);
        match self.consumer {
            Consumer::ReleaseAndPresent => {
                if let Some(previous) = self.held.replace(id).filter(|previous: &BufferId| *previous != id) {
                    let _ = self.session.release(previous);
                }
                let _ = self.session.presented();
            }
            Consumer::HoldFirstBuffer => {
                let pinned: BufferId = *self.pinned.get_or_insert(id);
                if let Some(previous) = self
                    .held
                    .replace(id)
                    .filter(|previous: &BufferId| *previous != id && *previous != pinned)
                {
                    let _ = self.session.release(previous);
                }
                let _ = self.session.presented();
            }
            Consumer::NeverPresent => {}
        }
    }

    pub fn release_pinned(&mut self) {
        let pinned: BufferId = self.pinned.expect("a pinned buffer");
        self.consumer = Consumer::ReleaseAndPresent;
        self.session.release(pinned).expect("release");
        self.session.presented().expect("presented");
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Lifecycle(event) => self.lifecycle.push(event),
            Event::BufferAdded { id, dmabuf } => {
                self.buffers.insert(id, dmabuf);
            }
            Event::Frame(frame) => self.on_frame(frame),
            Event::BufferRemoved(id) => {
                self.buffers.remove(&id);
                self.removed.push(id);
            }
            Event::Cursor(cursor) => self.cursors.push(cursor),
        }
    }

    pub fn pump_for(&mut self, duration: Duration) {
        let until: Instant = Instant::now() + duration;
        while Instant::now() < until {
            self.pump_once(STEP);
        }
    }

    fn pump_once(&mut self, wait: Duration) -> bool {
        match self.session.events().recv_timeout(wait) {
            Ok(event) => {
                self.handle(event);
                true
            }
            Err(RecvTimeoutError::Timeout) => true,
            Err(RecvTimeoutError::Disconnected) => false,
        }
    }

    pub fn pump_until(&mut self, what: &str, timeout: Duration, mut done: impl FnMut(&mut Nest) -> bool) {
        let until: Instant = Instant::now() + timeout;
        while !done(self) {
            assert!(Instant::now() < until, "timed out after {timeout:?} waiting for {what}");
            if !self.pump_once(STEP) {
                assert!(
                    done(self),
                    "session ended while waiting for {what}: {:?}",
                    self.lifecycle
                );
                return;
            }
        }
    }

    pub fn wait_running(&mut self) {
        self.pump_until("the session to run", START_TIMEOUT, |nest: &mut Nest| {
            nest.lifecycle.contains(&LifecycleEvent::Running)
        });
    }

    pub fn wait_frames(&mut self, count: usize, timeout: Duration) {
        let target: usize = self.frames.len() + count;
        self.pump_until("frames", timeout, |nest: &mut Nest| nest.frames.len() >= target);
    }

    pub fn latest(&self) -> &Frame {
        self.frames.last().expect("at least one frame")
    }

    pub fn read_latest(&self) -> Image {
        let frame: &Frame = self.latest();
        let description: &DmabufDescription = self.buffers.get(&frame.buffer).expect("latest buffer is known");
        Readback::new(&render_node())
            .expect("readback")
            .read(description)
            .expect("read latest frame")
    }

    pub fn latest_format(&self) -> FormatModifier {
        self.buffers
            .get(&self.latest().buffer)
            .expect("latest buffer is known")
            .format
    }
}

pub const CLIENT_TIMEOUT: Duration = Duration::from_secs(20);
pub const SETTLE: Duration = Duration::from_millis(700);
pub const KEY_GAP: Duration = Duration::from_millis(8);

pub fn shell_client(script: &str, log: &std::path::Path) -> ClientCommand {
    ClientCommand {
        program: "foot".into(),
        args: vec!["--config=/dev/null".into(), "sh".into(), "-c".into(), script.into()],
        log: Some(log.to_path_buf()),
    }
}

pub fn interactive_shell(log: &std::path::Path) -> ClientCommand {
    ClientCommand {
        program: "foot".into(),
        args: vec!["--config=/dev/null".into(), "sh".into()],
        log: Some(log.to_path_buf()),
    }
}

pub fn real_desktop_window_count() -> Result<usize, String> {
    let output = std::process::Command::new("hyprctl")
        .args(["clients", "-j"])
        .output()
        .map_err(|error| format!("hyprctl: {error}"))?;
    let parsed: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|error| format!("hyprctl json: {error}"))?;
    parsed
        .as_array()
        .map(Vec::len)
        .ok_or_else(|| "hyprctl: not a list".to_owned())
}

impl Nest {
    pub fn launch(&mut self, client: ClientCommand) -> u32 {
        let expected: usize = self.session.windows().map_or(0, |w: Vec<Window>| w.len()) + 1;
        let pid: u32 = self.session.launch(client).expect("launch");
        self.pump_until("the client window to map", CLIENT_TIMEOUT, |nest: &mut Nest| {
            nest.session.windows().is_ok_and(|w: Vec<Window>| w.len() >= expected)
        });
        self.pump_for(SETTLE);
        pid
    }

    pub fn send(&mut self, inputs: &[Input]) {
        for input in inputs {
            self.session.input(*input).expect("input");
            self.pump_for(KEY_GAP);
        }
    }

    pub fn windows(&self) -> Vec<Window> {
        self.session.windows().expect("nested windows")
    }

    pub fn active(&self) -> Option<Window> {
        self.session.active_window().expect("nested active window")
    }
}

pub fn centre(window: &Window) -> (f64, f64) {
    #[allow(clippy::cast_precision_loss)]
    let centre: (f64, f64) = (
        window.at.0 as f64 + window.size.0 as f64 / 2.0,
        window.at.1 as f64 + window.size.1 as f64 / 2.0,
    );
    centre
}

pub fn animated_client(log: &std::path::Path) -> ClientCommand {
    shell_client("while :; do date +%N; sleep 0.01; done", log)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: i32,
    pub start_time: u64,
}

fn read_proc(pid: i32) -> Option<(Proc, i32)> {
    let stat: String = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let close: usize = stat.rfind(')')?;
    let rest: Vec<&str> = stat.get(close + 2..)?.split(' ').collect();
    let parent: i32 = rest.get(1)?.parse().ok()?;
    let start_time: u64 = rest.get(19)?.parse().ok()?;
    Some((Proc { pid, start_time }, parent))
}

pub fn descendants_of_this_process() -> Vec<Proc> {
    let all: Vec<(Proc, i32)> = fs::read_dir("/proc")
        .expect("/proc")
        .flatten()
        .filter_map(|entry: fs::DirEntry| entry.file_name().to_string_lossy().parse::<i32>().ok())
        .filter_map(read_proc)
        .collect();
    let mut found: Vec<Proc> = Vec::new();
    let mut frontier: Vec<i32> = vec![i32::try_from(std::process::id()).expect("pid")];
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
