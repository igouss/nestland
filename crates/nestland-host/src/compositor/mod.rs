use std::collections::{HashMap, VecDeque};
use std::process::Child;
use std::sync::mpsc::Sender;
use std::time::Instant;

use smithay::input::SeatState;
use smithay::input::keyboard::KeyboardHandle;
use smithay::input::pointer::PointerHandle;
use smithay::reexports::calloop::{LoopHandle, LoopSignal};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_callback::WlCallback;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::SERIAL_COUNTER;
use smithay::wayland::compositor::{CompositorClientState, CompositorState};
use smithay::wayland::dmabuf::DmabufState;
use smithay::wayland::shell::xdg::ShellClient;
use smithay::wayland::shell::xdg::{ToplevelSurface, XdgShellState};
use smithay::wayland::shm::ShmState;

use crate::buffers::{self, BufferId, Ledger};
use crate::event::Event;
use crate::geometry::OutputSize;
use crate::ipc;
use crate::lifecycle::{self, LifecycleEvent, Request};
use crate::offer::DmabufOffer;
use crate::process::{self, ClientCommand, Scratch};
use crate::session::LaunchError;
mod frames;
mod handlers;
mod seat;

#[derive(Default)]
pub(crate) struct ClientState {
    compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

pub(crate) struct Processes {
    pub hyprland: Child,
    pub clients: Vec<Child>,
    pub scratch: Scratch,
}

impl Processes {
    pub(crate) fn terminate(&mut self) {
        let mut all: Vec<Child> = std::mem::take(&mut self.clients);
        process::terminate(&mut all);
        process::terminate(std::slice::from_mut(&mut self.hyprland));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub commits: u64,
    pub fenced_commits: u64,
}

pub(crate) struct Host {
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub shm_state: ShmState,
    pub seat_state: SeatState<Host>,
    pub dmabuf_state: DmabufState,
    pub offer: DmabufOffer,
    pub keyboard: KeyboardHandle<Host>,
    pub pointer: PointerHandle<Host>,
    pub loop_handle: LoopHandle<'static, Host>,
    pub loop_signal: LoopSignal,
    pub display_handle: DisplayHandle,
    pub events: Sender<Event>,
    pub size: OutputSize,
    pub focused: bool,
    pub toplevel: Option<ToplevelSurface>,
    pub cursor_surface: Option<WlSurface>,
    pub cursor_buffer: Option<WlBuffer>,
    pub shell_clients: Vec<ShellClient>,
    pub buffer_ids: HashMap<ObjectId, BufferId>,
    pub buffers: HashMap<BufferId, WlBuffer>,
    pub next_buffer: u64,
    pub ledger: Ledger,
    pub pending_callbacks: Vec<WlCallback>,
    pub commit_started: VecDeque<Instant>,
    pub sequence: u64,
    pub lifecycle: lifecycle::State,
    pub processes: Processes,
    pub started: Instant,
    pub stats: Stats,
}
impl Host {
    fn now_ms(&self) -> u32 {
        u32::try_from(self.started.elapsed().as_millis() % u128::from(u32::MAX)).unwrap_or(0)
    }

    fn send(&self, event: Event) {
        let _ = self.events.send(event);
    }

    fn is_toplevel(&self, surface: &WlSurface) -> bool {
        self.toplevel
            .as_ref()
            .is_some_and(|t: &ToplevelSurface| t.wl_surface() == surface)
    }

    fn is_cursor(&self, surface: &WlSurface) -> bool {
        self.cursor_surface.as_ref().is_some_and(|c: &WlSurface| c == surface)
    }

    pub(crate) fn lifecycle_input(&mut self, input: lifecycle::Input) {
        let (state, requests) = lifecycle::apply(self.lifecycle, &input);
        self.lifecycle = state;
        for request in requests {
            match request {
                Request::TerminateProcesses => self.processes.terminate(),
                Request::RemoveScratch => {
                    let _ = self.processes.scratch.remove();
                }
                Request::Announce(event) => {
                    self.send(Event::Lifecycle(event));
                    if let LifecycleEvent::Ended(_) = event {
                        self.loop_signal.stop();
                    }
                }
            }
        }
    }

    fn buffer_input(&mut self, input: &buffers::Input) {
        let (ledger, requests) = buffers::apply(std::mem::take(&mut self.ledger), input);
        self.ledger = ledger;
        for request in requests {
            match request {
                buffers::Request::ReleaseToClient(id) => {
                    if let Some(buffer) = self.buffers.get(&id) {
                        buffer.release();
                    }
                }
                buffers::Request::AnswerFrameCallbacks => self.answer_frame_callbacks(),
            }
        }
    }

    pub(crate) fn release(&mut self, id: BufferId) {
        self.buffer_input(&buffers::Input::ConsumerReleased(id));
    }

    pub(crate) fn presented(&mut self) {
        self.buffer_input(&buffers::Input::Presented);
    }

    fn answer_frame_callbacks(&mut self) {
        let time: u32 = self.now_ms();
        for callback in self.pending_callbacks.drain(..) {
            callback.done(time);
        }
    }

    pub(crate) fn ping_while_starting(&mut self) -> bool {
        if self.lifecycle != lifecycle::State::Starting {
            return false;
        }
        self.shell_clients.retain(|client: &ShellClient| client.alive());
        for client in &self.shell_clients {
            let _ = client.send_ping(SERIAL_COUNTER.next_serial());
        }
        true
    }

    pub(crate) fn reconfigure_while_starting(&mut self) -> bool {
        if self.lifecycle != lifecycle::State::Starting {
            return false;
        }
        if let Some(toplevel) = &self.toplevel {
            configure(toplevel, self.size);
        }
        true
    }

    pub(crate) fn resize(&mut self, size: OutputSize) {
        self.size = size;
        if let Some(toplevel) = &self.toplevel {
            configure(toplevel, size);
        }
    }

    pub(crate) fn launch(&mut self, client: &ClientCommand) -> Result<u32, LaunchError> {
        let socket =
            ipc::nested_wayland_socket(self.processes.scratch.runtime_dir()).ok_or(LaunchError::NestNotReady)?;
        let child: Child = process::spawn_client(client, &socket).map_err(LaunchError::Spawn)?;
        let pid: u32 = child.id();
        self.processes.clients.push(child);
        Ok(pid)
    }

    pub(crate) fn poll_hyprland(&mut self) -> bool {
        match self.processes.hyprland.try_wait() {
            Ok(Some(status)) => {
                self.lifecycle_input(lifecycle::Input::HyprlandExited(process::exit_of(status)));
                true
            }
            Ok(None) => false,
            Err(_) => {
                self.lifecycle_input(lifecycle::Input::HyprlandExited(lifecycle::Exit::Code(-1)));
                true
            }
        }
    }
}

fn configure(toplevel: &ToplevelSurface, size: OutputSize) {
    let width: i32 = i32::try_from(size.width()).unwrap_or(i32::MAX);
    let height: i32 = i32::try_from(size.height()).unwrap_or(i32::MAX);
    toplevel.with_pending_state(|state| {
        state.size = Some((width, height).into());
        state.states.set(xdg_toplevel::State::Activated);
    });
    toplevel.send_configure();
}
