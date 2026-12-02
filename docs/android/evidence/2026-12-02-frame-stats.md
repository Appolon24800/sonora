# Presentation intervals in the API 35 integration capture

This analysis uses the existing Sonora `bfb2dcbc` x86_64 debug capture from the
API 35 `sonora_core` emulator on the Ubuntu VM. The capture records presentation
timestamps for Sonora's GPUI `SurfaceView`. The screen contents, input and time
to the first GPUI frame are unknown.
[Raw integration capture](2026-12-02-integration/api35-native-surface.txt)

```sh
awk '/^SurfaceFlinger --latency/{capture=1; next} capture' \
  docs/android/evidence/2026-12-02-integration/api35-native-surface.txt > /tmp/sonora-api35-latency.txt
python3 scripts/android-frame-stats.py /tmp/sonora-api35-latency.txt
```

The saved history contains 127 presented frames over 6.18 seconds at 20.39 mean
FPS on a 60 Hz display. The median interval is 50.19 ms, the p95 interval is
67.37 ms, and the longest is 116.61 ms. This describes the saved history only.
Cold start, scrolling, fullscreen player animation and a minute at idle still
need separate captures. [Measurement instructions](../PERFORMANCE.md)
