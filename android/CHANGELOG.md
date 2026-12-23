# Android changelog

What the Android app adds or changes on top of upstream. Upstream's own changes are in
[CHANGELOG.md](../CHANGELOG.md), which stays as upstream wrote it so that merges stay simple.

## Added

- Home adds shelves of your artists, albums and playlists on every service.
- Preview the page Android's back gesture leads to before you let go.
- Choose a background image for the app in Appearance on Android.
- Choose a music folder in your Android device's internal storage.
- Remove a song from the queue through its menu on phones.
- Open the sidebar from Home, Search and Settings on Android.
- See the clock and battery at the top of Android pages.
- Pull past the top to refresh Android music pages.
- Share a link to a song, album or playlist from its Android menu.
- Save playlists, radio stations and equalizer profiles as files on Android.
- Open songs and music links that other Android apps share.
- Swipe through Android carousels without buttons or scrollbars.
- Hold an Android text field to copy or paste.
- On Android, pull the artwork down to close the player.
- Sonora uses its own Android launcher icon and adapts to themed icons.
- Add the Sonora home-screen widget to see the current track and control playback.
- Resume the last track from the Android home-screen widget without opening Sonora.

## Changed

- Home opens with the albums you played lately and new releases.
- The Android app is based on Sonora 0.55.1.
- Album, artist and playlist headers fold into a compact one as you scroll.
- Settings scroll behind their blurred header, as on a computer.
- The Android widget fades between covers and titles when the track changes.
- The phone Search field fills its row, without a Search button.
- The Android keyboard shows a Search key in Search.
- Touch menus use full-size rows.
- Phone Settings name every streaming service row in full.
- The phone drawer marks the active account with a check.
- Menus on phones open submenus with a tap.
- Keep Android content inside the display's rounded corners.
- Keep Android controls clear of the camera cutout.
- Preserve Android gesture navigation and its system gesture area.
- Pulling to refresh on Android brings down a disk, as in Chrome.
- The Android mini player is lower and reaches the bottom edge.
- Android lyrics no longer show the floating return arrow.
- Long titles wrap in both Android players.
- The phone player slides open and closed.
- Home shows your last feed at once while Sonora starts.
- The resizable Android widget shows album art behind playback controls.
- Android uses more space around the camera on library pages.
- Android settings hide keyboard shortcuts.
- Android sleep presets show the remaining time.
- Switch between four portrait player layouts on Android.
- Open downloaded songs from Android Settings.
- Android downloads start before account restore finishes.
- Scrolling through songs and search results takes less work on each frame.
- Android Home fills the screen without top or bottom dividers.
- Lyrics open more smoothly on Android.
- On Android, adjust volume with the phone's buttons.
- Android hides the system status bar.
- On Android, pages have no title bar. A drag towards the right over a page opens the sidebar, which slides under the finger, and a page's tools sit at the top right.
- On Android, tap the song on the mini player or drag it up to open the player, and drag it left or right to change song.
- Sonora redraws only the part of the window that changed, so lyrics, playback and menus use less power.
- The Android player draws in about a third of the GPU time, so its lyrics view reaches 120 Hz on a Galaxy S21.
- On Android, the sidebar and the song on the mini player keep the speed of the finger that lets go of them.
- On Android, views whose frames ran a little past one refresh, such as lyrics while lines move, draw faster instead of waiting for every other refresh.
- On Android, the player opens and closes more smoothly, without drawing the page behind it and its blurred lyrics again on every frame of the move.
- On Android, Home and the lists under a finger keep up with the display more often, and the player opens again after a pause without a hesitation.

## Fixed

- Android pages follow your finger evenly instead of in uneven steps.
- Android lists no longer jump when you start to scroll.
- Android animations follow the display refresh rate.
- Enlarged covers on phones dim the whole screen and show their buttons.
- Long shelf titles end in an ellipsis instead of running off the page.
- Wired headset and keyboard media keys work while Sonora is on screen.
- The Android keyboard closes when a search runs.
- Android draws styled letters, symbols and more scripts instead of boxes.
- Icon buttons on phones answer across a full finger-sized area.
- Keep the sign-in card inside narrow phone insets.
- Track titles on phones use the room of the hidden like button.
- Close the phone drawer when its current page is selected.
- Phone Search and Settings keep the clock and battery while scrolling.
- Long-press a card on a phone to open its menu.
- Scroll gestures over menus no longer move the page underneath.
- Pages no longer jump down as the Android player opens.
- The Android status bar no longer flashes as the player closes.
- Android page buttons keep their place from one page to the next.
- The Android mini-player reaches the bottom edge behind the gesture area.
- Android no longer covers the first screen with the SurfaceView background.
- Android ignores abandoned surfaces during startup instead of staying black.
- Android cancels interrupted touches when the app loses focus.
- Android keeps keyboard edits in sync with text fields.
- Backspace works in Android session codes.
- The Android keyboard leaves more room for search results.
- Play and pause respond faster on Android.
- Android toolbar icons and search keep even side margins.
- Opening search keeps the Android toolbar in place.
- Closing search no longer flashes the hint before the field folds.
- Artist banners extend behind the Android toolbar.
- Crowded Android toolbars stay beside the camera.
- Album and artist pages show their tracks on a phone held sideways.
- Hiding the keyboard ends an Android search.
- Opening search on Android leaves the page layout in place.
- Page backgrounds reach under a sideways phone's camera.
- Album and playlist matches stay visible above the keyboard.
- Album and playlist artwork extends behind the Android toolbar.
- Offline mode hides library items that need a connection.
- Settings rows no longer light up as they scroll past your finger.
- The mini player's artwork and title slide together when you swipe to the next or previous song.
- Swiping through a list no longer leaves a hover highlight on a row.
- Android lists scroll immediately after you close the sidebar.
- Swiping through albums on Android no longer opens the sidebar.
- The Android player's controls have even side margins.
- The phone queue has finger-sized controls.
- The last queued songs scroll clear of the phone player's tabs.
- Long titles no longer move the phone player's controls.
- Wrapped phone titles no longer cut off the bottom of letters.
- Android no longer calls your phone "This computer".
- Android dialogs keep their fields reachable when the keyboard opens.
- On Android, a quick swipe closes the sidebar instead of bringing it back, and a short one changes the song on the mini player.
- Android opens the system document picker when you import an equalizer preset, a playlist file or playlist artwork.
- Android media controls update when the song or playback state changes, and playback can resume after a temporary audio interruption.
- Copy and paste text between Sonora and other Android apps.
- Android adjusts the player and sidebars to fit around display cutouts and the keyboard.
- On Android, the title bar and the player bar run to the screen's edges around the camera cutout and the gesture bar.
- The player's elapsed time starts where the song title does.
- Android Settings hides controls for the desktop tray, window, updater, audio device picker and Discord.
- Tap a song once to play it on Android.
- Android gives library rows and the player controls more room to tap on a phone.
