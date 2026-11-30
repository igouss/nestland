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
