# Android performance measurements

Record the commit, APK build type, ABI, Android API level, device or AVD, screen
size, display refresh rate and whether playback or a network load was active.
Keep raw captures and the summary under `docs/android/evidence/`.

## Physical phone baseline

The target is 120 Hz during scrolling and player animations on a phone that
supports it. At that rate, the display presents every 8.33 ms. Use a physical
ARM64 phone with its GPU and confirm that Android stays at 120 Hz during the
interaction. A software-rendered emulator can check the capture procedure,
input and app behavior. Its timings cannot establish the phone's frame rate.

Build the benchmark APK and install it on the phone:

```sh
python3 scripts/android.py build --benchmark --target aarch64-linux-android
adb -s "$device" install -r android/app/build/outputs/apk/benchmark/app-benchmark.apk
```

The benchmark APK uses the Rust release profile and allows shell profiling on
the phone. Its package is `app.sonora.benchmark`, with its own data and sign-ins.
To record GPUI's per-frame timings, start a fresh app process with the launch
extra `--ez frame_stats true`. The app appends timings to `frame_stats.txt` in
its external files directory. Remove the old capture before a new run.
The last column, `damage_pct`, is the share of the frame the renderer drew again: 100 for a
frame drawn whole and 0 for one it copied from the frame before. GPUI keeps the last frame and
redraws only what changed; `GPUI_DAMAGE=0` turns that off. On the desktop,
`GPUI_DAMAGE_VERIFY=1` draws every partial frame a second time whole and logs any pixel that
differs, at the cost of waiting on the GPU twice a frame.
Use the local fixture for comparable runs across phones. Start
`python3 scripts/android-testserver.py --albums 128` on the build host for a
512-track library. Run `adb -s "$device" reverse tcp:4567 tcp:4567` and sign in to
`http://127.0.0.1:4567` in Sonora Benchmark with the fixture's test account.
Substitute `app.sonora.benchmark` for `app.sonora` in the layer and log filters below.

On each phone, record the model, Android version, active display mode,
resolution, battery saver setting and thermal state. Capture one run on first
use, then repeat each gesture at least five times with artwork and shaders
already loaded. Cover a long Songs list, an artwork-heavy Home page, and the
fullscreen player's opening and closing animations, with playback paused and
playing. Keep cold start and idle as separate measurements.

The Galaxy S21 benchmark kit in `~/android-port/bench` runs the same gestures
against the installed ARM64 release build and its saved library. From that
directory, run `./run.sh NAME 4`, then `python3 compare.py final1 NAME` to
compare with the capture before the fullscreen effects changed. The aggregate
drops round 1 as warm-up. Each run directory also holds the raw frame timings
and SurfaceFlinger captures. For a fullscreen-only comparison, run
`./run.sh NAME 4 fullscreen` for each APK and compare those two captures.

Use the GPUI SurfaceView presentation timestamps below for the 120 Hz check.
Save a Perfetto system trace alongside them to investigate stalls. On Android 12
and later, FrameTimeline provides compositor context, with limited coverage for
Sonora's SurfaceView. Start the capture, then repeat one interaction during the
capture window. [Perfetto FrameTimeline documentation](https://perfetto.dev/docs/data-sources/frametimeline)

```sh
adb -s "$device" shell perfetto --txt -c - \
  -o /data/misc/perfetto-traces/sonora-scroll.perfetto-trace <<'EOF'
buffers: { size_kb: 8192 fill_policy: RING_BUFFER }
data_sources {
  config {
    name: "linux.ftrace"
    ftrace_config {
      ftrace_events: "sched/sched_switch"
      atrace_categories: "gfx"
      atrace_categories: "view"
    }
  }
}
data_sources: { config { name: "android.surfaceflinger.frametimeline" } }
duration_ms: 15000
EOF
adb -s "$device" pull /data/misc/perfetto-traces/sonora-scroll.perfetto-trace .
```

Record the actual display interval, the share of intervals longer than 1.5
refresh periods, p50, p95 and p99 frame intervals, and the longest stall for each
interaction. At a fixed 120 Hz, check that at least 95 percent of frames arrive
on consecutive refreshes. Investigate any repeated two-refresh gaps or visible
stalls against the trace. Record runs that change display modes separately and
compare each interval with its active refresh rate.

## Capture the Sonora layer

Open the device through T3 and use its `agent-device` command for all app launches
and gestures. Use SurfaceFlinger to find Sonora's GPUI `SurfaceView` and capture
its presentation history. Set `device` to the phone or emulator's ADB serial and
`layer` to the full name printed on the device.

```sh
adb -s "$device" shell dumpsys SurfaceFlinger --list | rg 'SurfaceView.*app\.sonora'
adb -s "$device" shell "dumpsys SurfaceFlinger --latency '$layer'" > latency.txt
python3 scripts/android-frame-stats.py latency.txt
```

If the layer disappears or Android gives it a new name, find it again. The script
uses the second column, the actual presentation time, and drops empty and pending
entries. It counts each timestamp once across overlapping captures. Capture only
one layer and one trial per invocation. SurfaceFlinger keeps a short ring buffer.
For a sustained run, capture during the run, often enough for consecutive dumps
to overlap at the display's refresh rate. Save each dump to a separate file.

## Cold start

Relaunch Sonora through `agent-device`. Use
`adb -s "$device" logcat -v threadtime -v monotonic -v usec`
to confirm that Android started a new `app.sonora` process. Save the process start
line, its preceding `ActivityTaskManager` launch request and the first `--latency`
dump from the new `SurfaceView`. Convert the launch request timestamp to
nanoseconds and pass it as `--start-ns`.
Compare time to the first presented frame to the one-second target. Record the
`Displayed` metric separately, since it can refer to Android's startup window. If
the first dump arrived late enough to overwrite the earliest frame, repeat the
trial. Run at least five launches with each APK and report each value and the median.

## Scrolling, animation and idle

- **Scrolling.** Open a long Sonora list, wait for the rows to load, and scroll it
  through the device tool. Capture each gesture window with its direction, duration
  and start position. Report the presented frames, mean FPS and p95 frame interval.
  A finger is only as fast as the touches it gets: `agent-device gesture pan`
  injects about 60 samples a second and holds what a drag draws to 60 frames a
  second, so measure a drag with `adb shell input swipe`, which gave about 120 a
  second on the Galaxy S21. Start measuring 12 s or more after a relaunch, because
  right after an install the phone hands input over late.
- **Player animation.** Open and close the fullscreen player. Save each transition
  as its own sample. Record the screen and playback state before the gesture and
  report the same frame metrics.
- **Idle.** Pause playback and wait until the UI and network have settled. Save
  the layer's history before and after a minute with no input. Pass the last
  timestamp from the first dump plus one as `--start-ns` when counting later
  frames. Check that the layer stayed attached. If the ring rolled over, use
  overlapping captures for the minute to get the full count.

For the active runs, use `--start-ns` and `--end-ns` to trim captures to the gesture
or transition when those bounds are available on Android's monotonic clock.
`/proc/uptime` includes time spent asleep and can differ from presentation
timestamps on a phone. To exclude older frames, take a dump immediately before
the interaction and use its last presented timestamp plus one as `--start-ns`.
SurfaceFlinger counts buffers shown by the compositor. The count excludes a GPUI
tick that produced no buffer and provides no breakdown of layout or GPU work.

## GPU time and the phone's clock

A `G` line in the frame statistics is the GPU's time on one frame, from a timestamp
before its first command to one after its last. The GPU changes clock with the load.
The Galaxy S21 runs at 840 MHz for a moment after a touch and at 443 MHz while a view
keeps animating. Record the clock next to the capture and compare runs as the work they
come to at the top clock, `ms × MHz / 840`:

```sh
adb -s "$device" shell 'while true; do echo "$(date +%s%3N) $(cat /sys/class/kgsl/kgsl-3d0/devfreq/cur_freq)"; sleep 0.1; done' > gpufreq.txt
```

A frame is shown on the next refresh only if the CPU and the GPU hand it over within one
refresh. The CPU prepares the frame first, about 4 ms in the player, and the GPU starts
when the app submits it. At 120 Hz that leaves the GPU about 4 ms at the held clock. A
view that takes longer lands on every other refresh, at 60 Hz.

To find what a frame spends its GPU time on, draw the same window with one primitive
left out and compare, or write a timestamp at the start of each render pass. On Adreno a
timestamp inside a pass makes the GPU flush, so a run with them is slower than the run it
measures and its pass times are an upper bound. Check a renderer change that should keep
the picture against the build before it on a paused screen, where nothing else moves.
[Method and results](evidence/2026-12-10-player-gpu-time/README.md)
