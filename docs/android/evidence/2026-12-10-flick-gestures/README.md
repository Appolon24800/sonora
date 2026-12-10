# Flicks on the Galaxy S21

pc-appolon, 2026-12-10. Galaxy S21 (SM-G991U1, Android 15, 1080×2400 at 480 dpi), release ARM64
build of this change over `android-59f5d1df`, driven with `agent-device gesture pan`, which
injects a straight pan at about 60 samples a second, and with `input swipe`, about 120. No real
finger was used.

## What changed

- The overlaid sidebar settles the way a flick goes, whichever way the finger was going, and
  past halfway without one. A flick is a release faster than 250 px a second, read over the last
  100 ms of the drag, after at least 16 px of travel. Before, any drag released faster than half
  a pixel a millisecond on average set the sidebar open, so a quick swipe meant to close it
  brought it back.
- The slide keeps the speed the finger let go at, without passing its end.
- The song on the mini player takes the same rule, and its departure keeps the speed too.
- The Android host paces frames by the display's refresh interval, 8.33 ms here, which its vsync
  thread measures. It assumed 60 Hz, so a frame between 8 and 17 ms long waited for every other
  vsync.

## Checks

Pans over the open sidebar, which is 585 px wide. Speed is in logical px a second at the release.

| Pan | Speed | Still open at the release | Result |
| --- | --- | --- | --- |
| 600 px in 150 ms | 1308 left | 0% | Closed |
| 300 px in 80 ms | 1224 left | 46% | Closed |
| 200 px in 150 ms | 444 left | 65% | Closed |
| 200 px in 160 ms | 413 left | 64% | Closed |
| 120 px in 80 ms | 697 left | 79% | Closed |
| 100 px in 60 ms | 488 left | 83% | Closed |
| 60 px in 40 ms | 465 left | 88% | Closed |
| 300 px in 400 ms | 246 left | 49% | Closed, past halfway |
| 280 px in 400 ms | 236 left | 51% | Open, under the flick speed and short of halfway |
| 200 px in 600 ms | 108 left | 66% | Open |
| 150 px in 500 ms | 100 left | 74% | Open |

With the same script, `android-59f5d1df` left the sidebar open after the 600 px, 200 px and
120 px pans, and closed it after the 300 px pan in 400 ms.

| Pan on the mini player's song | Speed | Result |
| --- | --- | --- |
| 150 px left in 60 ms | 748 left | The next song came in and plays |
| 150 px right in 60 ms | 788 to 1116 right | The previous song came in and plays |
| 150 px left in 400 ms | 124 left | The song sprang back |

Logged frame by frame with temporary trace lines, now removed, the slide after the release drew
a frame every 6 to 9 ms. Let go at 64% open with a flick it was down to 10% after 145 ms and to
1% after 300 ms. Let go at 48% without one, it was down to 8% after 150 ms. Let go at 66% with
nowhere to go, it was back at 94% after 150 ms. It never passed its end.

## Frame times

Home dragged for 2.5 s with `input swipe`, so with touches at about 120 a second. A frame has
8.33 ms at 120 Hz.

| Build | Drawn a second | Median gap | 95th percentile | Worst | Frame time, median and 90th |
| --- | --- | --- | --- | --- | --- |
| `android-59f5d1df` | 96 | 8 ms | 17 ms | 49 ms | 7.9 and 10.1 ms |
| This change | 95 to 97 | 8 to 9 ms | 14 to 17 ms | 41 ms | 7.7 to 8.3 and 9.7 to 9.9 ms |

Dragged with `agent-device gesture pan` instead, the same page draws 55 to 63 frames a second on
both builds, because that tool injects 60 samples a second.

The player on one passage of one song, frames presented a second and their gaps:

| Window | `android-59f5d1df` | This change |
| --- | --- | --- |
| Artwork view | 60, median gap 17 ms, 95th 21 ms | 67, 16 ms, 20 ms |
| Lyrics view | 68, 13 ms, 23 ms | 85, 11 ms, 18 ms |
| Opening | 58, 16 ms, 22 ms | 62, 13 ms, 21 ms |
| Closing | 19 | 21 |

The GPU work a frame did not change. The vsync thread read 8.33 ms between consecutive vsyncs,
with one reading at 8.38 ms.

## Faults found on the way

- The 55 frames a second under a finger reported for Home on 2026-12-10 came from the tool, not
  from the app or the host's pacing.
- Right after an APK is installed and the app relaunched, the phone hands input over seconds late
  and drops samples. The checks here start 12 s after a relaunch.
- The player, open and left alone, turns the screen off after about 10 s, by its own setting.

## Not verified

- A real finger. Every gesture here is a straight pan at a steady speed. The touch recognizer
  locks a drag to one axis from its first 8 px, so a swipe that starts slightly across may still
  scroll the page instead of opening the sidebar.
- The Pixel 10a, and the pacing change on a 60 Hz or 90 Hz display or one that changes its rate
  during a gesture. It was measured at 120 Hz only.
