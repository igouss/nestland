use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::{AsyncApp, Bounds, Context, FocusHandle, Pixels, Subscription, WeakEntity, Window};
use gpui_wgpu::{WgpuContextHandle, wgpu};
use nestland_host::SessionConfig;
use nestland_host::buffers::BufferId;
use nestland_host::event::{Cursor, Event, Frame};
use nestland_host::geometry::OutputSize;
use nestland_host::lifecycle::{EndReason as HostEnd, Exit, LifecycleEvent};

use crate::bridge::{Bridge, FromHost, ToHost};
use crate::geometry::{self, DeviceSize, Resize, ResizeStep};
use crate::gpu;
use crate::keyboard::{Chord, Forwarder};
use crate::phase::{self, EndReason, Phase};
use crate::presentation::{self, Screen};
use crate::settings::{self, Settings};
use crate::stats;

mod input;
mod view;

pub const CHROME: u32 = 0x2a_1f_3d;
pub const TOOLBAR_HEIGHT: f32 = 36.0;
pub const STATS_VARIABLE: &str = "NESTLAND_STATS";
const STATS_INTERVAL: Duration = Duration::from_secs(2);

struct NestCursor {
    texture: Arc<wgpu::Texture>,
    size: (u32, u32),
    hotspot: (i32, i32),
}

enum CursorShape {
    Platform,
    Hidden,
    Drawn(NestCursor),
}

struct Imported {
    texture: Arc<wgpu::Texture>,
    size: (u32, u32),
    orphaned: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Area {
    bounds: Bounds<Pixels>,
    scale: f32,
}

pub struct Nest {
    settings: Settings,
    gpu: WgpuContextHandle,
    phase: Phase,
    screen: Screen<BufferId>,
    imported: HashMap<BufferId, Imported>,
    bridge: Option<Bridge>,
    output: Option<DeviceSize>,
    resize: Resize,
    area: Rc<Cell<Option<Area>>>,
    painting: Option<BufferId>,
    status: String,
    clock: Instant,
    chord: Chord,
    forwarder: Forwarder,
    surface_focus: FocusHandle,
    entry_focus: FocusHandle,
    entry: String,
    pointer: Option<(f64, f64)>,
    cursor: CursorShape,
    stats: Option<Measuring>,
    subscriptions: Vec<Subscription>,
}

struct Measuring {
    since: Instant,
    window: stats::Window,
    pending: HashMap<BufferId, (Instant, Instant)>,
}

impl Nest {
    #[must_use]
    pub fn new(settings: Settings, chord: Chord, gpu: WgpuContextHandle, cx: &mut Context<Nest>) -> Nest {
        Nest {
            chord,
            forwarder: Forwarder::default(),
            surface_focus: cx.focus_handle(),
            entry_focus: cx.focus_handle(),
            entry: String::new(),
            pointer: None,
            cursor: CursorShape::Platform,
            stats: std::env::var_os(STATS_VARIABLE).map(|_| Measuring {
                since: Instant::now(),
                window: stats::Window::default(),
                pending: HashMap::new(),
            }),
            subscriptions: Vec::new(),
            settings,
            gpu,
            phase: Phase::Starting,
            screen: Screen::Blank,
            imported: HashMap::new(),
            bridge: None,
            output: None,
            resize: Resize::Settled,
            area: Rc::new(Cell::new(None)),
            painting: None,
            status: String::new(),
            clock: Instant::now(),
        }
    }

    fn send(&self, command: ToHost) {
        if let Some(bridge) = self.bridge.as_ref() {
            bridge.send(command);
        }
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.clock.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn phase_input(&mut self, input: &phase::Input, cx: &mut Context<Nest>) {
        let (next, requests) = phase::apply(self.phase.clone(), input);
        self.phase = next;
        for request in requests {
            match request {
                phase::Request::LaunchInitialClients => {
                    for command in self.settings.options.exec.clone() {
                        self.send(ToHost::Launch(command));
                    }
                }
                phase::Request::StopSession => {
                    if let Some(mut bridge) = self.bridge.take() {
                        bridge.stop();
                    }
                }
                phase::Request::Repaint => cx.notify(),
                phase::Request::Quit => cx.quit(),
            }
        }
    }

    pub fn attach(&mut self, window: &mut Window, cx: &mut Context<Nest>) {
        let focus: FocusHandle = self.surface_focus.clone();
        let gained: Subscription = cx.on_focus(
            &focus,
            window,
            |nest: &mut Nest, window: &mut Window, _cx: &mut Context<Nest>| {
                if window.is_window_active() {
                    nest.focus_gained();
                }
            },
        );
        let lost: Subscription = cx.on_blur(
            &focus,
            window,
            |nest: &mut Nest, _window: &mut Window, _cx: &mut Context<Nest>| {
                nest.focus_lost();
            },
        );
        let activation: Subscription = cx.observe_window_activation(
            window,
            |nest: &mut Nest, window: &mut Window, _cx: &mut Context<Nest>| {
                if !nest.surface_focus.is_focused(window) {
                    return;
                }
                if window.is_window_active() {
                    nest.focus_gained();
                } else {
                    nest.focus_lost();
                }
            },
        );
        self.subscriptions.extend([gained, lost, activation]);
        window.focus(&self.surface_focus, cx);
    }

    pub fn close(&mut self, cx: &mut Context<Nest>) {
        self.phase_input(&phase::Input::CloseRequested, cx);
    }

    fn area_changed(&mut self, area: Area, cx: &mut Context<Nest>) {
        let Some(observed) = geometry::device_size(
            f32::from(area.bounds.size.width),
            f32::from(area.bounds.size.height),
            area.scale,
        ) else {
            return;
        };
        let Some(current) = self.output else {
            self.start(observed, area.scale, cx);
            return;
        };
        match geometry::observe(self.resize, current, observed, self.now_ms()) {
            ResizeStep::Apply(size) => {
                self.resize = Resize::Settled;
                if let Some(output) = OutputSize::new(size.width, size.height) {
                    self.output = Some(size);
                    self.send(ToHost::Resize(output));
                }
            }
            ResizeStep::Wait(resize) => {
                let rearm: bool = matches!(resize, Resize::Waiting { .. }) && resize != self.resize;
                self.resize = resize;
                if rearm {
                    cx.spawn(async move |this: WeakEntity<Nest>, cx: &mut AsyncApp| {
                        cx.background_executor()
                            .timer(Duration::from_millis(geometry::SETTLE_MS))
                            .await;
                        let _ = this.update(cx, |nest: &mut Nest, cx: &mut Context<Nest>| {
                            if let Some(area) = nest.area.get() {
                                nest.area_changed(area, cx);
                            }
                        });
                    })
                    .detach();
                }
            }
        }
    }

    fn start(&mut self, size: DeviceSize, scale: f32, cx: &mut Context<Nest>) {
        self.output = Some(size);
        let config: Result<SessionConfig, String> = gpu::importable_modifiers(self.gpu.device())
            .and_then(|importable: Vec<u64>| settings::offer(&self.settings, &importable))
            .and_then(|offer| settings::session_config(&self.settings, offer, size, scale));
        let config: SessionConfig = match config {
            Ok(config) => config,
            Err(error) => {
                eprintln!("nestland: {error}");
                self.phase_input(&phase::Input::StartFailed(error), cx);
                return;
            }
        };
        let (to_app, from_host) = unbounded::<FromHost>();
        match Bridge::start(config, self.gpu.device().clone(), to_app) {
            Ok(bridge) => self.bridge = Some(bridge),
            Err(error) => {
                self.phase_input(&phase::Input::StartFailed(error), cx);
                return;
            }
        }
        cx.spawn(async move |this: WeakEntity<Nest>, cx: &mut AsyncApp| {
            let mut from_host: UnboundedReceiver<FromHost> = from_host;
            while let Some(message) = from_host.next().await {
                if this
                    .update(cx, |nest: &mut Nest, cx: &mut Context<Nest>| nest.on_host(message, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn on_host(&mut self, message: FromHost, cx: &mut Context<Nest>) {
        match message {
            FromHost::StartFailed(error) => {
                eprintln!("nestland: the nested session did not start: {error}");
                self.phase_input(&phase::Input::StartFailed(error), cx);
            }
            FromHost::Launched { command, outcome } => {
                self.status = match outcome {
                    Ok(pid) => format!("launched {command} (pid {pid})"),
                    Err(error) => format!("could not launch {command}: {error}"),
                };
                eprintln!("nestland: {}", self.status);
                cx.notify();
            }
            FromHost::Event(event) => self.on_event(event, cx),
        }
    }

    fn on_event(&mut self, event: Event, cx: &mut Context<Nest>) {
        match event {
            Event::Lifecycle(LifecycleEvent::Running) => {
                eprintln!("nestland: the nest is running");
                self.phase_input(&phase::Input::SessionRunning, cx);
            }
            Event::Lifecycle(LifecycleEvent::Ended(reason)) => {
                let reason: EndReason = end_reason(reason);
                eprintln!("nestland: the nest ended: {reason:?}");
                self.phase_input(&phase::Input::SessionEnded(reason), cx);
            }
            Event::BufferAdded { id, dmabuf } => match gpu::import(self.gpu.device(), &dmabuf) {
                Ok(texture) => {
                    self.imported.insert(
                        id,
                        Imported {
                            texture: Arc::new(texture),
                            size: (dmabuf.width, dmabuf.height),
                            orphaned: false,
                        },
                    );
                }
                Err(error) => eprintln!("nestland: cannot import buffer {id:?}: {error}"),
            },
            Event::Frame(frame) => self.on_frame(&frame, cx),
            Event::BufferRemoved(id) => {
                if presentation::holds(&self.screen, id) {
                    if let Some(imported) = self.imported.get_mut(&id) {
                        imported.orphaned = true;
                    }
                } else {
                    self.imported.remove(&id);
                }
            }
            Event::Cursor(cursor) => {
                self.cursor = self.cursor_shape(cursor);
                cx.notify();
            }
        }
    }

    fn on_frame(&mut self, frame: &Frame, cx: &mut Context<Nest>) {
        if let Some(measuring) = self.stats.as_mut() {
            measuring
                .pending
                .insert(frame.buffer, (frame.committed_at, frame.ready_at));
        }
        if !self.imported.contains_key(&frame.buffer) {
            self.send(ToHost::Release(frame.buffer));
            self.send(ToHost::Presented);
            return;
        }
        self.screen_input(&presentation::Input::Frame(frame.buffer), cx);
    }

    fn screen_input(&mut self, input: &presentation::Input<BufferId>, cx: &mut Context<Nest>) {
        let (next, requests) = presentation::apply(self.screen, input);
        self.screen = next;
        for request in requests {
            match request {
                presentation::Request::Repaint => cx.notify(),
                presentation::Request::Present => self.send(ToHost::Presented),
                presentation::Request::ReleaseAfterGpu(id) => self.release_after_gpu(id),
            }
        }
    }

    fn release_after_gpu(&mut self, id: BufferId) {
        if let Some(bridge) = self.bridge.as_ref() {
            let sender: Sender<ToHost> = bridge.sender();
            self.gpu.queue().on_submitted_work_done(move || {
                let _ = sender.send(ToHost::Release(id));
            });
        }
        if self
            .imported
            .get(&id)
            .is_some_and(|imported: &Imported| imported.orphaned)
        {
            self.imported.remove(&id);
        }
    }

    fn measure_painted(&mut self, id: BufferId) {
        let Some(measuring) = self.stats.as_mut() else {
            return;
        };
        if let Some((committed, ready)) = measuring.pending.remove(&id) {
            let micros = |duration: Duration| -> u64 { u64::try_from(duration.as_micros()).unwrap_or(u64::MAX) };
            measuring
                .window
                .painted(micros(ready - committed), micros(ready.elapsed()));
        }
        let elapsed: Duration = measuring.since.elapsed();
        if elapsed >= STATS_INTERVAL {
            let summary: stats::Summary = measuring
                .window
                .summarise(u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX));
            measuring.since = Instant::now();
            eprintln!(
                "nestland: stats fps={:.1} ready_to_painted_p50_us={} ready_to_painted_p90_us={} commit_to_ready_p50_us={}",
                summary.fps,
                summary.ready_to_painted_p50_us,
                summary.ready_to_painted_p90_us,
                summary.commit_to_ready_p50_us
            );
        }
    }

    fn painted(&mut self, id: BufferId, cx: &mut Context<Nest>) {
        self.measure_painted(id);
        if self.painting == Some(id) {
            self.painting = None;
        }
        self.screen_input(&presentation::Input::Painted(id), cx);
    }

    fn shown(&self) -> Option<(BufferId, &Imported)> {
        presentation::to_paint(&self.screen)
            .and_then(|id: BufferId| self.imported.get(&id).map(|imported: &Imported| (id, imported)))
    }

    fn shown_size(&self) -> Option<(u32, u32)> {
        self.shown().map(|(_, imported): (BufferId, &Imported)| imported.size)
    }

    fn cursor_shape(&self, cursor: Cursor) -> CursorShape {
        match cursor {
            Cursor::Hidden => CursorShape::Hidden,
            Cursor::Named(_) | Cursor::Image(_) => CursorShape::Platform,
            Cursor::Buffer(buffer) => match gpu::import(self.gpu.device(), &buffer.dmabuf) {
                Ok(texture) => CursorShape::Drawn(NestCursor {
                    texture: Arc::new(texture),
                    size: (buffer.dmabuf.width, buffer.dmabuf.height),
                    hotspot: (buffer.hotspot_x, buffer.hotspot_y),
                }),
                Err(error) => {
                    eprintln!("nestland: cannot import the nest's cursor: {error}");
                    CursorShape::Platform
                }
            },
        }
    }

    fn status_line(&self) -> String {
        let phase: String = match &self.phase {
            Phase::Starting => "starting".to_owned(),
            Phase::Running => "running".to_owned(),
            Phase::Ended(reason) => format!("ended: {}", describe(reason)),
        };
        if self.status.is_empty() {
            phase
        } else {
            format!("{phase} | {}", self.status)
        }
    }
}

fn end_reason(reason: HostEnd) -> EndReason {
    match reason {
        HostEnd::Stopped => EndReason::Stopped,
        HostEnd::StartTimedOut => EndReason::StartTimedOut,
        HostEnd::HyprlandExited(Exit::Code(code)) => EndReason::HyprlandExitedWithCode(code),
        HostEnd::HyprlandExited(Exit::Signal(signal)) => EndReason::HyprlandKilledBySignal(signal),
    }
}

fn describe(reason: &EndReason) -> String {
    match reason {
        EndReason::Closed => "closed".to_owned(),
        EndReason::Stopped => "stopped".to_owned(),
        EndReason::StartTimedOut => "Hyprland did not draw its first frame in time".to_owned(),
        EndReason::HyprlandExitedWithCode(code) => format!("Hyprland exited with code {code}"),
        EndReason::HyprlandKilledBySignal(signal) => format!("Hyprland was killed by signal {signal}"),
        EndReason::StartFailed(detail) => format!("could not start: {detail}"),
    }
}
