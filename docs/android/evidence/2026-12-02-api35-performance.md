# Performance of the Sonora debug build on the API 35 emulator

Ubuntu VM, 2026-12-02 08:10 to 08:45 CET. AVD `sonora_core` (Google APIs x86_64, API 35,
1080 × 2400, 60 Hz), emulator 37.2.12 with `-gpu auto`: Vulkan through lavapipe, so every pixel
is drawn on the CPU. Sonora is the x86_64 **debug** build of `5eb0bcc9` plus this session's
changes, gpui-mobile `7960682`, `a11y` off, signed in to the fixture. These numbers describe
pacing of a debug build under software rendering. They say nothing about GPU cost on a device.

Method as in [PERFORMANCE.md](../../PERFORMANCE.md): `dumpsys SurfaceFlinger --latency` on the
layer `SurfaceView[app.sonora/app.sonora.host.SonoraActivity](BLAST)#N`, dumped every 0.3 s
during each run so consecutive dumps overlap, summarised with `scripts/android-frame-stats.py`
and trimmed to the gesture window with `--start-ns` and `--end-ns` taken from `/proc/uptime`
on the device. The device tool (`agent-device`) issued every gesture. Raw captures are in
`/tmp/opencode/sonora/frames/` on the VM and are not kept here.

## Cold start to the first GPUI buffer

Five launches of `agent-device open app.sonora --relaunch`, which starts a new process each
time. The launch request is the `ActivityTaskManager: START` line, the process start the
`Start proc` line, and the first buffer the earliest present time in the first `--latency`
dump of the new layer that holds one.

| Trial | Launch → process | Android `Displayed` | Launch → first GPUI buffer | Process → first GPUI buffer |
| --- | --- | --- | --- | --- |
| 1 | 19 ms | 788 ms | 1745 ms | 1727 ms |
| 2 | | 826 ms | 1860 ms | 1831 ms |
| 3 | | 802 ms | 1817 ms | 1799 ms |
| 4 | | 754 ms | 1803 ms | 1784 ms |
| 5 | | 827 ms | 2786 ms | 2760 ms |

Median launch → first GPUI buffer: **1817 ms**. Inside trial 1, measured from the process
start: the Activity's first frame at 765 ms, `libsonora.so` (265 MB with debug info) loaded by
310 ms, the first Rust log line at 939 ms, the wgpu adapter and device ready at 1089 ms, and
the first buffer at 1727 ms. The 640 ms between the device and the first buffer cover the first
shaders and the first layout of the Home page.

## Scrolling and the fullscreen player

| Run | Window | Presented frames | First frame after the input | Mean FPS | Median interval | p95 interval | Longest |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Songs, two flings of 1400 px | 7.1 s | 66 | 478 ms | 11.7 | 52.4 ms | 85.0 ms | 1870 ms |
| Home, two flings of 1400 px | 7.2 s | 108 | 258 ms | 17.6 | 50.1 ms | 67.5 ms | 616 ms |
| Fullscreen player opening | 4.75 s | 49 | 269 ms | 10.8 | 96.9 ms | 105.6 ms | 424 ms |
| Fullscreen player closing | 4.8 s | 14 | 77 ms | 13.2 | 70.6 ms | 121.7 ms | 122 ms |

The 478 ms before the first frame of the Songs fling includes the `agent-device gesture`
dispatch; the Home run shows 258 ms for the same call. During a fling the build presents about
every 50 ms (20 FPS), with p95 at 68 ms on Home and 85 ms on the 512-row table.

## Idle

| State | Window | Presented frames |
| --- | --- | --- |
| Home, playback paused, no input | 67 s | **0** |
| Home, playback playing, no input | 31 s | 61 (one every 500 ms) |

The layer stayed attached for both runs (layer `#465`).

## What to improve

- The first frame waits 640 ms on the first shaders and layout after the device exists; a
  release build with a smaller library and compiled shaders is the first thing to measure on a
  device.
- The playing idle tick redraws the whole window twice a second for the progress bar; on a
  device with a 60 Hz panel that is cheap, and the count should stay at 2 per second.
- Every measurement here needs a repeat on the ARM64 build and on a device with a GPU.
