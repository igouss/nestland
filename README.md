# nestland

nestland runs a live, nested [Hyprland](https://hyprland.org) session as one
element of a [GPUI](https://github.com/zed-industries/zed) window (the
community edition, gpui-ce 0.3) on Wayland. Hyprland draws into dma-bufs;
nestland imports them into GPUI's Vulkan device without copying a pixel,
paints them as a surface, and forwards the window's keyboard and pointer
input back into the nest.

The window has a one-line toolbar (the session's state and a launcher entry)
above the nest. The nest follows the window's size, runs at the window's scale
factor and shows the nested Hyprland's own cursor.

## Requirements

- Linux with a Wayland compositor, Hyprland 0.56 (tested with 0.56.2) on
  `PATH`.
- A GPU whose Vulkan driver supports `VK_EXT_image_drm_format_modifier` and
  dma-buf import (tested on an Intel iGPU with Mesa's ANV). Only the GPU of
  `NESTLAND_RENDER_NODE` may be visible to the process (see below).
- `unshare` from util-linux with unprivileged user namespaces, and
  `catatonit`, for `scripts/guarded-run`.
- For the tests: `foot` (the test client) and `hyprctl`.
- A Rust toolchain with edition 2024 (1.88 or later).

## Build and run

```sh
cargo run --release -p nestland -- --exec foot
```

`cargo run` starts the binary through `scripts/guarded-run` (the runner in
`.cargo/config.toml`, which also sets `TMPDIR=/var/tmp`). To start a built
binary directly, wrap it the same way: `scripts/guarded-run
target/release/nestland --exec foot`. The nested session's scratch directory
is created under `TMPDIR`, and the nested Hyprland's socket paths must fit
107 bytes, so `TMPDIR` must be short (`/tmp` or `/var/tmp`; about 10
characters at most).

`scripts/guarded-run` hides the DRM nodes of every GPU except the one named
by `NESTLAND_RENDER_NODE` (default `/dev/dri/renderD128`) before Vulkan can
open them; the app itself refuses to start while another GPU's nodes are
visible. Set `NESTLAND_RENDER_NODE` if your GPU's render node differs.

Options:

| Option | Meaning |
|---|---|
| `--size WxH` | initial size of the nest area, in logical pixels (default 1280x800) |
| `--exec CMD` | run `sh -c CMD` in the nest once it runs; repeatable |
| `--modifier NAME` | offer Hyprland this buffer layout: `linear`, `x-tiled`, `y-tiled`, `y-tiled-ccs`; repeatable (default: linear, x-tiled, y-tiled, y-tiled-ccs; Hyprland picks the compressed one) |
| `--background RRGGBB` | the nest's background colour |
| `--escape-chord CHORD` | the chord that takes the keyboard back from the nest (default `ctrl+alt+g`) |

Environment: `XKB_DEFAULT_RULES`, `XKB_DEFAULT_MODEL`, `XKB_DEFAULT_LAYOUT`,
`XKB_DEFAULT_VARIANT` and `XKB_DEFAULT_OPTIONS` set the nest's keyboard
layout; `NESTLAND_HYPRLAND_LOG=FILE` keeps the nested Hyprland's log;
`NESTLAND_STATS=1` prints frame rate and latency every two seconds. The
nest's scratch directory goes under `TMPDIR` (default `/tmp`).

## Keys

- The nest has the keyboard after start and after a click on it. Every key,
  modifier keys included, goes to the nest unchanged; Hyprland repeats keys
  itself.
- **Ctrl+Alt+G** (the escape chord, a physical key position) takes the
  keyboard back and moves it to the launcher entry: type a command and press
  Enter to run it in the nest. Escape in the entry, or a click on the nest,
  gives the keyboard back to the nest.
- Closing the window, or SIGTERM, SIGINT or SIGHUP, stops the nested Hyprland
  and every client started in it.

## Tests

```sh
./gates.sh
```

runs rustfmt, clippy with the workspace lints, the no-comments check, the
pure-core check, the dependency check (`nestland-host` never reaches GPUI or
wgpu), the zero-copy check and `cargo test --workspace`. The app's end-to-end
tests run the app as a client of a headless nested Hyprland and read its
window's pixels back from that session, so no window opens on your desktop.
On a machine without a GPU, skip them:

```sh
RUSTFLAGS="--cfg nestland_skip_hardware" cargo test --workspace
```

Benchmarks: `scripts/bench` for the host (see
[docs/performance.md](docs/performance.md)), and for the app
`cargo test --release -p nestland --test bench -- --ignored --test-threads=1 --nocapture`.

## Status and known limits

- Wayland only; tested on one Intel iGPU with Hyprland 0.56.2.
- After the nest's output is resized, nested Hyprland keeps its tiled windows
  at their old size until something re-tiles them (a new window, fullscreen).
- The nest's scale is fixed when it starts; moving the window to an output
  with another scale does not change it.
- The nest's cursor is shown only when the nested Hyprland sends one (over a
  client); over the bare background the app hides its own pointer only after
  the first cursor arrives.
- The launcher entry is a minimal line editor (no IME, no selection).

## Documentation

- [docs/architecture.md](docs/architecture.md): the crate boundaries and the
  host's invariants, forces and gates.
- [docs/app.md](docs/app.md): the app's invariants, forces, gates and trusted
  boundary.
- [docs/vendor-patches.md](docs/vendor-patches.md): the vendored crates and
  every patch.
- [docs/api.md](docs/api.md): the host crate's public API.
- [docs/performance.md](docs/performance.md): the benchmarks and results.
- [docs/operator-decisions.md](docs/operator-decisions.md): decisions the owner
  made, verbatim.

## License

GPL-3.0-or-later; see [LICENSE](LICENSE) and [NOTICE](NOTICE). The vendored
crates in `vendor/` keep their own licences: Apache-2.0 for the gpui-ce
crates, MIT OR Apache-2.0 for wgpu-hal.
