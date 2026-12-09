# Edge-to-edge bars on the Galaxy S21

pc-appolon, night of 2026-12-09. Galaxy S21 (SM-G991U1, Android 15, 1080×2400 at 480 dpi, a
60×80 px punch-hole at the top centre), release ARM64 build of this change installed over
`ab650d50`, driven with `agent-device`. The user's Pixel 10a was not attached to any machine.
Its screenshot shows the same two bands, 151 px at the top and about 63 px at the bottom.

## What was wrong

The Activity hides the status bar and lays the window out edge to edge, and the surface covered
the whole display. `views::Root` then padded everything by the safe-area insets, so a band of
page colour as tall as the cutout (80 px) stood above the title bar, and one as tall as the
gesture bar (72 px) lay under the player bar. [Before](before-portrait-home.jpg).

## The change

The root now pads for the keyboard alone. The title bar's ground runs into the cutout's room at
the top and at a side, the player bar's runs over the gesture bar's and under a side cutout, and
each keeps its controls clear with its own padding. The workspace row, the fullscreen page, the
toasts and the two invite questions keep clear of a side cutout themselves.

## Checks

The numbers are pixel rows and columns read from screenshots three pixels in from an edge.

| Screen | Result |
| --- | --- |
| Home, portrait | Title bar ground from y=0 to 187, its border at 188, player bar from 2208 to 2399. Before: page colour from 0 to 79 and ground from 80. The page keeps its size. [After](after-portrait-home.jpg) |
| Settings, portrait | The same bands. With the search field focused and the keyboard open, the bar's ground ends where the keyboard begins. [Settings](after-portrait-settings.jpg) |
| Drawer, account menu | The drawer covers the title bar's band and its rows start below it. The menu opens under the account button as before. |
| Songs, Albums, an album page | Rows and covers scroll under the bar across its whole width. |
| Cover viewer | Its backdrop dims the whole window, title bar band included. |
| Fullscreen player | Unchanged: the ambient field reaches every edge and the controls stand where they did. The fullscreen button keeps its pixel when the player closes. [Fullscreen](after-portrait-fullscreen.jpg) |
| Landscape, cutout at the left | Title bar ground from x=0 with its first icon pixel at x=139 of 2400, player bar along the whole foot, the page inset by 80 px at the left. The fullscreen player keeps its controls clear of both. [Landscape](after-landscape-home.jpg) |
| Opening and closing the player | 78 recorded frames. In the first frame of the opening the departing workspace covers the title bar's whole ground. No black band. |

A first draft padded the departing workspace down to the title bar's controls, which left the
band above it black for two frames while the ambient faded in. The recording showed it. The
final code hands `parting` the title bar's full height instead.

One slip while driving: a long-press opened no menu, so the `back` that followed moved Sonora to
the background and five taps landed on the launcher and in Resonus, the test app from the
benchmark. They hit empty areas of its queue screen, which reads the same before and after.

## Not verified

- The Pixel 10a itself, and any Android version past 15.
- The sign-in screen, which now pads its card by the insets.
- Three-button navigation, where the bar's ground runs under the buttons.
- A floating island player bar beside a cutout. Touch layouts never float the bar and a desktop
  window reports no insets, so no device reaches that combination.
