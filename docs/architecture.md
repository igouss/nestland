# Architecture

Each section states an invariant, the force behind it and the gate that
enforces it. History lives in git.

## Workspace cut

| Crate | Holds | Force |
|---|---|---|
| `crates/nestland-host` | everything that needs smithay or child processes, nothing that needs GPUI | isolation from a heavy dependency in both directions: the app's UI code never compiles smithay types, and the host builds and is tested headlessly with no GUI toolkit; the headless end-to-end tests in `crates/nestland-host/tests` are the test seam that uses it |
| `crates/nestland` | the GPUI binary: imports frames, paints them, forwards input; see [app.md](app.md) | the app; isolation from smithay is the host's force above |

Gate: `scripts/dependency-check` fails when `cargo tree` for
`nestland-host` reaches GPUI, wgpu or ash (a consequence check, cm-clt).

Vendored third-party crates (`vendor/`, see
[vendor-patches.md](vendor-patches.md)) are excluded from the workspace, so
the workspace lints, rustfmt and the no-comments gate (which covers
`crates/`, `gates.sh` and `scripts/`) do not apply to them.

## Inside the host: a pure core as modules, not a crate

`lifecycle`, `buffers`, `offer`, `geometry`, `hyprland_config` and `input`
are pure: data and functions, no I/O, no unsafe. They stay modules of
`nestland-host` because nothing else consumes them and a second crate would
add a compile unit and a boundary without a second user (cm-xrl). What a
crate boundary would prove is proved by `scripts/pure-core` instead: each of
those files must compile alone with `rustc` (no smithay, no other module of
the crate) and contain no `std::fs|io|net|process|thread|os|env|time`, no
`unsafe`. Gate: `scripts/pure-core` in `gates.sh`.

## The nested session's lifecycle is a sum type

`lifecycle::State` is `Starting | Running | Ended(EndReason)`. `decide(&State,
&Input)` returns facts and requests as data; `evolve(State, &Fact)` folds a
fact. The shell (`compositor::Host::lifecycle_input`) executes the requests:
terminate the processes, remove the scratch directory, announce the
`LifecycleEvent` to the caller, stop the event loop on `Ended`. Force:
start, stop, drop and an unexpected Hyprland exit all have to end in the
same cleanup, observable by the caller. Gates: `tests/lifecycle.rs` covers
every state x input pair of `decide` and every state x fact pair of
`evolve`; `clippy::wildcard_enum_match_arm` is denied; cargo-mutants on the
pure modules leaves no survivor.

## Only the caller's GPU is visible

A GPU that hangs the machine when opened must never be opened, and Mesa's
Vulkan and EGL enumeration open every DRM node they can see. Two layers:

- `guard::ensure_only_device(main_device)` runs first in `Session::start`
  and `Readback::new`: every character device of major 226 under
  `/dev/dri` must resolve, through `/sys/dev/char`, to the same parent
  device as the caller's main device, or the start is refused. It only
  stats; it opens nothing but the `/dev/dri` directory.
- `scripts/guarded-run` (the Cargo runner for this workspace) enters a user,
  mount and PID namespace, bind-mounts `/dev/null` over every DRM node that
  does not belong to `NESTLAND_RENDER_NODE`, drops back to the caller's uid
  and runs the binary under `catatonit`.

This generalises "hide renderD129" to "only the main device's nodes are
visible", with no machine-specific node names in the repository.
Gates: `tests/guard.rs`; an unguarded test run fails with
`Guard(ForeignDevice { node: "/dev/dri/card0" })` after opening only
`/dev/dri`.

## Hyprland is isolated from the user's session

Hyprland runs with a cleared environment: a private `HOME`, `XDG_*_HOME` and
`XDG_RUNTIME_DIR` in a fresh 0700 scratch directory, no D-Bus address,
`LIBSEAT_BACKEND=seatd` with a nonexistent `SEATD_SOCK`, `--config` pointing
at the generated `hyprland.lua`, its own process group and
`PR_SET_PDEATHSIG` from the compositor thread. Clients get the caller's
environment minus `WAYLAND_DISPLAY`, `WAYLAND_SOCKET`, `HYPRLAND_*`,
`DISPLAY` and activation tokens, with `WAYLAND_DISPLAY` set to the nested
socket's absolute path. Force: otherwise Hyprland asks logind for the user's
session, writes the user's dconf and reads the user's config. Gate:
`tests/clients.rs` checks that a launched client leaves the real desktop's
window count unchanged.

The scratch path must stay short: the nested IPC socket path
`<scratch>/hypr/<signature>/.socket2.sock` has to fit 107 bytes;
`Scratch::create` refuses a parent that is too long.

## Only the caller's dma-buf allow-list is offered and imported

The dma-buf feedback lists exactly the caller's `DmabufOffer` (main device
plus format/modifier pairs); `dmabuf_imported` refuses any buffer whose
format/modifier pair is not in it. Force: the app can only import what its
GPU device supports. smithay itself kills a client that uses an unadvertised
fourcc; the modifier check is ours. Gates: `tests/dmabuf_filter.rs` (red with
the modifier check removed), `tests/formats.rs`.

## Frames are handed over only once rendered

A toplevel commit with a dma-buf is held back by a smithay
`DmabufBlocker` until the buffer's implicit fence for reading signals.
Force: the app must not sample a buffer Hyprland's GPU work is still
writing. This is a trusted boundary (below); `examples/bench` shows its
cost as `commit_to_ready_us`.

## A superseded buffer the consumer holds is never re-rendered

The host holds every committed buffer the consumer has not released; the
`buffers::Ledger` tracks the current buffer (sampled or done) and the
superseded buffers the consumer still samples (draining).
`wl_buffer.release` is sent only for a buffer that is neither current nor
held. Nested Hyprland 0.56.2's backend ignores `wl_buffer.release`: its
swapchain reuses buffers in rotation. So the frame callback is the lever:
`presented()` answers the client's frame callbacks only when nothing is
draining, and a release that empties the draining set answers a deferred
presentation. With at most the current buffer held, Hyprland's next render
goes to another buffer of its swapchain. Gates: `tests/buffers.rs`,
`tests/held_buffers.rs`.

Exception, not prevented: during start-up nested Hyprland commits its first
buffer a second time, with full damage and without waiting for a frame
callback, while that buffer is current and may be sampled. The guarantee
above therefore holds from the second commit on, not for the first frame.
Gate (characterisation): `tests/pacing.rs`
`hyprland_recommits_its_first_buffer_once_without_a_frame_callback`.

## The nest's frame rate follows the consumer's

Frame callbacks are answered only by `presented()`, never on a timer.
Gate: `tests/pacing.rs` (no presentation: no new frame; one presentation:
one frame; presenting every frame: animation).

## Start-up nudges

Nested Hyprland can miss its own start-up events under load. While starting,
the host pings the xdg_wm_base client every 100 ms (otherwise aquamarine's
queued output announcement may wait for its socket to become readable) and
repeats the toplevel configure every second (otherwise a configure that
arrived before Hyprland listened leaves the output without a mode). Both
stop at the first frame. Gate: `scripts/stress-start BATCHES PARALLEL`
starts sessions in parallel and fails on any that does not run; with the
repeated configure disabled it failed 74 of 240 starts, with it 0 of 240.

## The caller's modifier state is applied by key presses

A `wl_keyboard.modifiers` event did not shift the next key inside nested
Hyprland, so before each key the host presses or releases the left modifier
keys (and toggles the locks) until its xkb state matches the caller's
`Modifiers`. Gate: `tests/modifiers.rs` (pure), `tests/clients.rs`.

## Code carries no comments

Names and types carry the what; this directory carries the why. Gate:
`scripts/no-comments` over `crates/`, `gates.sh` and `scripts/`.
Because there are no doc comments, `clippy::missing_errors_doc` and
`missing_panics_doc` are allowed in the workspace lints; every other
pedantic lint is an error under `-D warnings`.

## Trusted boundary

What the tests assume rather than prove, and what each assumption voids:

| Assumption | Voids if false | Tested against the real dependency by |
|---|---|---|
| The i915 implicit fence of a dma-buf covers Hyprland's rendering into it (Hyprland does not use explicit sync towards the host) | frames could be sampled mid-render | not directly; readback tests see complete frames, bench shows a real wait of about 11 ms |
| Hyprland renders a new frame only after its frame callback is answered | pacing and the held-buffer guarantee | `tests/pacing.rs`, `tests/held_buffers.rs` |
| Hyprland's swapchain picks a buffer other than the current one for the next frame | the held-buffer guarantee | `tests/held_buffers.rs` |
| smithay rejects unadvertised fourccs with a protocol error | the allow-list for fourccs | `tests/dmabuf_filter.rs` |
| Every process Hyprland or a client starts stays a descendant until it is killed | cleanup of double-forked daemons | `tests/stop.rs`, `tests/drop.rs`, `tests/hyprland_exit.rs` (foot and its shell only) |
| `unsafe` in `process.rs` (`pre_exec`, `kill`, `pidfd_open`) and `compositor/frames.rs` (reading an shm cursor pool) is sound | memory or process safety | review |

## Views

No views command is built: the owner decided so on 2026-11-30
(docs/operator-decisions.md).
