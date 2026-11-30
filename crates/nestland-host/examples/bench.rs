use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use nestland_host::buffers::BufferId;
use nestland_host::event::{Event, Frame};
use nestland_host::geometry::OutputSize;
use nestland_host::input::{Input, Key, Modifiers, Pressed};
use nestland_host::lifecycle::LifecycleEvent;
use nestland_host::offer::{DeviceId, DmabufOffer, FormatModifier, Fourcc, Modifier};
use nestland_host::{ClientCommand, Session, SessionConfig, Window};

const KEY_A: u32 = 30;
const STEP: Duration = Duration::from_millis(1);
const MAP_TIMEOUT: Duration = Duration::from_secs(20);
const KEY_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Throughput,
    Input,
}

struct Args {
    mode: Mode,
    seconds: u64,
    width: u32,
    height: u32,
    modifier: Modifier,
    scratch: PathBuf,
}

fn args() -> Args {
    let mut parsed: Args = Args {
        mode: Mode::Throughput,
        seconds: 5,
        width: 1280,
        height: 720,
        modifier: Modifier::LINEAR,
        scratch: PathBuf::from("/var/tmp"),
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let value: String = it.next().unwrap_or_else(|| panic!("{flag} needs a value"));
        match flag.as_str() {
            "--mode" => {
                parsed.mode = if value == "input" {
                    Mode::Input
                } else {
                    Mode::Throughput
                }
            }
            "--seconds" => parsed.seconds = value.parse().expect("--seconds"),
            "--size" => {
                let (w, h) = value.split_once('x').expect("--size WxH");
                parsed.width = w.parse().expect("width");
                parsed.height = h.parse().expect("height");
            }
            "--modifier" => {
                parsed.modifier =
                    Modifier(u64::from_str_radix(value.trim_start_matches("0x"), 16).expect("--modifier hex"));
            }
            "--scratch" => parsed.scratch = PathBuf::from(value),
            other => panic!("unknown flag {other}"),
        }
    }
    parsed
}

fn percentiles(mut samples: Vec<f64>) -> String {
    if samples.is_empty() {
        return "null".to_owned();
    }
    samples.sort_by(f64::total_cmp);
    let at = |q: f64| -> f64 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let index: usize = ((samples.len() - 1) as f64 * q).round() as usize;
        samples[index]
    };
    format!(
        "{{\"n\":{},\"p50\":{:.1},\"p95\":{:.1},\"p99\":{:.1},\"max\":{:.1}}}",
        samples.len(),
        at(0.5),
        at(0.95),
        at(0.99),
        at(1.0)
    )
}

fn micros(d: Duration) -> f64 {
    d.as_secs_f64() * 1e6
}

fn host_thread_cpu_ns() -> u64 {
    fs::read_dir("/proc/self/task")
        .expect("/proc/self/task")
        .flatten()
        .filter(|task: &fs::DirEntry| {
            fs::read_to_string(task.path().join("comm")).is_ok_and(|comm: String| comm.trim() == "nestland-host")
        })
        .filter_map(|task: fs::DirEntry| fs::read_to_string(task.path().join("schedstat")).ok())
        .filter_map(|stat: String| {
            stat.split_whitespace()
                .next()
                .and_then(|ns: &str| ns.parse::<u64>().ok())
        })
        .sum()
}

struct Run {
    session: Session,
    frames: Vec<(Frame, Instant)>,
    held: Option<BufferId>,
    presented_at: Option<Instant>,
    present_to_commit: Vec<f64>,
    running_at: Option<Instant>,
    sizes: HashMap<BufferId, (u32, u32)>,
}

impl Run {
    fn pump(&mut self, until: Instant) {
        while Instant::now() < until {
            match self.session.events().recv_timeout(STEP) {
                Ok(event) => self.handle(event),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => panic!("session ended"),
            }
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Frame(frame) => {
                let received: Instant = Instant::now();
                if let Some(presented) = self.presented_at.take() {
                    self.present_to_commit
                        .push(micros(frame.committed_at.saturating_duration_since(presented)));
                }
                if let Some(previous) = self
                    .held
                    .replace(frame.buffer)
                    .filter(|previous: &BufferId| *previous != frame.buffer)
                {
                    let _ = self.session.release(previous);
                }
                self.frames.push((frame, received));
                self.presented_at = Some(Instant::now());
                let _ = self.session.presented();
            }
            Event::BufferAdded { id, dmabuf } => {
                self.sizes.insert(id, (dmabuf.width, dmabuf.height));
            }
            Event::Lifecycle(LifecycleEvent::Running) => self.running_at = Some(Instant::now()),
            Event::Lifecycle(LifecycleEvent::Ended(reason)) => panic!("session ended: {reason:?}"),
            Event::BufferRemoved(_) | Event::Cursor(_) => {}
        }
    }

    fn wait_for_window(&mut self) {
        let until: Instant = Instant::now() + MAP_TIMEOUT;
        while !self.session.windows().is_ok_and(|w: Vec<Window>| !w.is_empty()) {
            assert!(Instant::now() < until, "client did not map");
            self.pump(Instant::now() + Duration::from_millis(50));
        }
        self.pump(Instant::now() + Duration::from_millis(500));
    }
}

fn client(mode: Mode, log: &Path) -> ClientCommand {
    let script: &str = match mode {
        Mode::Throughput => "while :; do date +%N; done",
        Mode::Input => "exec cat",
    };
    ClientCommand {
        program: "foot".into(),
        args: vec!["--config=/dev/null".into(), "sh".into(), "-c".into(), script.into()],
        log: Some(log.to_path_buf()),
    }
}

fn key(pressed: Pressed) -> Input {
    Input::Key(Key {
        evdev_code: KEY_A,
        pressed,
        modifiers: Modifiers::NONE,
    })
}

fn main() {
    let args: Args = args();
    let device: DeviceId = DeviceId(fs::metadata("/dev/dri/renderD128").expect("render node").rdev());
    let offer: DmabufOffer = DmabufOffer::new(
        device,
        [Fourcc::XRGB8888, Fourcc::ARGB8888].map(|fourcc: Fourcc| FormatModifier {
            fourcc,
            modifier: args.modifier,
        }),
    )
    .expect("offer");
    let mut config: SessionConfig = SessionConfig::new(OutputSize::new(args.width, args.height).expect("size"), offer);
    config.scratch_parent.clone_from(&args.scratch);
    let started: Instant = Instant::now();
    let mut run: Run = Run {
        session: Session::start(config).expect("start"),
        frames: Vec::new(),
        held: None,
        presented_at: None,
        present_to_commit: Vec::new(),
        running_at: None,
        sizes: HashMap::new(),
    };
    while run.running_at.is_none() {
        run.pump(Instant::now() + STEP);
    }
    let log: PathBuf = args.scratch.join(format!("nestland-bench-{}.log", std::process::id()));
    run.session.launch(client(args.mode, &log)).expect("launch");
    run.wait_for_window();
    let first: usize = run.frames.len();
    run.present_to_commit.clear();
    let cpu_before: u64 = host_thread_cpu_ns();
    let window: Duration = Duration::from_secs(args.seconds);
    let measure_start: Instant = Instant::now();
    let mut input_latency: Vec<f64> = Vec::new();
    while measure_start.elapsed() < window {
        match args.mode {
            Mode::Throughput => run.pump(Instant::now() + KEY_INTERVAL),
            Mode::Input => {
                let before: usize = run.frames.len();
                let pressed: Instant = Instant::now();
                run.session.input(key(Pressed::Down)).expect("key");
                run.session.input(key(Pressed::Up)).expect("key");
                run.pump(Instant::now() + KEY_INTERVAL);
                if let Some((frame, _)) = run.frames.get(before) {
                    input_latency.push(micros(frame.committed_at.saturating_duration_since(pressed)));
                }
            }
        }
    }
    let elapsed: f64 = measure_start.elapsed().as_secs_f64();
    let cpu_ns: u64 = host_thread_cpu_ns() - cpu_before;
    let measured: &[(Frame, Instant)] = &run.frames[first..];
    let count: usize = measured.len().max(1);
    let commit_to_ready: Vec<f64> = measured
        .iter()
        .map(|(f, _)| micros(f.ready_at - f.committed_at))
        .collect();
    let ready_to_consumer: Vec<f64> = measured
        .iter()
        .map(|(f, r)| micros(r.saturating_duration_since(f.ready_at)))
        .collect();
    let _ = fs::remove_file(&log);
    #[allow(clippy::cast_precision_loss)]
    let (fps, cpu_per_frame): (f64, f64) = (measured.len() as f64 / elapsed, cpu_ns as f64 / 1000.0 / count as f64);
    println!(
        "{{\"mode\":\"{}\",\"size\":\"{}x{}\",\"modifier\":\"{:#x}\",\"startup_ms\":{:.1},\"frames\":{},\"fps\":{:.1},\"host_cpu_us_per_frame\":{:.1},\"commit_to_ready_us\":{},\"ready_to_consumer_us\":{},\"present_to_commit_us\":{},\"input_to_commit_us\":{}}}",
        if args.mode == Mode::Input {
            "input"
        } else {
            "throughput"
        },
        args.width,
        args.height,
        args.modifier.0,
        run.running_at
            .map_or(f64::NAN, |at: Instant| at.duration_since(started).as_secs_f64()
                * 1000.0),
        measured.len(),
        fps,
        cpu_per_frame,
        percentiles(commit_to_ready),
        percentiles(ready_to_consumer),
        percentiles(run.present_to_commit.clone()),
        percentiles(input_latency),
    );
    run.session.stop();
}
