# nestland-host API

All types live in `nestland_host`; module paths are given where they are not
re-exported at the crate root.

## Starting a session

```rust
let offer = DmabufOffer::new(DeviceId(render_node_rdev), [
    FormatModifier { fourcc: Fourcc::XRGB8888, modifier: Modifier::LINEAR },
])?;
let mut config = SessionConfig::new(OutputSize::new(1280, 720).unwrap(), offer);
config.background = Rgb::new(0x10, 0x10, 0x10);
let session = Session::start(config)?;
```

`SessionConfig` fields: `size: OutputSize` (pixels, 1..=16384 a side),
`scale: Scale` (Hyprland's monitor scale, (0, 10]), `background: Rgb`,
`offer: DmabufOffer`, `keyboard: KeyboardConfig` (xkb rules, model, layout,
variant, options; repeat rate and delay), `start_timeout: Duration`,
`hyprland_binary: PathBuf`, `scratch_parent: PathBuf` (the private runtime
directory is created under it; default `std::env::temp_dir()`),
`hyprland_log: Option<PathBuf>` (Hyprland's stdout and stderr, else
discarded).

`Session::start` refuses with `StartError::Guard` when another GPU's DRM
nodes are visible, `UnsupportedFourcc`, `Io` or `Compositor` for set-up
failures. It returns once Hyprland is spawned; the first frame is announced
by `Event::Lifecycle(LifecycleEvent::Running)`.

## Events

`session.events()` is a `std::sync::mpsc::Receiver<Event>`:

- `Lifecycle(Running)`, then exactly one `Lifecycle(Ended(reason))` with
  `EndReason::Stopped | StartTimedOut | HyprlandExited(Exit::Code | Signal)`.
- `BufferAdded { id: BufferId, dmabuf: DmabufDescription }` the first time a
  buffer is committed: `width`, `height`, `format` (fourcc and modifier),
  every plane's owned `fd`, `offset` and `stride`, `y_inverted`. Import it
  once and key the import by `id`.
- `Frame { sequence, buffer, width, height, damage, committed_at, ready_at }`
  when a committed buffer's rendering has finished. Empty `damage` means
  the whole buffer.
- `BufferRemoved(id)` when the client destroyed the buffer: drop the import.
- `Cursor(Hidden | Named(name) | Image(CursorImage) | Buffer(CursorBuffer))`.
  Nested Hyprland sends `Buffer`: a dma-buf and its hotspot, valid until the
  next `Cursor` event.

## Consumer contract

- `release(id)` when the app no longer samples a frame's buffer. A buffer is
  returned to Hyprland only once it is released and a newer one replaced it.
- `presented()` after showing a frame. It answers Hyprland's frame callbacks,
  so Hyprland draws its next frame, but only once no superseded buffer is
  still held: release the previous frame's buffer before or soon after
  presenting the next, or the nest waits.

## Input

`session.input(Input)` with `Key { evdev_code, pressed, modifiers }`,
`PointerMotion { x, y }` (output pixels), `PointerButton { evdev_code,
pressed }`, `PointerScroll(Scroll)`, `PointerLeft`, `FocusGained`,
`FocusLost`. Keyboard focus starts on the nest.

## Size, clients, windows

- `resize(OutputSize)`: the next frames have the new size.
- `launch(ClientCommand { program, args, log })` returns the client's PID;
  `windows()` and `active_window()` query the nested Hyprland's IPC.
- `hyprland_pid()`, `runtime_dir()`, `host_socket()`, `stats()`.

## Ending

`stop()` or dropping the session terminates Hyprland and every client in
their process groups and by recorded descendant PIDs, and removes the
runtime directory. Commands sent after the end return `SessionEnded`.

## Test-only readback

With the `readback` feature, `readback::Readback::new(render_node)` and
`read(&DmabufDescription) -> Image` import a frame into smithay's GLES
renderer and read its pixels. The app does not enable this feature.
