use std::os::fd::OwnedFd;
use std::time::Instant;

use crate::buffers::BufferId;
use crate::lifecycle::LifecycleEvent;
use crate::offer::FormatModifier;

#[derive(Debug)]
pub struct DmabufPlane {
    pub fd: OwnedFd,
    pub offset: u32,
    pub stride: u32,
}

#[derive(Debug)]
pub struct DmabufDescription {
    pub width: u32,
    pub height: u32,
    pub format: FormatModifier,
    pub planes: Vec<DmabufPlane>,
    pub y_inverted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub sequence: u64,
    pub buffer: BufferId,
    pub width: u32,
    pub height: u32,
    pub damage: Vec<Rect>,
    pub committed_at: Instant,
    pub ready_at: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorImage {
    pub width: u32,
    pub height: u32,
    pub hotspot_x: i32,
    pub hotspot_y: i32,
    pub argb8888_premultiplied: Vec<u8>,
}

#[derive(Debug)]
pub struct CursorBuffer {
    pub dmabuf: DmabufDescription,
    pub hotspot_x: i32,
    pub hotspot_y: i32,
}

#[derive(Debug)]
pub enum Cursor {
    Hidden,
    Named(String),
    Image(CursorImage),
    Buffer(CursorBuffer),
}

#[derive(Debug)]
pub enum Event {
    Lifecycle(LifecycleEvent),
    BufferAdded { id: BufferId, dmabuf: DmabufDescription },
    Frame(Frame),
    BufferRemoved(BufferId),
    Cursor(Cursor),
}
