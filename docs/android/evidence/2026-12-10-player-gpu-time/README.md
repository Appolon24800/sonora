# The player's GPU time on the Galaxy S21

pc-appolon, 2026-12-10. Galaxy S21 (SM-G991U1, Android 15, Snapdragon 888, Adreno 660, 1080×2400
at 480 dpi), release ARM64 build of this change with gpui `perf/frame-reuse` at `b989394`,
installed over `android-f36a4991`, driven with `agent-device`, frame statistics from a launch with
`--ez frame_stats true`. Playback was on, the screen showed 120 Hz for the whole run, and nobody
touched the phone during a window.

## What changed

The player drew the same picture for about three to six times the GPU work it needs. On this GPU a
fragment shader pays for every record it reads back from the instance buffer in every pixel, and
the renderer did that for each layer it composited, each backdrop and each blur pass. The changes
are in the `wgpu` renderer and keep every pixel:

- A composite, a backdrop, a blur pass, a shadow, a rounded quad and a rounded sprite read their
  record once per vertex. The vertex shader hands the fragment shader what it needs as varyings.
- Each layer composite runs the fragment shader for its own case: a copy, a scale or a
  translation, a fade or rounded clip, or a blur finished on the way in.
- A blur's tap weights are worked out per vertex, and a pixel away from the frame's edge samples
  its taps in pairs. A pyramid pass skips its edge accounting away from the edge.
- A layer that does not blur is kept between frames when the frame itself holds it and what it
  drew is unchanged. The ambient field steps at 10 Hz, so it is drawn on one frame in twelve.
- The visualizer's box stands only as tall as its wave, so the blur behind the wave, its
  composite and its curves cover fewer pixels. A quiet passage leaves most of the band undrawn.

## GPU time

GPU time per frame while playing, as the work it comes to at the GPU's top clock (840 MHz), so
runs at different clocks compare. The phone drops its GPU to 443 MHz a moment after the last
touch and holds it there while a view animates.

| Window | Before | After |
| --- | --- | --- |
| Lyrics, steady and scrolling | 9 to 11 ms | 1.9 to 2.5 ms |
| Artwork with the visualizer, loud passage | 13 to 17 ms | 4.1 to 4.2 ms |
| Artwork with the visualizer, quiet passage | 13 to 17 ms | 1.9 ms |
| Player opening | 14.7 ms | 3.9 to 4.9 ms |
| Player closing | 16.3 to 17.6 ms | 5.6 to 6.5 ms |

Frame rates at the 443 MHz the phone holds without a touch, three runs of the release build:

| Window | Before | After |
| --- | --- | --- |
| Lyrics | 81 to 101 per second | 84 to 119 per second, median gap 8 to 9 ms |
| Artwork, quiet passage | about 62 per second | 120 per second |
| Artwork, loud passage | about 62 per second | 61 to 64 per second, GPU 8.0 to 8.7 ms |
| Player opening | about 50 per second | 49 to 59 per second |
| Player closing | about 18 per second | 20 to 22 per second |

The before figures come from the same windows on `android-f36a4991`, which ran its artwork and
lyrics windows at 840 MHz after a touch.

The lyrics figures are the least steady. Two runs of three held 119 and 104 per second with the
GPU at 3.7 ms. The third caught the lines moving to the next verse, where every blurred line is
drawn and blurred again and the GPU takes up to 13 ms on a frame, and held 84 per second.

## Checks

| Check | Result |
| --- | --- |
| Player paused with its controls up, then asleep, lyrics paused, against `android-f36a4991` | No pixel differs by more than 8 levels of 255. The field behind the player drifts about 10 levels a second, which is the whole difference. [Before](player-before.jpg), [after](player-after.jpg), [lyrics](lyrics-after.jpg) |
| Home, paused, against `android-f36a4991` | Identical outside Quick picks, which picks its songs again on each launch. |
| gpui `gpui_wgpu` tests on the desktop, 52 | Pass, among them the test that draws frames whole and damaged and compares them. |
| Sonora `ui` and `views` tests, workspace clippy and fmt | Pass. |
| Desktop release build of Sonora with the new pin, on an AMD GPU in an isolated profile | Home, the player and its lyrics render with the two-song fixture playing muted, and the log has no GPU error. [Home](desktop-home.jpg), [player and lyrics](desktop-player.jpg) |

## What the remaining time is

Attribution comes from switching one primitive off at a time and from a timestamp at each render
pass. On this GPU a timestamp inside a pass makes it flush, so pass times are an upper bound.

- The artwork view, loud: the blur behind the wave's line takes a pass over the whole wave and a
  composite that finishes it, about a quarter. The veil's backdrop blur takes a fifth, the
  pill's one under a tenth. Each of the three breaks the main pass, which stores and reloads the
  frame.
- Closing: the page behind the player comes back with its cards, and both shells move. Quads with
  a pattern or a border still read their record per pixel, over a tenth of the GPU time, and
  the CPU spends 7.5 ms on a frame against 4 ms in the artwork view.
- A frame has to be queued within one 8.33 ms refresh to be shown on the next one. SurfaceFlinger
  on this phone wakes 0.1 ms before the refresh and takes what is queued by then. The CPU works on
  the frame first, 4 ms in the artwork view, and the GPU starts when the CPU hands it over. The
  quiet artwork view spends 8.2 ms that way and holds 120 Hz. The loud one spends 12.6 ms and
  lands on every other refresh.

## Not verified

- The Pixel 10a, which was not attached.
- The visualizer and the open and close transitions against the old build pixel for pixel. They
  move with the music, and paused they are not on screen, so they were looked at in screenshots
  and not compared. The wave's curve, its blur and its glow are computed as before at any box
  height.
- The desktop player against the old build pixel for pixel. Only the phone was compared that way.

## Faults found on the way

- The blur vertex shader read the size of its texture. The clear pass runs through that shader
  without a texture bound, so its pipeline failed validation and every frame that cleared its
  damage was dropped. The vertex shader no longer reads a texture; gpui `575b28b`.
