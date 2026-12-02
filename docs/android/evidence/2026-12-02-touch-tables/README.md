# Touch rows and browsing on API 35

Ubuntu VM, 2026-12-02, 11:13 to 11:26 CET. T3 Device opened `sonora_core`
(x86_64, Android 15, 1080 × 2400). The app used the local Subsonic fixture at
`http://10.0.2.2:4567` with its 512-song library. The final x86_64 debug APK
was built at `da0b8fdc` with gpui-mobile `7960682`. Its SHA-256 was
`fff97f2c826cff9e851344d1379c766eaca42d6c52ad357868089f0f2994809d`.

The GPUI accessibility bridge was off. The snapshot helper returned
`Android snapshot helper returned insufficient foreground app content`
twice. Screenshots from the same device session worked. The coordinates here
refer to the original capture. The attached images are half size.

## Final build

- On Songs, `press 465 980` once started "Second Track". Its row showed the
  playing note and the player showed Pause. Tapping the same row again paused it.
  [Playback](final-play.jpg)
- With playback paused, `swipe 550 1710 550 710` scrolled into the list.
  Playback stayed paused. No visible row retained the hover tint after the fling.
  The list settled near row 143. Opening Recents and using system back returned
  to the same part of Songs. [Restored scroll position](final-return-scroll.jpg)
- `longpress 465 1115 750` on "Third Track" opened its context menu. The
  previous track stayed paused. Tapping View details opened "Third Track" and
  system back returned to Songs. [Menu](final-menu.jpg) · [Song](final-details.jpg)
- Recents contained the fixture tracks played in the session.
  [Recents](final-recents.jpg)
- Played "Third Track" from Fixture Album 0036 and used `telephony call`,
  `telephony accept` and `telephony cancel` with a fictitious number. On accept,
  `dumpsys audio` showed `LOSS_TRANSIENT` and `dumpsys media_session` showed
  `PAUSED` at 7893 ms. After the call, the same session showed `PLAYING` at
  11436 ms, and the focus loss field returned to `none`.

## Earlier APK in the same session

The tap-to-play build before the row hold handler showed all three library
pages and opened First Light from Albums, Aurora Lights from Artists, and
Test Mix from Playlists. Search accepted "Opening" through the test IME and
showed results from the fixture. The best match played from its card.
[Album](touch-album-detail.jpg) · [Artist](touch-artist-detail.jpg) ·
[Playlist](touch-playlist-detail.jpg) · [Search](touch-search-results.jpg)

## Checks and open items

- `python3 scripts/android.py build --target x86_64-linux-android` passed.
  `python3 scripts/android.py check --target aarch64-linux-android` and Linux
  `cargo +1.100.0 check --workspace --locked` passed. Cargo used the shared
  link lock and four jobs.
- The launcher displayed its widget picker. The device tool reported that the
  launcher was outside the Sonora session when pressing its controls. An
  attempt to open it as the session target returned
  `Android helper could not launch the application`. Sonora's widget was not placed.
- Opening Sonora with `--no-test-ime` left the previously selected test IME
  active. `dumpsys input_method` showed the helper as the current method after
  focusing the Songs filter, and the screen showed no keyboard.
- Permanent focus loss, denied focus, TalkBack, queue reorder, headphone loss,
  clipboard round trip and the document picker remain unverified.
