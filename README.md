# nestland

nestland runs a live, nested [Hyprland](https://hyprland.org) session as one
element of a [GPUI](https://github.com/zed-industries/zed) window on Wayland.
Hyprland draws into dma-bufs; nestland hands them to the app without copying a
pixel, and forwards the app's keyboard and pointer input back into the nest.

## Status

Only the host crate exists so far: `crates/nestland-host` runs the nested
session headlessly and is tested end to end. The GPUI app (`crates/nestland`)
comes next.

## Requirements

- Linux with Wayland, Hyprland 0.56 (tested with 0.56.2) on `PATH`.
- A GPU whose render node supports dma-buf export (tested on an Intel iGPU).
- For the tests: `foot` (the test client), `hyprctl`, `unshare` from
  util-linux with unprivileged user namespaces, and `catatonit`.
- A Rust toolchain with edition 2024 and let-chains (1.88 or later); only a
  nightly toolchain has been tried.

## Running the tests

```sh
./gates.sh
```

runs `cargo fmt --check`, `cargo clippy` with the workspace lints, the
no-comments check, the pure-core check and `cargo test --workspace`.

Every test binary runs through `scripts/guarded-run` (set as the Cargo
runner in `.cargo/config.toml`). It hides the DRM nodes of every GPU except
the one named by `NESTLAND_RENDER_NODE` (default `/dev/dri/renderD128`)
before anything can open them; see [docs/architecture.md](docs/architecture.md).

Most tests start a real nested Hyprland and need a GPU. On a machine without
one (CI), skip them:

```sh
RUSTFLAGS="--cfg nestland_skip_hardware" cargo test --workspace
```

## Measuring performance

```sh
scripts/bench 3 --mode throughput --seconds 5
scripts/bench 3 --mode input --seconds 5
```

prints medians of three runs; [docs/performance.md](docs/performance.md) says
what each number means and records the measurements so far.

## Documentation

- [docs/architecture.md](docs/architecture.md): the crate boundaries, the
  invariants, the force behind each and the gate that enforces it.
- [docs/api.md](docs/api.md): the host crate's public API.
- [docs/performance.md](docs/performance.md): the benchmark and its results.
- [docs/operator-decisions.md](docs/operator-decisions.md): decisions the owner
  made, verbatim.

## License

GPL-3.0-or-later; see [LICENSE](LICENSE) and [NOTICE](NOTICE).
