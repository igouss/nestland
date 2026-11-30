use std::ffi::OsString;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::Duration;

use futures::channel::mpsc::UnboundedSender;
use gpui_wgpu::wgpu;
use nestland_host::buffers::BufferId;
use nestland_host::event::Event;
use nestland_host::geometry::OutputSize;
use nestland_host::input::Input;
use nestland_host::{ClientCommand, LaunchError, Session, SessionConfig};

const TICK: Duration = Duration::from_millis(1);

#[derive(Debug)]
pub enum ToHost {
    Input(Input),
    Release(BufferId),
    Presented,
    Resize(OutputSize),
    Launch(String),
    Stop,
}

#[derive(Debug)]
pub enum FromHost {
    StartFailed(String),
    Event(Event),
    Launched {
        command: String,
        outcome: Result<u32, String>,
    },
}

pub struct Bridge {
    commands: Sender<ToHost>,
    thread: Option<JoinHandle<()>>,
}

impl Bridge {
    pub fn start(
        config: SessionConfig,
        device: wgpu::Device,
        to_app: UnboundedSender<FromHost>,
    ) -> Result<Bridge, String> {
        let (commands, inbox) = mpsc::channel::<ToHost>();
        let thread: JoinHandle<()> = std::thread::Builder::new()
            .name("nestland-bridge".into())
            .spawn(move || run(config, &device, &inbox, &to_app))
            .map_err(|error| format!("cannot start the bridge thread: {error}"))?;
        Ok(Bridge {
            commands,
            thread: Some(thread),
        })
    }

    #[must_use]
    pub fn sender(&self) -> Sender<ToHost> {
        self.commands.clone()
    }

    pub fn send(&self, command: ToHost) {
        let _ = self.commands.send(command);
    }

    pub fn stop(&mut self) {
        let _ = self.commands.send(ToHost::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.stop();
    }
}

fn shell_command(command: &str) -> ClientCommand {
    ClientCommand {
        program: OsString::from("sh"),
        args: vec![OsString::from("-c"), OsString::from(command)],
        log: None,
    }
}

fn run(config: SessionConfig, device: &wgpu::Device, inbox: &Receiver<ToHost>, to_app: &UnboundedSender<FromHost>) {
    let session: Session = match Session::start(config) {
        Ok(session) => session,
        Err(error) => {
            let _ = to_app.unbounded_send(FromHost::StartFailed(error.to_string()));
            let _ = inbox.recv();
            return;
        }
    };
    let mut events_open: bool = true;
    loop {
        if events_open {
            match session.events().recv_timeout(TICK) {
                Ok(event) => {
                    let _ = to_app.unbounded_send(FromHost::Event(event));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => events_open = false,
            }
        } else {
            std::thread::sleep(TICK);
        }
        let _ = device.poll(wgpu::PollType::Poll);
        loop {
            match inbox.try_recv() {
                Ok(ToHost::Stop) | Err(TryRecvError::Disconnected) => {
                    session.stop();
                    return;
                }
                Ok(command) => execute(&session, command, to_app),
                Err(TryRecvError::Empty) => break,
            }
        }
    }
}

fn execute(session: &Session, command: ToHost, to_app: &UnboundedSender<FromHost>) {
    let _ = match command {
        ToHost::Input(input) => session.input(input),
        ToHost::Release(id) => session.release(id),
        ToHost::Presented => session.presented(),
        ToHost::Resize(size) => session.resize(size),
        ToHost::Launch(command) => {
            let outcome: Result<u32, String> = session
                .launch(shell_command(&command))
                .map_err(|error: LaunchError| error.to_string());
            let _ = to_app.unbounded_send(FromHost::Launched { command, outcome });
            Ok(())
        }
        ToHost::Stop => Ok(()),
    };
}
