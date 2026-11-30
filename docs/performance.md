# Performance

## The instrument

`examples/bench` starts a session (1280x720 unless `--size`), launches foot,
presents every frame as soon as it arrives and releases the previous one,
and prints one JSON line:

| Field | Meaning |
|---|---|
| `fps` | frames delivered per second while measuring |
| `host_cpu_us_per_frame` | CPU time of the `nestland-host` thread (from `schedstat`) per frame |
| `commit_to_ready_us` | Hyprland's commit to the frame event: the wait on the buffer's fence plus host work |
| `ready_to_consumer_us` | frame event sent to the consumer receiving it |
| `present_to_commit_us` | `presented()` to Hyprland's next commit |
| `input_to_commit_us` | key press sent to foot's echo arriving as a commit (`--mode input`) |
| `startup_ms` | `Session::start` to `Running` |

`--mode throughput` makes foot print as fast as it can; `--mode input` types
a key every 100 ms into `cat`. `--modifier HEX` picks the offered modifier.
`scripts/bench N ARGS` runs it N times and prints the medians.

## Results (2026-11-30, Intel iGPU, Hyprland 0.56.2, release build)

1280x720, throughput, two runs each:

| Modifier | fps | commit to ready p50 | host CPU per frame |
|---|---|---|---|
| LINEAR | 89-94 | 11.0-11.9 ms | 66 us |
| X-tiled | 98-100 | 10.5 ms | 66 us |
| Y-tiled | 98-102 | 10.4-10.5 ms | 66-67 us |
| Y-tiled CCS | 98-100 | 10.4-10.5 ms | 66 us |

Input mode, LINEAR: key to commit p50 1.1 ms; ready to consumer p50 5 us;
start-up 460-500 ms.

## Where the time goes

The weakest part is the fence wait: about 11 ms of each ~11 ms frame is
Hyprland's GPU work, which the host must wait for before the app may sample.
Evidence: with the fence wait disabled (an experiment, not committed),
`commit_to_ready` fell to 11 us but `present_to_commit` rose from 0.3 ms to
9 ms, because Hyprland itself then waited for its GPU before the next frame;
fps rose to 127 while frames were handed over unfinished. The host's own
cost is about 66 us of CPU and 5 us of delivery per frame.

## Hill-climbing log

| Move | Result | Kept |
|---|---|---|
| Offer tiled modifiers instead of LINEAR | about +8 % fps, -1 ms fence wait | recommendation for the app's allow-list |
| Disable Hyprland blur and shadow | no change | no |
| Skip the fence wait | +38 % fps, unfinished frames | no: correctness first |
| Profile the host thread with perf | perf_event_open was denied in the sandbox the numbers were taken in | not done |

## The app (`crates/nestland`)

`NESTLAND_STATS=1` makes the app print, every two seconds, `fps` (nest frames
it painted per second), `ready_to_painted` (the host's frame-ready event to
the start of the GPUI frame after the one that showed the buffer) and the
host's `commit_to_ready`. The ignored test `crates/nestland/tests/bench.rs`
runs the release app in a headless outer nest (1280x800, LINEAR, the test
presents every outer frame at once), with foot printing `date +%N` in a loop
in the nest, offering one modifier at a time; `outer_fps` is the outer nest's
frame rate over 8 s after a 3 s warm-up.

```sh
cargo test --release -p nestland --test bench -- --ignored --test-threads=1 --nocapture
```

Results (2026-11-30, Intel iGPU, Hyprland 0.56.2, release build, two runs
after a warm-up run; per-window fps is the range of the four 2-second
windows):

| Modifier | outer_fps | app fps | ready_to_painted p50 | commit_to_ready p50 |
|---|---|---|---|---|
| LINEAR | 38.5, 42.5 | 35.8-43.8 | 15.6-17.5 ms | 3.0-7.6 ms |
| X-tiled | 37.7, 40.2 | 36.8-42.7 | 16.5-17.6 ms | 2.6-5.8 ms |
| Y-tiled | 36.2, 39.6 | 32.0-43.3 | 16.5-19.3 ms | 2.4-7.1 ms |
| Y-tiled CCS | 41.1, 38.2 | 34.8-44.0 | 17.0-18.2 ms | 2.3-5.9 ms |

In this rig the modifier makes no difference larger than the run-to-run
spread: the frame rate is bound by the chain of two nested compositors (each
nest frame waits for an outer frame, about 16-17 ms of `ready_to_painted`),
not by sampling or rendering the nest's buffers. Whether compression helps on
the real desktop is not measured: the owner's live session was not used for
benchmarks. The host's headless benchmark above (no app, no outer nest) is the
measurement where the modifier shows (tiled about 8 % above LINEAR, CCS equal
to Y-tiled).

A first attempt used a client that switched its background colour in a loop;
it rendered under 8 frames a second even alone in the outer nest, so it
measured the client and was replaced.
