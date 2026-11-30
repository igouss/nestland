use std::os::fd::{AsFd as _, FromRawFd as _, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;

use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, event_created_child};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::{self, ZwpLinuxBufferParamsV1};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;

const WIDTH: u32 = 64;
const HEIGHT: u32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Created,
    Failed,
    ProtocolError,
}

#[derive(Default)]
struct Client {
    dmabuf: Option<ZwpLinuxDmabufV1>,
    outcome: Option<Outcome>,
}

impl Dispatch<WlRegistry, ()> for Client {
    fn event(
        client: &mut Client,
        registry: &WlRegistry,
        event: wl_registry::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Client>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
            && interface == "zwp_linux_dmabuf_v1"
        {
            client.dmabuf = Some(registry.bind(name, version.min(4), queue, ()));
        }
    }
}

impl Dispatch<ZwpLinuxDmabufV1, ()> for Client {
    fn event(
        _: &mut Client,
        _: &ZwpLinuxDmabufV1,
        _: <ZwpLinuxDmabufV1 as wayland_client::Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Client>,
    ) {
    }
}

impl Dispatch<ZwpLinuxBufferParamsV1, ()> for Client {
    fn event(
        client: &mut Client,
        _: &ZwpLinuxBufferParamsV1,
        event: zwp_linux_buffer_params_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Client>,
    ) {
        if let zwp_linux_buffer_params_v1::Event::Created { .. } = event {
            client.outcome = Some(Outcome::Created);
        }
        if let zwp_linux_buffer_params_v1::Event::Failed = event {
            client.outcome = Some(Outcome::Failed);
        }
    }

    event_created_child!(Client, ZwpLinuxBufferParamsV1, [
        zwp_linux_buffer_params_v1::EVT_CREATED_OPCODE => (WlBuffer, ()),
    ]);
}

impl Dispatch<WlBuffer, ()> for Client {
    fn event(
        _: &mut Client,
        _: &WlBuffer,
        _: <WlBuffer as wayland_client::Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Client>,
    ) {
    }
}

fn memfd(len: u32) -> OwnedFd {
    let fd: i32 = unsafe { libc::memfd_create(c"nestland-test".as_ptr(), libc::MFD_CLOEXEC) };
    assert!(fd >= 0, "memfd_create failed");
    let fd: OwnedFd = unsafe { OwnedFd::from_raw_fd(fd) };
    assert_eq!(
        unsafe { libc::ftruncate(std::os::fd::AsRawFd::as_raw_fd(&fd), libc::off_t::from(len)) },
        0
    );
    fd
}

pub fn submit(host_socket: &Path, fourcc: u32, modifier: u64) -> Option<Outcome> {
    let connection: Connection =
        Connection::from_socket(UnixStream::connect(host_socket).expect("connect")).expect("wayland connection");
    let mut queue: EventQueue<Client> = connection.new_event_queue();
    let handle: QueueHandle<Client> = queue.handle();
    let mut client: Client = Client::default();
    connection.display().get_registry(&handle, ());
    queue.roundtrip(&mut client).expect("registry roundtrip");
    let dmabuf: ZwpLinuxDmabufV1 = client.dmabuf.clone().expect("zwp_linux_dmabuf_v1 global");
    let params: ZwpLinuxBufferParamsV1 = dmabuf.create_params(&handle, ());
    let stride: u32 = WIDTH * 4;
    let fd: OwnedFd = memfd(stride * HEIGHT);
    let high: u32 = u32::try_from(modifier >> 32).expect("high half");
    let low: u32 = u32::try_from(modifier & 0xffff_ffff).expect("low half");
    params.add(fd.as_fd(), 0, 0, stride, high, low);
    params.create(
        i32::try_from(WIDTH).expect("width"),
        i32::try_from(HEIGHT).expect("height"),
        fourcc,
        zwp_linux_buffer_params_v1::Flags::empty(),
    );
    if queue
        .roundtrip(&mut client)
        .and_then(|_| queue.roundtrip(&mut client))
        .is_err()
    {
        return Some(Outcome::ProtocolError);
    }
    client.outcome
}
