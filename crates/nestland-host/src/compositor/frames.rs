use std::os::fd::{BorrowedFd, OwnedFd};
use std::time::Instant;

use smithay::backend::allocator::Buffer as _;
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::input::pointer::CursorImageSurfaceData;
use smithay::reexports::calloop::Interest;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_shm;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{DisplayHandle, Resource as _};
use smithay::utils::{Logical, Point};
use smithay::wayland::compositor::{
    BufferAssignment, CompositorHandler, Damage, SurfaceAttributes, add_blocker, with_states,
};
use smithay::wayland::dmabuf::get_dmabuf;
use smithay::wayland::shm::{BufferData, with_buffer_contents};

use super::Host;
use crate::buffers::{self, BufferId};
use crate::event::{Cursor, CursorBuffer, CursorImage, DmabufDescription, DmabufPlane, Event, Frame, Rect};
use crate::lifecycle::{self};
use crate::offer::{FormatModifier, Fourcc, Modifier};

fn damage_rect(damage: &Damage) -> Rect {
    match damage {
        Damage::Surface(r) => Rect {
            x: r.loc.x,
            y: r.loc.y,
            width: r.size.w,
            height: r.size.h,
        },
        Damage::Buffer(r) => Rect {
            x: r.loc.x,
            y: r.loc.y,
            width: r.size.w,
            height: r.size.h,
        },
    }
}

fn describe(dmabuf: &Dmabuf) -> std::io::Result<DmabufDescription> {
    let fds: Vec<OwnedFd> = dmabuf
        .handles()
        .map(|fd: BorrowedFd<'_>| fd.try_clone_to_owned())
        .collect::<std::io::Result<Vec<OwnedFd>>>()?;
    let planes: Vec<DmabufPlane> = fds
        .into_iter()
        .zip(dmabuf.offsets())
        .zip(dmabuf.strides())
        .map(|((fd, offset), stride): ((OwnedFd, u32), u32)| DmabufPlane { fd, offset, stride })
        .collect();
    let format = dmabuf.format();
    Ok(DmabufDescription {
        width: dmabuf.width(),
        height: dmabuf.height(),
        format: FormatModifier {
            fourcc: Fourcc(format.code as u32),
            modifier: Modifier(u64::from(format.modifier)),
        },
        planes,
        y_inverted: dmabuf.y_inverted(),
    })
}

fn cursor_pixels(buffer: &WlBuffer) -> Option<(u32, u32, Vec<u8>)> {
    with_buffer_contents(buffer, |ptr: *const u8, len: usize, data: BufferData| {
        let supported: bool = matches!(data.format, wl_shm::Format::Argb8888 | wl_shm::Format::Xrgb8888);
        let width: usize = usize::try_from(data.width).ok()?;
        let height: usize = usize::try_from(data.height).ok()?;
        let stride: usize = usize::try_from(data.stride).ok()?;
        let offset: usize = usize::try_from(data.offset).ok()?;
        let row: usize = width.checked_mul(4)?;
        let end: usize = offset.checked_add(stride.checked_mul(height)?)?;
        if !supported || row > stride || end > len {
            return None;
        }
        let pool: &[u8] = unsafe { std::slice::from_raw_parts(ptr, len) };
        let pixels: Vec<u8> = (0..height)
            .flat_map(|y: usize| pool[offset + y * stride..offset + y * stride + row].iter().copied())
            .collect();
        Some((u32::try_from(width).ok()?, u32::try_from(height).ok()?, pixels))
    })
    .ok()
    .flatten()
}
impl Host {
    pub(super) fn buffer_id(&mut self, buffer: &WlBuffer, dmabuf: &Dmabuf) -> Option<BufferId> {
        if let Some(id) = self.buffer_ids.get(&buffer.id()) {
            return Some(*id);
        }
        let description: DmabufDescription = describe(dmabuf).ok()?;
        let id: BufferId = BufferId(self.next_buffer);
        self.next_buffer += 1;
        self.buffer_ids.insert(buffer.id(), id);
        self.buffers.insert(id, buffer.clone());
        self.send(Event::BufferAdded {
            id,
            dmabuf: description,
        });
        Some(id)
    }

    pub(super) fn toplevel_commit(&mut self, assignment: Option<BufferAssignment>, damage: &[Damage]) {
        let committed_at: Instant = self.commit_started.pop_front().unwrap_or_else(Instant::now);
        let buffer: WlBuffer = match assignment {
            Some(BufferAssignment::NewBuffer(buffer)) => buffer,
            Some(BufferAssignment::Removed) | None => return,
        };
        let Ok(dmabuf) = get_dmabuf(&buffer).cloned() else {
            buffer.release();
            return;
        };
        let Some(id) = self.buffer_id(&buffer, &dmabuf) else {
            buffer.release();
            return;
        };
        self.stats.commits += 1;
        self.buffer_input(&buffers::Input::Committed(id));
        if self.lifecycle == lifecycle::State::Starting {
            self.lifecycle_input(lifecycle::Input::FirstFrame);
        }
        self.sequence += 1;
        self.send(Event::Frame(Frame {
            sequence: self.sequence,
            buffer: id,
            width: dmabuf.width(),
            height: dmabuf.height(),
            damage: damage.iter().map(damage_rect).collect(),
            committed_at,
            ready_at: Instant::now(),
        }));
    }

    pub(super) fn cursor_commit(&mut self, surface: &WlSurface, assignment: Option<BufferAssignment>) {
        let buffer: WlBuffer = match assignment {
            Some(BufferAssignment::NewBuffer(buffer)) => buffer,
            Some(BufferAssignment::Removed) => {
                self.send(Event::Cursor(Cursor::Hidden));
                return;
            }
            None => return,
        };
        let hotspot: Point<i32, Logical> = with_states(surface, |states| {
            states
                .data_map
                .get::<CursorImageSurfaceData>()
                .and_then(|data: &CursorImageSurfaceData| data.lock().ok().map(|attributes| attributes.hotspot))
        })
        .unwrap_or_default();
        let cursor: Option<Cursor> = match get_dmabuf(&buffer) {
            Ok(dmabuf) => describe(dmabuf).ok().map(|dmabuf: DmabufDescription| {
                Cursor::Buffer(CursorBuffer {
                    dmabuf,
                    hotspot_x: hotspot.x,
                    hotspot_y: hotspot.y,
                })
            }),
            Err(_) => cursor_pixels(&buffer).map(|(width, height, argb): (u32, u32, Vec<u8>)| {
                Cursor::Image(CursorImage {
                    width,
                    height,
                    hotspot_x: hotspot.x,
                    hotspot_y: hotspot.y,
                    argb8888_premultiplied: argb,
                })
            }),
        };
        if let Some(previous) = self.cursor_buffer.replace(buffer) {
            previous.release();
        }
        if let Some(cursor) = cursor {
            self.send(Event::Cursor(cursor));
        }
    }

    pub(super) fn before_commit(&mut self, surface: &WlSurface) {
        if !self.is_toplevel(surface) {
            return;
        }
        self.commit_started.push_back(Instant::now());
        let dmabuf: Option<Dmabuf> = with_states(surface, |states| {
            let mut cached = states.cached_state.get::<SurfaceAttributes>();
            match cached.pending().buffer.as_ref() {
                Some(BufferAssignment::NewBuffer(buffer)) => get_dmabuf(buffer).ok().cloned(),
                Some(BufferAssignment::Removed) | None => None,
            }
        });
        let Some(dmabuf) = dmabuf else {
            return;
        };
        let Ok((blocker, source)) = dmabuf.generate_blocker(Interest::READ) else {
            return;
        };
        let Some(client) = surface.client() else {
            return;
        };
        let inserted = self
            .loop_handle
            .insert_source(source, move |(), _: &mut Dmabuf, host: &mut Host| {
                let display_handle: DisplayHandle = host.display_handle.clone();
                host.client_compositor_state(&client)
                    .blocker_cleared(host, &display_handle);
                Ok(())
            });
        if inserted.is_ok() {
            add_blocker(surface, blocker);
            self.stats.fenced_commits += 1;
        }
    }
}
