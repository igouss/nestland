#![allow(dead_code)]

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
use nestland_host::lifecycle::LifecycleEvent;
use nestland_host::offer::{DeviceId, DmabufOffer, FormatModifier, Fourcc, Modifier};
use nestland_host::readback::{Image, Readback};
use nestland_host::{Session, SessionConfig};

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
    let dir: PathBuf = PathBuf::from("/var/tmp").join(format!("nestland-test-{}-{name}", std::process::id()));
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
