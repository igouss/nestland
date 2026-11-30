#![allow(dead_code)]

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use nestland_host::buffers::BufferId;
use nestland_host::event::{DmabufDescription, Event, Frame};
use nestland_host::geometry::OutputSize;
use nestland_host::hyprland_config::Rgb;
use nestland_host::lifecycle::LifecycleEvent;
use nestland_host::offer::{DeviceId, DmabufOffer, FormatModifier, Fourcc, Modifier};
use nestland_host::readback::{Image, Readback};
use nestland_host::{ClientCommand, Session, SessionConfig, Window};

pub const STEP: Duration = Duration::from_millis(20);
pub const START_TIMEOUT: Duration = Duration::from_secs(20);
pub const APP_TIMEOUT: Duration = Duration::from_secs(30);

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
}

impl Outer {
    pub fn start(name: &str, width: u32, height: u32) -> Outer {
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
                self.frames.push(frame);
                if let Some(previous) = self.held.replace(id).filter(|previous: &BufferId| *previous != id) {
                    let _ = self.session.release(previous);
                }
                let _ = self.session.presented();
            }
            Event::BufferRemoved(id) => {
                self.buffers.remove(&id);
            }
            Event::Cursor(_) => {}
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
        let pid: u32 = self
            .session
            .launch(ClientCommand {
                program: env!("CARGO_BIN_EXE_nestland").into(),
                args: args.iter().map(|arg: &&str| std::ffi::OsString::from(*arg)).collect(),
                log: Some(self.dir.join("app.log")),
            })
            .expect("launch the app");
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

    pub fn app_log(&self) -> String {
        fs::read_to_string(self.dir.join("app.log")).unwrap_or_default()
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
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
