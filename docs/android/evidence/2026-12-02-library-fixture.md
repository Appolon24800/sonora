# Subsonic fixture for Android scroll and playback tests

On the emulator host, run `python3 scripts/android-testserver.py 4567 --albums 128`.
In Sonora, sign in to Subsonic at `http://10.0.2.2:4567` with username and password
`tester`. Use the 512-track Songs list for scrolling and the four-track Test Mix
playlist for queue and playback checks. The default fixture still has four albums.

On 2026-12-02, a Python client launched each fixture on a temporary loopback port
on the Ubuntu VM and checked the responses over HTTP.

- An empty `search3` query with `songCount=500&albumCount=0&artistCount=0` returned
  500, 12 and 0 songs at offsets 0, 500 and 1000 with the expanded fixture. All 512
  IDs were unique and in album and track order. The default fixture returned 16
  songs and then an empty page.
- Album and genre pages returned the expected last row for each catalog size.
  Search matched case-insensitively and honored the separate song and album page
  options. The artist's top songs and the four playlist entries matched the fixture.
- The last track in each catalog streamed as 90 seconds of stereo 44.1 kHz PCM.
  The HTTP content length and the song's reported size both matched the WAV bytes.
- In one Python process on the VM, the median time to generate four fixture tones
  was 38 ms per WAV with the repeating PCM samples, compared with 1,305 ms using
  the script at `11fbb4b4`. This measured the fixture's work before sending the
  audio over HTTP.

Sonora sign-in, scrolling and playback with this fixture still need a device check.
