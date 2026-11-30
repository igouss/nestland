use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use smithay::backend::allocator::{Format, Fourcc as SmithayFourcc, Modifier as SmithayModifier};
use smithay::reexports::calloop::channel::{self};

use crate::buffers::BufferId;
use crate::compositor::Stats;
use crate::event::Event;
use crate::geometry::OutputSize;
use crate::guard::{self, GuardError};
use crate::hyprland_config::{KeyboardConfig, Rgb, Scale};
use crate::input::Input;
use crate::ipc::{self, IpcError, Window};
use crate::offer::{DmabufOffer, Fourcc};
use crate::process::ClientCommand;

mod setup;

const HOST_SOCKET: &str = "host-0";
const CONFIG_FILE: &str = "hyprland.lua";
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug)]
pub struct SessionConfig {
    pub size: OutputSize,
    pub scale: Scale,
    pub background: Rgb,
    pub offer: DmabufOffer,
    pub keyboard: KeyboardConfig,
    pub start_timeout: Duration,
    pub hyprland_binary: PathBuf,
    pub scratch_parent: PathBuf,
    pub hyprland_log: Option<PathBuf>,
}

impl SessionConfig {
    #[must_use]
    pub fn new(size: OutputSize, offer: DmabufOffer) -> SessionConfig {
        SessionConfig {
            size,
            scale: Scale::ONE,
            background: Rgb::new(0, 0, 0),
            offer,
            keyboard: KeyboardConfig::default(),
            start_timeout: Duration::from_secs(20),
            hyprland_binary: PathBuf::from("Hyprland"),
            scratch_parent: std::env::temp_dir(),
            hyprland_log: None,
        }
    }
}

#[derive(Debug)]
pub enum StartError {
    Guard(GuardError),
    UnsupportedFourcc(Fourcc),
    Io { step: &'static str, error: io::Error },
    Compositor { step: &'static str, detail: String },
    ThreadGone,
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::Guard(error) => error.fmt(f),
            StartError::UnsupportedFourcc(fourcc) => write!(f, "fourcc {:#010x} is not a known DRM format", fourcc.0),
            StartError::Io { step, error } => write!(f, "{step}: {error}"),
            StartError::Compositor { step, detail } => write!(f, "{step}: {detail}"),
            StartError::ThreadGone => f.write_str("the compositor thread ended before reporting its start"),
        }
    }
}

impl std::error::Error for StartError {}

#[derive(Debug)]
pub enum LaunchError {
    NestNotReady,
    Spawn(io::Error),
    SessionEnded,
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchError::NestNotReady => f.write_str("the nested Hyprland has not created its Wayland socket yet"),
            LaunchError::Spawn(error) => write!(f, "spawn client: {error}"),
            LaunchError::SessionEnded => f.write_str("the session has ended"),
        }
    }
}

impl std::error::Error for LaunchError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionEnded;

impl fmt::Display for SessionEnded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the session has ended")
    }
}

impl std::error::Error for SessionEnded {}

enum Command {
    Input(Input),
    Release(BufferId),
    Presented,
    Resize(OutputSize),
    Launch(ClientCommand, Sender<Result<u32, LaunchError>>),
    Stats(Sender<Stats>),
    Stop,
}

struct Started {
    runtime_dir: PathBuf,
    host_socket: PathBuf,
    hyprland_pid: u32,
}

pub struct Session {
    commands: channel::Sender<Command>,
    events: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
    runtime_dir: PathBuf,
    host_socket: PathBuf,
    hyprland_pid: u32,
}

impl Session {
    pub fn start(config: SessionConfig) -> Result<Session, StartError> {
        guard::ensure_only_device(config.offer.main_device()).map_err(StartError::Guard)?;
        let formats: Vec<Format> = smithay_formats(&config.offer)?;
        let (ready_tx, ready_rx) = mpsc::channel::<Result<Started, StartError>>();
        let (event_tx, event_rx) = mpsc::channel::<Event>();
        let (command_tx, command_rx) = channel::channel::<Command>();
        let thread: JoinHandle<()> = std::thread::Builder::new()
            .name("nestland-host".into())
            .spawn(move || setup::run(&config, formats, command_rx, event_tx, &ready_tx))
            .map_err(|error: io::Error| StartError::Io {
                step: "spawn compositor thread",
                error,
            })?;
        let started: Result<Started, StartError> = ready_rx.recv().unwrap_or(Err(StartError::ThreadGone));
        match started {
            Ok(started) => Ok(Session {
                commands: command_tx,
                events: event_rx,
                thread: Some(thread),
                runtime_dir: started.runtime_dir,
                host_socket: started.host_socket,
                hyprland_pid: started.hyprland_pid,
            }),
            Err(error) => {
                let _ = thread.join();
                Err(error)
            }
        }
    }

    #[must_use]
    pub fn events(&self) -> &Receiver<Event> {
        &self.events
    }

    fn command(&self, command: Command) -> Result<(), SessionEnded> {
        self.commands.send(command).map_err(|_| SessionEnded)
    }

    pub fn input(&self, input: Input) -> Result<(), SessionEnded> {
        self.command(Command::Input(input))
    }

    pub fn release(&self, buffer: BufferId) -> Result<(), SessionEnded> {
        self.command(Command::Release(buffer))
    }

    pub fn presented(&self) -> Result<(), SessionEnded> {
        self.command(Command::Presented)
    }

    pub fn resize(&self, size: OutputSize) -> Result<(), SessionEnded> {
        self.command(Command::Resize(size))
    }

    pub fn launch(&self, client: ClientCommand) -> Result<u32, LaunchError> {
        let (reply_tx, reply_rx) = mpsc::channel::<Result<u32, LaunchError>>();
        self.command(Command::Launch(client, reply_tx))
            .map_err(|_| LaunchError::SessionEnded)?;
        reply_rx
            .recv_timeout(LAUNCH_TIMEOUT)
            .unwrap_or(Err(LaunchError::SessionEnded))
    }

    pub fn stats(&self) -> Result<Stats, SessionEnded> {
        let (reply_tx, reply_rx) = mpsc::channel::<Stats>();
        self.command(Command::Stats(reply_tx))?;
        reply_rx.recv_timeout(LAUNCH_TIMEOUT).map_err(|_| SessionEnded)
    }

    pub fn windows(&self) -> Result<Vec<Window>, IpcError> {
        ipc::windows(&self.runtime_dir)
    }

    pub fn active_window(&self) -> Result<Option<Window>, IpcError> {
        ipc::active_window(&self.runtime_dir)
    }

    #[must_use]
    pub fn hyprland_pid(&self) -> u32 {
        self.hyprland_pid
    }

    #[must_use]
    pub fn runtime_dir(&self) -> &Path {
        &self.runtime_dir
    }

    #[must_use]
    pub fn host_socket(&self) -> &Path {
        &self.host_socket
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn smithay_formats(offer: &DmabufOffer) -> Result<Vec<Format>, StartError> {
    offer
        .formats()
        .map(|candidate| {
            let code: SmithayFourcc = SmithayFourcc::try_from(candidate.fourcc.0)
                .map_err(|_| StartError::UnsupportedFourcc(candidate.fourcc))?;
            Ok(Format {
                code,
                modifier: SmithayModifier::from(candidate.modifier.0),
            })
        })
        .collect()
}
