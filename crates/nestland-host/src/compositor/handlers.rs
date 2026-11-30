use smithay::backend::allocator::Buffer as _;
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::input::keyboard::KeyboardHandle;
use smithay::input::pointer::CursorImageStatus;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_seat::WlSeat;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, DisplayHandle, Resource as _};
use smithay::utils::{SERIAL_COUNTER, Serial};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    BufferAssignment, CompositorClientState, CompositorHandler, CompositorState, SurfaceAttributes,
    add_pre_commit_hook, with_states,
};
use smithay::wayland::dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier};
use smithay::wayland::shell::xdg::ShellClient;
use smithay::wayland::shell::xdg::{PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::{delegate_compositor, delegate_dmabuf, delegate_seat, delegate_shm, delegate_xdg_shell};

use super::{ClientState, Host, configure};
use crate::buffers::{self};
use crate::event::{Cursor, Event};
use crate::offer::{FormatModifier, Fourcc, Modifier};

impl CompositorHandler for Host {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client
            .get_data::<ClientState>()
            .expect("every client is inserted with ClientState")
            .compositor_state
    }

    fn new_surface(&mut self, surface: &WlSurface) {
        add_pre_commit_hook::<Host, _>(surface, |host: &mut Host, _: &DisplayHandle, surface: &WlSurface| {
            host.before_commit(surface);
        });
    }

    fn commit(&mut self, surface: &WlSurface) {
        let (assignment, callbacks, damage) = with_states(surface, |states| {
            let mut cached = states.cached_state.get::<SurfaceAttributes>();
            let current: &mut SurfaceAttributes = cached.current();
            (
                current.buffer.take(),
                std::mem::take(&mut current.frame_callbacks),
                std::mem::take(&mut current.damage),
            )
        });
        self.pending_callbacks.extend(callbacks);
        if self.is_toplevel(surface) {
            self.toplevel_commit(assignment, &damage);
        } else if self.is_cursor(surface) {
            self.cursor_commit(surface, assignment);
        } else if let Some(BufferAssignment::NewBuffer(buffer)) = assignment {
            buffer.release();
        }
    }
}

impl BufferHandler for Host {
    fn buffer_destroyed(&mut self, buffer: &WlBuffer) {
        if let Some(id) = self.buffer_ids.remove(&buffer.id()) {
            self.buffer_input(&buffers::Input::Destroyed(id));
            self.buffers.remove(&id);
            self.send(Event::BufferRemoved(id));
        }
    }
}

impl ShmHandler for Host {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl SeatHandler for Host {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Host> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _seat: &Seat<Host>, image: CursorImageStatus) {
        match image {
            CursorImageStatus::Hidden => {
                self.cursor_surface = None;
                self.send(Event::Cursor(Cursor::Hidden));
            }
            CursorImageStatus::Named(icon) => {
                self.cursor_surface = None;
                self.send(Event::Cursor(Cursor::Named(icon.name().to_owned())));
            }
            CursorImageStatus::Surface(surface) => self.cursor_surface = Some(surface),
        }
    }
}

impl XdgShellHandler for Host {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_client(&mut self, client: ShellClient) {
        self.shell_clients.push(client);
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        configure(&surface, self.size);
        if self.focused {
            let keyboard: KeyboardHandle<Host> = self.keyboard.clone();
            keyboard.set_focus(self, Some(surface.wl_surface().clone()), SERIAL_COUNTER.next_serial());
        }
        self.toplevel = Some(surface);
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        if self.toplevel.as_ref() == Some(&surface) {
            self.toplevel = None;
        }
    }

    fn new_popup(&mut self, _surface: PopupSurface, _positioner: PositionerState) {}

    fn grab(&mut self, _surface: PopupSurface, _seat: WlSeat, _serial: Serial) {}

    fn reposition_request(&mut self, _surface: PopupSurface, _positioner: PositionerState, _token: u32) {}
}

impl DmabufHandler for Host {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf_state
    }

    fn dmabuf_imported(&mut self, _global: &DmabufGlobal, dmabuf: Dmabuf, notifier: ImportNotifier) {
        let format = dmabuf.format();
        let candidate: FormatModifier = FormatModifier {
            fourcc: Fourcc(format.code as u32),
            modifier: Modifier(u64::from(format.modifier)),
        };
        if self.offer.accepts(candidate) {
            let _ = notifier.successful::<Host>();
        } else {
            notifier.failed();
        }
    }
}

delegate_compositor!(Host);
delegate_shm!(Host);
delegate_seat!(Host);
delegate_xdg_shell!(Host);
delegate_dmabuf!(Host);
