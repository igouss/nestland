use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::{
    App, AsyncApp, Bounds, ContentMask, Context, DevicePixels, Edges, Entity, IntoElement, PaintQuad,
    ParentElement as _, Pixels, Render, Size, Styled as _, SurfaceSource, WeakEntity, Window, canvas, div, point, px,
    rgb, size,
};
use gpui_wgpu::{WgpuContextHandle, wgpu};
use nestland_host::SessionConfig;
use nestland_host::buffers::BufferId;
use nestland_host::event::{Event, Frame};
use nestland_host::geometry::OutputSize;
use nestland_host::lifecycle::{EndReason as HostEnd, Exit, LifecycleEvent};

use crate::bridge::{Bridge, FromHost, ToHost};
use crate::geometry::{self, DeviceSize, Resize, ResizeStep};
use crate::gpu;
use crate::phase::{self, EndReason, Phase};
use crate::presentation::{self, Screen};
use crate::settings::{self, Settings};

pub const CHROME: u32 = 0x2a_1f_3d;
pub const TOOLBAR_HEIGHT: f32 = 36.0;
const TEXT: u32 = 0xd8_d0_e8;
const BACKDROP: u32 = 0x00_00_00;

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
}

impl Nest {
    #[must_use]
    pub fn new(settings: Settings, gpu: WgpuContextHandle) -> Nest {
        Nest {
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
            Event::Cursor(_) => {}
        }
    }

    fn on_frame(&mut self, frame: &Frame, cx: &mut Context<Nest>) {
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

    fn painted(&mut self, id: BufferId, cx: &mut Context<Nest>) {
        if self.painting == Some(id) {
            self.painting = None;
        }
        self.screen_input(&presentation::Input::Painted(id), cx);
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

impl Render for Nest {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Nest>) -> impl IntoElement {
        let shown: Option<(BufferId, Arc<wgpu::Texture>, (u32, u32))> =
            presentation::to_paint(&self.screen).and_then(|id: BufferId| {
                self.imported
                    .get(&id)
                    .map(|imported: &Imported| (id, imported.texture.clone(), imported.size))
            });
        if let (Screen::Pending { next, .. }, Some((id, _, _))) = (self.screen, shown.as_ref())
            && *id == next
            && self.painting != Some(next)
        {
            self.painting = Some(next);
            let entity: Entity<Nest> = cx.entity();
            window.on_next_frame(move |_window: &mut Window, cx: &mut App| {
                entity.update(cx, |nest: &mut Nest, cx: &mut Context<Nest>| nest.painted(next, cx));
            });
        }
        let area: Rc<Cell<Option<Area>>> = self.area.clone();
        let entity: Entity<Nest> = cx.entity();
        let texture: Option<(Arc<wgpu::Texture>, (u32, u32))> = shown.map(|(_, texture, size)| (texture, size));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(CHROME))
            .text_color(rgb(TEXT))
            .child(
                div()
                    .h(px(TOOLBAR_HEIGHT))
                    .flex()
                    .items_center()
                    .px(px(12.0))
                    .child(format!("nestland | {}", self.status_line())),
            )
            .child(
                div().flex_1().relative().child(
                    canvas(
                        move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                            let observed: Area = Area {
                                bounds,
                                scale: window.scale_factor(),
                            };
                            if area.get() != Some(observed) {
                                area.set(Some(observed));
                                cx.defer(move |cx: &mut App| {
                                    entity.update(cx, |nest: &mut Nest, cx: &mut Context<Nest>| {
                                        nest.area_changed(observed, cx);
                                    });
                                });
                            }
                        },
                        move |bounds: Bounds<Pixels>, (): (), window: &mut Window, _cx: &mut App| {
                            let Some((texture, (width, height))) = texture else {
                                return;
                            };
                            let scale: f32 = window.scale_factor();
                            #[allow(clippy::cast_precision_loss)]
                            let logical: Size<Pixels> = size(px(width as f32 / scale), px(height as f32 / scale));
                            let target: Bounds<Pixels> = Bounds {
                                origin: point(bounds.origin.x, bounds.origin.y),
                                size: logical,
                            };
                            window.with_content_mask(
                                Some(ContentMask {
                                    bounds,
                                    fade_out: Edges::default(),
                                }),
                                |window: &mut Window| {
                                    window.paint_quad(PaintQuad::new(target).background(rgb(BACKDROP)));
                                    window.paint_surface(
                                        target,
                                        SurfaceSource::Texture {
                                            texture,
                                            size: size(
                                                DevicePixels(i32::try_from(width).unwrap_or(i32::MAX)),
                                                DevicePixels(i32::try_from(height).unwrap_or(i32::MAX)),
                                            ),
                                        },
                                    );
                                },
                            );
                        },
                    )
                    .size_full(),
                ),
            )
    }
}
