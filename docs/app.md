# The app: `crates/nestland`

Each section states an invariant, the force behind it and the gate that
enforces it. The host crate's invariants are in [architecture.md](architecture.md).

## Shape

| Module | Holds | Pure |
|---|---|---|
| `phase` | the session's lifecycle as the UI sees it | yes |
| `presentation` | which nest buffer is shown, when to present, when to release | yes |
| `keyboard` | the escape chord, key names, the keys the nest holds | yes |
| `pointer` | button codes and scroll conversion | yes |
| `geometry` | logical to device sizes, pointer mapping, resize debounce | yes |
| `cli` | command-line parsing | yes |
| `stats` | frame-rate and latency summaries | yes |
| `gpu` | adapter check, importable modifiers, dma-buf import | no (Vulkan, `unsafe`) |
| `bridge` | the thread that owns the host `Session` | no (threads) |
| `settings`, `signals` | the session's configuration, SIGTERM/SIGINT/SIGHUP | no |
| `app` (`mod`, `input`, `view`) | the GPUI view: wiring the above together | no |

The pure modules are modules, not a crate: nothing else consumes them, and
what a crate boundary would prove is proved by `scripts/pure-core`, which
compiles each of them alone with `rustc` (no dependency, no other module) and
rejects `std::fs|io|net|process|thread|os|env|time` and `unsafe` in them.
Force: the decisions are tested without a GPU, a compositor or a thread
(cm-hkg). Gate: `scripts/pure-core`; tests in `tests/{phase,presentation,keyboard,pointer,geometry,cli,stats}.rs`.

## The app starts only on the caller's GPU

`main` runs `nestland_host::guard::ensure_only_device` for
`NESTLAND_RENDER_NODE` (default `/dev/dri/renderD128`) before GPUI creates a
Vulkan instance, and exits with status 2 if another GPU's DRM node is visible.
After the window opens, `gpu::check_adapter` refuses an adapter that is not
Vulkan, is a software rasteriser, or sits on another PCI device than the
render node. Force: Mesa's Vulkan enumeration opens every render node it can
see, and one GPU on the development machine hangs it. The documented way to
run the app is through `scripts/guarded-run`. Evidence (not a gate): under
`strace -f` a full end-to-end test opened only the render node of the
guarded GPU, and an unguarded start refused after opening only `/dev/dri`.

## Frames reach GPUI without a CPU copy

Each `BufferAdded` is imported once (`gpu::import`): a `VkImage` with
`DRM_FORMAT_MODIFIER_EXT` tiling and the dma-buf's explicit plane layouts,
memory imported from the dma-buf's fd, wrapped by
`texture_from_raw_foreign` and `create_texture_from_hal` as a
`TEXTURE_BINDING`-only texture, then painted with `paint_surface_with` at one
texel per device pixel. Planes must share one buffer (checked by inode).
Force: a 4K frame copied through the CPU costs more than the frame budget.
Gate: `scripts/zero-copy` fails if `crates/nestland/src` names any call or
usage flag that maps, reads, writes or copies pixel data (`map_async`,
`write_texture`, `copy_*`, `COPY_SRC`, `TRANSFER_*`, `MAP_*`,
`map_memory`, the host's shm cursor bytes). It is a structural check of this
crate's sources: it cannot see what GPUI, wgpu or the driver do, and a copy
written in a way the pattern does not name would pass.

## A buffer is released only after the GPU stopped sampling it

`presentation` is a sum type (`Blank | Pending | Shown`) with `decide` and
`evolve`. Rendering a pending buffer registers a `on_next_frame` callback;
when it runs, the GPUI frame that sampled the new buffer has been submitted,
so the app calls `presented()` and registers `queue.on_submitted_work_done`
for the previous buffer, whose callback sends `release`. The bridge thread
polls the device every millisecond so the callback fires even when GPUI draws
nothing more. Force: the host may hand a released buffer back to Hyprland,
which then renders into it; releasing it while a GPUI frame still samples it
would tear. A frame that replaces one never painted is released the same way.
Gates: `tests/presentation.rs` (every state x input of `decide`, every state
x fact of `evolve`); end to end, every frame of a client blinking between two
colours shows one of them (`tests/first_frames.rs`).

## Imported buffers keep their contents and compression on first use

The image is created in `UNDEFINED` (Vulkan requires it for images with
external memory) and wrapped with the vendored wgpu-hal's
`texture_from_raw_foreign` naming `GENERAL` as its layout, so its first
barrier is an ownership acquire from `VK_QUEUE_FAMILY_FOREIGN_EXT` instead of
a plain transition from `UNDEFINED` (`docs/vendor-patches.md`). On ANV the
queue family transfer is what keeps the aux state: an acquire whose old
layout is `UNDEFINED` also passed the check, a transition without the
transfer did not. With the Khronos validation layer the import and the
barriers report no error (the only report is a SPIR-V layout error in one of
GPUI's own shaders). Force: with `UNDEFINED` the Intel driver
reinitialised the Y-tiled CCS aux state and each CCS buffer's first use showed
black. Gate: `tests/first_frames.rs` reads back every outer frame from the
app's start; LINEAR, Y-tiled and CCS show only Hyprland's own first black frame
before the nest's colour (three black frames for CCS without the fix).

## The session's lifecycle drives the UI through an explicit state

`phase::Phase` is `Starting | Running | Ended(EndReason)`; `decide` returns
facts and requests (launch the `--exec` clients, stop the session, repaint,
quit), `evolve` folds the facts. Closing the window, SIGTERM, SIGINT and
SIGHUP all become `CloseRequested`, which stops the session (Hyprland, its
clients, the scratch directory) before the app quits. Gates:
`tests/phase.rs`; `tests/closing.rs` (closing the window and SIGTERM leave no
Hyprland or client process); `clippy::wildcard_enum_match_arm` is denied.

## The host's session lives on its own thread

`Session::events()` is a borrowed `std::sync::mpsc::Receiver`, so the
`Session` cannot be shared with GPUI's executor. `bridge` owns it on a
thread that waits up to 1 ms for an event, forwards it to the UI through an
unbounded channel, polls the wgpu device and runs the UI's commands. Cost:
the thread wakes 1000 times a second while the nest runs.

## Input

The nest surface takes keyboard focus. GPUI's `KeyCodeEvent` (vendored patch)
carries the evdev code and the modifier and lock state before the key; the
app forwards it unchanged, so Hyprland applies its own key repeat (GPUI's
synthesised repeats never reach the nest) and the xkb layout the app passes
from `XKB_DEFAULT_RULES`, `_MODEL`, `_LAYOUT`, `_VARIANT` and `_OPTIONS`.
The escape chord (default `ctrl+alt+g`, `--escape-chord`; a physical key,
whatever the layout) releases every key the nest still holds and moves the
keyboard to the launcher entry; Escape in the entry or a click on the nest
gives it back. Losing focus or window activation also releases the held keys
and sends `FocusLost`. Pointer positions are mapped from the element's
logical pixels to the frame's device pixels; outside the frame the nest gets
a pointer leave. Gates: `tests/keyboard.rs`, `tests/pointer.rs`,
`tests/geometry.rs`; end to end `tests/typing.rs` (typing reaches a client,
the chord sends typing to the launcher, pointer motion moves the keyboard
between two clients, also with the outer nest at scale 2).

## Size and scale

The nest's output is the nest area's size in device pixels, applied after the
size has been stable for 100 ms; Hyprland runs at the window's scale factor,
so the nest is drawn 1:1 in device pixels and its clients look as large as on
the desktop. Known limit: the scale is fixed when the session starts.
Gate: `tests/resize.rs`.

## Trusted boundary

| Assumption | Voids if false | Tested against the real dependency by |
|---|---|---|
| A texture created from a dma-buf stays valid after the client destroys the `wl_buffer`, because the app holds its own fd | showing a frame after `BufferRemoved` | not directly |
| `on_submitted_work_done` registered after a submit fires only after that submission and every earlier one finished | release while sampled | `tests/first_frames.rs` (steady-state animation) |
| Naming `GENERAL` as the layout of a dma-buf another API rendered into is what the driver expects for a foreign acquire (the convention of wlroots and others; the specification leaves it to the external producer) | first-use contents | `tests/first_frames.rs` CCS checks on ANV only |
| An acquire from the foreign queue family on first use is enough; later frames that Hyprland renders into the same buffer need no further ownership transfer and no release barrier | correctness of tiled and CCS frames after the first | `tests/first_frames.rs` animation tests (3 s, every frame one of two colours) |
| `unsafe` in `gpu.rs` (raw Vulkan image creation, memory import, `texture_from_raw_foreign`, `create_texture_from_hal`) and `signals.rs` (`libc::signal` with a handler that only stores an atomic) is sound | memory safety | review |
| The vendored patches (`docs/vendor-patches.md`) are correct | as each row says | the check named in each row |
| GPUI calls `on_next_frame` callbacks after the previous frame's submit | presenting before the frame is shown | `tests/first_frames.rs` |
