# Android performance measurements

Record the commit, APK build type, ABI, Android API level, device or AVD, screen
size, display refresh rate and whether playback or a network load was active.
Keep raw captures and the summary under `docs/android/evidence/`.

## Capture the Sonora layer

Open the device through T3 and use its `agent-device` command for all app launches
and gestures. Use SurfaceFlinger to find Sonora's GPUI `SurfaceView` and capture
its presentation history. Replace `layer` with the full name printed on the device.

```sh
adb shell dumpsys SurfaceFlinger --list | rg 'SurfaceView.*app\.sonora'
adb shell "dumpsys SurfaceFlinger --latency '$layer'" > latency.txt
python3 scripts/android-frame-stats.py latency.txt
```

If the layer disappears or Android gives it a new name, find it again. The script
uses the second column, the actual presentation time, and drops empty and pending
entries. It counts each timestamp once across overlapping captures. Capture only
one layer and one trial per invocation. SurfaceFlinger keeps a short ring buffer.
For a sustained run, capture during the run, often enough for consecutive dumps
to overlap at the display's refresh rate. Save each dump to a separate file.

## Cold start

Relaunch Sonora through `agent-device`. Use `adb logcat -v threadtime -v monotonic -v usec`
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
SurfaceFlinger counts buffers shown by the compositor. The count excludes a GPUI
tick that produced no buffer and provides no breakdown of layout or GPU work.
