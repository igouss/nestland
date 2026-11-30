use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Child;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use smithay::backend::allocator::Format;
use smithay::input::keyboard::{KeyboardHandle, XkbConfig};
use smithay::input::pointer::PointerHandle;
use smithay::input::{Seat, SeatState};
use smithay::reexports::calloop::channel::{self, Channel};
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{EventLoop, Interest, Mode, PostAction};
use smithay::reexports::wayland_server::{Display, DisplayHandle, ListeningSocket};
use smithay::wayland::compositor::CompositorState;
use smithay::wayland::dmabuf::{DmabufFeedback, DmabufFeedbackBuilder, DmabufGlobal, DmabufState};
use smithay::wayland::shell::xdg::XdgShellState;
use smithay::wayland::shm::ShmState;

use crate::buffers::Ledger;
use crate::compositor::{ClientState, Host, Processes, Stats};
use crate::event::Event;
use crate::hyprland_config::{HyprlandConfig, XkbNames};
use crate::lifecycle;
use crate::process::{self, HyprlandLaunch, Scratch};

const START_PING_INTERVAL: Duration = Duration::from_millis(100);
const START_RECONFIGURE_INTERVAL: Duration = Duration::from_secs(1);

use super::{CONFIG_FILE, Command, HOST_SOCKET, SessionConfig, StartError, Started};

fn compositor_error(step: &'static str, detail: &dyn fmt::Display) -> StartError {
    StartError::Compositor {
        step,
        detail: detail.to_string(),
    }
}

struct Wayland {
    event_loop: EventLoop<'static, Host>,
    display: Display<Host>,
    dmabuf_state: DmabufState,
    seat_state: SeatState<Host>,
    keyboard: KeyboardHandle<Host>,
    pointer: PointerHandle<Host>,
}

fn wayland(config: &SessionConfig, formats: Vec<Format>) -> Result<Wayland, StartError> {
    let event_loop: EventLoop<'static, Host> =
        EventLoop::try_new().map_err(|error| compositor_error("event loop", &error))?;
    let display: Display<Host> = Display::new().map_err(|error| compositor_error("wayland display", &error))?;
    let display_handle: DisplayHandle = display.handle();
    let mut dmabuf_state: DmabufState = DmabufState::new();
    let feedback: DmabufFeedback = DmabufFeedbackBuilder::new(config.offer.main_device().0, formats)
        .build()
        .map_err(|error| compositor_error("dma-buf feedback", &error))?;
    let _: DmabufGlobal = dmabuf_state.create_global_with_default_feedback::<Host>(&display_handle, &feedback);
    let mut seat_state: SeatState<Host> = SeatState::new();
    let mut seat: Seat<Host> = seat_state.new_wl_seat(&display_handle, "nestland");
    let names: &XkbNames = &config.keyboard.names;
    let xkb: XkbConfig<'_> = XkbConfig {
        rules: &names.rules,
        model: &names.model,
        layout: &names.layout,
        variant: &names.variant,
        options: (!names.options.is_empty()).then(|| names.options.clone()),
    };
    let keyboard: KeyboardHandle<Host> = seat
        .add_keyboard(
            xkb,
            i32::from(config.keyboard.repeat.delay_ms),
            i32::from(config.keyboard.repeat.rate_per_second),
        )
        .map_err(|error| compositor_error("keyboard keymap", &format!("{error:?}")))?;
    let pointer: PointerHandle<Host> = seat.add_pointer();
    Ok(Wayland {
        event_loop,
        display,
        dmabuf_state,
        seat_state,
        keyboard,
        pointer,
    })
}

struct Nested {
    hyprland: Child,
    pidfd: OwnedFd,
    listener: ListeningSocket,
    host_socket: PathBuf,
}

fn nested(config: &SessionConfig, scratch: &Scratch) -> Result<Nested, StartError> {
    let config_path: PathBuf = scratch.runtime_dir().join(CONFIG_FILE);
    let rendered: String = HyprlandConfig {
        scale: config.scale,
        background: config.background,
        keyboard: config.keyboard.clone(),
    }
    .render();
    std::fs::write(&config_path, rendered).map_err(|error: io::Error| StartError::Io {
        step: "write Hyprland config",
        error,
    })?;
    let host_socket: PathBuf = scratch.runtime_dir().join(HOST_SOCKET);
    let listener: ListeningSocket = ListeningSocket::bind_absolute(host_socket.clone())
        .map_err(|error| compositor_error("bind host socket", &error))?;
    let mut hyprland: Child = process::spawn_hyprland(
        scratch,
        &HyprlandLaunch {
            binary: &config.hyprland_binary,
            config: &config_path,
            host_socket_name: HOST_SOCKET,
            log: config.hyprland_log.as_deref(),
        },
    )
    .map_err(|error: io::Error| StartError::Io {
        step: "spawn Hyprland",
        error,
    })?;
    match process::pidfd(&hyprland) {
        Ok(pidfd) => Ok(Nested {
            hyprland,
            pidfd,
            listener,
            host_socket,
        }),
        Err(error) => {
            process::terminate(std::slice::from_mut(&mut hyprland));
            Err(StartError::Io {
                step: "pidfd_open",
                error,
            })
        }
    }
}

fn host(
    config: &SessionConfig,
    wayland: Wayland,
    nested: Nested,
    events: Sender<Event>,
    scratch: Scratch,
) -> (EventLoop<'static, Host>, Display<Host>, Host, OwnedFd, ListeningSocket) {
    let display_handle: DisplayHandle = wayland.display.handle();
    let host: Host = Host {
        compositor_state: CompositorState::new_v6::<Host>(&display_handle),
        xdg_shell_state: XdgShellState::new::<Host>(&display_handle),
        shm_state: ShmState::new::<Host>(&display_handle, vec![]),
        seat_state: wayland.seat_state,
        dmabuf_state: wayland.dmabuf_state,
        offer: config.offer.clone(),
        keyboard: wayland.keyboard,
        pointer: wayland.pointer,
        loop_handle: wayland.event_loop.handle(),
        loop_signal: wayland.event_loop.get_signal(),
        display_handle,
        events,
        size: config.size,
        focused: true,
        toplevel: None,
        cursor_surface: None,
        cursor_buffer: None,
        shell_clients: Vec::new(),
        buffer_ids: HashMap::new(),
        buffers: HashMap::new(),
        next_buffer: 0,
        ledger: Ledger::default(),
        pending_callbacks: Vec::new(),
        commit_started: VecDeque::new(),
        sequence: 0,
        lifecycle: lifecycle::State::Starting,
        processes: Processes {
            hyprland: nested.hyprland,
            clients: Vec::new(),
            scratch,
        },
        started: Instant::now(),
        stats: Stats::default(),
    };
    (wayland.event_loop, wayland.display, host, nested.pidfd, nested.listener)
}

fn register(
    event_loop: &EventLoop<'static, Host>,
    display: Display<Host>,
    listener: ListeningSocket,
    pidfd: OwnedFd,
    commands: Channel<Command>,
    start_timeout: Duration,
) -> Result<(), String> {
    let handle = event_loop.handle();
    handle
        .insert_source(
            Generic::new(display, Interest::READ, Mode::Level),
            |_, display, host: &mut Host| {
                unsafe { display.get_mut().dispatch_clients(host) }?;
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| e.error.to_string())?;
    handle
        .insert_source(
            Generic::new(listener, Interest::READ, Mode::Level),
            |_, listener, host: &mut Host| {
                while let Some(stream) = listener.accept()? {
                    accept(host, stream);
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| e.error.to_string())?;
    handle
        .insert_source(
            Generic::new(pidfd, Interest::READ, Mode::Level),
            |_, _, host: &mut Host| {
                Ok(if host.poll_hyprland() {
                    PostAction::Remove
                } else {
                    PostAction::Continue
                })
            },
        )
        .map_err(|e| e.error.to_string())?;
    handle
        .insert_source(commands, |event, (), host: &mut Host| match event {
            channel::Event::Msg(command) => execute(host, command),
            channel::Event::Closed => host.lifecycle_input(lifecycle::Input::StopRequested),
        })
        .map_err(|e| e.error.to_string())?;
    handle
        .insert_source(Timer::from_duration(START_PING_INTERVAL), |_, (), host: &mut Host| {
            if host.ping_while_starting() {
                TimeoutAction::ToDuration(START_PING_INTERVAL)
            } else {
                TimeoutAction::Drop
            }
        })
        .map_err(|e| e.error.to_string())?;
    handle
        .insert_source(
            Timer::from_duration(START_RECONFIGURE_INTERVAL),
            |_, (), host: &mut Host| {
                if host.reconfigure_while_starting() {
                    TimeoutAction::ToDuration(START_RECONFIGURE_INTERVAL)
                } else {
                    TimeoutAction::Drop
                }
            },
        )
        .map_err(|e| e.error.to_string())?;
    handle
        .insert_source(Timer::from_duration(start_timeout), |_, (), host: &mut Host| {
            host.lifecycle_input(lifecycle::Input::StartDeadlinePassed);
            TimeoutAction::Drop
        })
        .map_err(|e| e.error.to_string())?;
    Ok(())
}

fn accept(host: &mut Host, stream: UnixStream) {
    let _ = host
        .display_handle
        .insert_client(stream, Arc::new(ClientState::default()));
}

fn execute(host: &mut Host, command: Command) {
    match command {
        Command::Input(input) => host.input(input),
        Command::Release(buffer) => host.release(buffer),
        Command::Presented => host.presented(),
        Command::Resize(size) => host.resize(size),
        Command::Launch(client, reply) => {
            let _ = reply.send(host.launch(&client));
        }
        Command::Stats(reply) => {
            let _ = reply.send(host.stats);
        }
        Command::Stop => host.lifecycle_input(lifecycle::Input::StopRequested),
    }
}

fn prepare(
    config: &SessionConfig,
    formats: Vec<Format>,
    commands: Channel<Command>,
    events: Sender<Event>,
) -> Result<(EventLoop<'static, Host>, Host, Started), StartError> {
    let scratch: Scratch = Scratch::create(&config.scratch_parent).map_err(|error: io::Error| StartError::Io {
        step: "create scratch directory",
        error,
    })?;
    let launched: Result<(Wayland, Nested), StartError> =
        wayland(config, formats).and_then(|wayland: Wayland| Ok((wayland, nested(config, &scratch)?)));
    let (wayland, nested) = match launched {
        Ok(launched) => launched,
        Err(error) => {
            let _ = scratch.remove();
            return Err(error);
        }
    };
    let started: Started = Started {
        runtime_dir: scratch.runtime_dir().to_path_buf(),
        host_socket: nested.host_socket.clone(),
        hyprland_pid: nested.hyprland.id(),
    };
    let (event_loop, display, mut host, pidfd, listener) = host(config, wayland, nested, events, scratch);
    if let Err(detail) = register(&event_loop, display, listener, pidfd, commands, config.start_timeout) {
        host.processes.terminate();
        let _ = host.processes.scratch.remove();
        return Err(compositor_error("event sources", &detail));
    }
    Ok((event_loop, host, started))
}

pub(super) fn run(
    config: &SessionConfig,
    formats: Vec<Format>,
    commands: Channel<Command>,
    events: Sender<Event>,
    ready: &Sender<Result<Started, StartError>>,
) {
    let (mut event_loop, mut host, started) = match prepare(config, formats, commands, events) {
        Ok(prepared) => prepared,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let _ = ready.send(Ok(started));
    let outcome = event_loop.run(None, &mut host, |host: &mut Host| {
        let _ = host.display_handle.flush_clients();
    });
    if outcome.is_err() || !matches!(host.lifecycle, lifecycle::State::Ended(_)) {
        host.lifecycle_input(lifecycle::Input::StopRequested);
    }
}
