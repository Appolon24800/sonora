# Touch navigation on the Galaxy S21

pc-appolon, 2026-12-10. Galaxy S21 (SM-G991U1, Android 15, 1080×2400 at 480 dpi), release ARM64
build of this change installed over `android-dbafc61f`, driven with `agent-device`. The user's
Pixel 10a was not attached.

## What changed

- A touch layout has no title bar. The sidebar opens from a drag towards the right over a page,
  the system goes back, and account and settings sit in the sidebar's new category.
- A page's tools (filter, sort, search) stand in a strip of their own at the top right, under the
  cutout. A page without tools starts clear of the cutout alone.
- The overlaid sidebar slides in and out on a spring, follows a finger that drags it, and settles
  open past halfway or on a flick. A drag towards the left over the open sidebar pushes it back.
- The phone's mini player has its cover, its song and play. A tap on the song, or a drag up,
  opens the player. A drag sideways carries the song with a round mark that says which way it is
  going. Letting go past 30% of the song's room, or with a flick, sends the song off that side.
  The song changes once it has left, and the next or the previous one comes in from the other
  side.
- The player's elapsed clock starts where the title above it starts.

## Checks

| Gesture | Result |
| --- | --- |
| Drag right over Home | The drawer follows the finger, the page gives way and the scrim fades in. It settles open. [Drawer](drawer.jpg) |
| Drag left over the open drawer | It slides back closed. |
| Tap outside, system back | Closed with the slide. |
| Tap the song, tap the cover, drag up | The player opens with its cover flight. System back returns to the page. [Player](player.jpg) |
| Drag left on the mini player | The song leaves left under the skip-forward mark. The next song comes in from the right and plays. [Frames](swipe-to-next.jpg) |
| Drag right on the mini player | The song leaves right under the skip-back mark, and the previous song comes in from the left. |
| Songs, Albums, an album page | Their tools stand at the top right. [Tools](tools.jpg) Home has none, also after going back from the album. |
| Landscape | No title bar, tools at the top right, and the bar keeps its wide layout. |
| Desktop, release build in an isolated profile on a virtual display | The title bar stays. The category lists Guest mode, Offline, Manage accounts and Settings, with the active account lit. Narrowed to 700 px the sidebar becomes an overlay, as before. |

## Frame times

Frame statistics of the release build, each window around one whole gesture. At 120 Hz a frame
has 8.33 ms, and late means a gap past 12.5 ms.

| Window | Median gap | 95th percentile | Worst | Late frames | GPU median |
| --- | --- | --- | --- | --- | --- |
| Home scrolled by a finger, for comparison | 8 ms | 17 ms | 31 ms | 15 of 87 | 7.3 ms |
| Drawer dragged open | 9 ms | 28 ms | 117 ms | 15 of 58 | 7.0 ms |
| Drawer closed by a tap | 8 ms | 12 ms | 20 ms | 3 of 46 | 7.2 ms |
| Swipe to the next song | 8 ms | 12 ms | 41 ms | 6 of 162 | 4.1 ms |
| Swipe to the previous song | 8 ms | 11 ms | 22 ms | 6 of 115 | 4.2 ms |

What the slow frames are:

- The drawer's first frame costs about 40 ms of paint, the first time a process draws its icons.
- A finger dragging the drawer lays the page out again on every move, because the page gives
  way. That is about 14 ms of CPU a frame, the same as a finger scrolling Home. The GPU stays
  inside the budget.
- Changing the song repaints every view for about 30 ms. It runs once the old song has left,
  where nothing moves.

Two things are short of 120 fps on this phone: the drawer under a finger, and opening and closing
the player, which ran at about 52 and 18 frames a second. The player's own rendering sets that
pace, as it did before this change.

## Faults found on the way

- The first scroll event of a drag carries the distance the finger has already travelled.
  Dropping it left the drawer short of the finger.
- Checking each event against the page's box lost the release once the page had slid past the
  finger. The check now uses the box where the page rests.
- The bar's own scroll listener lost the release while its content moved under the finger. Both
  the drawer and the mini player now listen at the window, over boxes that stand still.

## Not verified

- The Pixel 10a, and Android versions past 15.
- The sidebar's rail on a desktop window, where the category is one menu and a settings icon.
- The wide mini player in landscape keeps its next and fullscreen buttons and has no swipe.
