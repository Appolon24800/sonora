# Sonora on Android through a GPUI backend

> This is the original port plan. See [the current Android status](STATUS.md) for what shipped.
> The reports and requests describe the first integration on November 22.

Written 2026-11-22 against Sonora `8f01fd7f` and `sonorahq/gpui` `17c64ae`.

Sonora runs on Android with **the same UI code as desktop**. We add an Android platform backend to
the GPUI fork and a thin Kotlin host. There is no Compose UI and no second copy of any screen.

The work is split into one short serial foundation and **22 lanes that run in parallel without
talking to each other**. Each lane owns its files, builds against a frozen contract, and proves its
work with a fake host or desktop phone mode.

## 1. What is already proven

These were checked on this machine. **Nothing has run on an Android device or emulator yet.**

| Check | Result |
| --- | --- |
| `gpui` for `aarch64-linux-android` | Type-checks unchanged |
| `gpui_wgpu` for `aarch64-linux-android` | Type-checks unchanged |
| `ui`, `router`, `input`, `i18n`, `icons`, `logic`, `storage`, `music`, `webview`, `widevine`, `state` | Type-check once the build fixes below are in |
| `views` | One error: `Slot::WindowRounding` at `crates/views/src/screens/settings/general.rs:58` |
| `sonora` binary | Blocked only by GPUI's "no backend for this platform" `compile_error!` |

The three build fixes are:

1. Put CMake on `PATH` for `opusic-sys`. The SDK's copy at `~/Android/Sdk/cmake/3.22.1/bin` works.
2. Enable `rquickjs-sys/bindgen` on Android.
3. Give bindgen the NDK's sysroot and Clang resource headers, with `LIBCLANG_PATH=$NDK_HOST/lib` and
   `BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--sysroot=$NDK_HOST/sysroot --target=aarch64-linux-android29 -isystem $NDK_HOST/lib/clang/<version>/include"`.

GPUI already contains much of what a mobile backend needs:

- **Touch:** a portable recognizer turns raw `TouchEvent`s into taps, pans, scroll momentum, long
  presses and drags (`gpui/src/gestures.rs`).
- **Surface loss:** `WgpuRenderer::unconfigure_surface` and `replace_surface` keep the device, atlas
  and pipelines across Android's surface destruction.
- **Mobile window hooks:** `insets`, `on_insets_changed`, `set_back_handler`, `set_back_enabled`,
  `show_soft_keyboard`, `hide_soft_keyboard`, `set_text_input_configuration`.
- **App hooks:** `on_app_lifecycle`, `on_memory_warning`, `gestures`.
- **Accessibility:** `a11y_init`, `a11y_tree_update`, `a11y_update_window_bounds`.

A backend must implement 55 required `Platform` methods, 43 `PlatformWindow`, 5
`PlatformDispatcher` and 4 `PlatformDisplay`. `CosmicTextSystem` already covers `PlatformTextSystem`.

## 2. Target architecture

```text
Android OS
   │
android/                Kotlin host: Application, Activity, SurfaceView, InputConnection,
   │                    MediaSession service, Keystore, WebView, file pickers. No UI.
   │ JNI
crates/android_host     JNI exports. Implements HostPort and the `host` traits.
   │ HostEvent / HostCommand
gpui_android (fork)     Implements GPUI's platform traits. No JNI, testable on x86.
   │
gpui + gpui_wgpu        Unchanged core, Vulkan first, OpenGL ES fallback.
   │
sonora → views → state → logic → music     The same code as desktop.
```

Dependency rules, added to `CLAUDE.md` by F0:

- `sonora → android_host → gpui_android`, on Android only.
- `music`, `state`, `webview`, `views → host`. The new `host` crate has no GPUI and no JNI. It holds
  what only the operating system can do, and its desktop defaults keep today's behavior.
- `android_host` is the only crate that uses JNI, except where a lane's library requires it.

### Decisions

| Decision | Choice | Why |
| --- | --- | --- |
| UI | GPUI, shared with desktop | The goal of this project |
| Host | Custom Kotlin Activity and `SurfaceView` | Playback must outlive the Activity, and we need `InputConnection`, a media service and WebView |
| GPUI thread | One native `gpui-main` thread started from `Application.onCreate` | App state survives Activity recreation, and a stalled frame cannot freeze Android's UI thread |
| Window | One GPUI window per process, created on the first surface | Later surfaces go through `replace_surface` |
| Frame clock | `AChoreographer` on `gpui-main` | Vsync without a JNI call each frame |
| Graphics | Vulkan, then OpenGL ES 3 | Already supported by `gpui_wgpu` |
| Min SDK | 29 | Vulkan 1.1 on 64-bit devices and stable AAudio |
| ABIs | `arm64-v8a` ships, `x86_64` for the emulator | Both Rust targets are installed |
| Audio | The existing Rust engine through cpal and AAudio | One engine on every platform |

### Threads and surface rules

These rules hold for every lane:

1. All GPUI state lives on `gpui-main`. Android's UI thread never touches it.
2. Kotlin sends events into a channel. It never waits on `gpui-main`, with one exception.
3. The exception is `surfaceDestroyed`, which **must block** until the renderer has released the
   surface, or the GPU can write to a dead window.
4. With no surface, the app keeps running and drawing is a no-op. Music must not depend on a frame.
5. If the process starts from the playback service, no GPUI window exists until the first surface.

## 3. How agents work without talking

Coordination happens through five mechanisms, so no lane needs to know what another is doing.

1. **Exclusive files.** `docs/android/lanes.toml` gives every path one owner.
   `scripts/android-lanes.py check <lane>` rejects a diff that leaves the lane's paths. With no shared
   files, merges cannot conflict and merge order does not matter.
2. **A frozen contract.** F0 writes every seam as compiling stubs and tags it `android-contract-1`.
   Lanes implement behind those signatures and never change them.
3. **Fakes.** Backend lanes test on x86 with `FakeHost`. UI lanes test on desktop in phone mode. No
   lane waits for another lane's code to exist.
4. **Request files.** A lane that needs something outside its paths adds
   `docs/android/requests/<lane>-<slug>.md`, works around it locally, and carries on.
5. **Report files.** A finishing lane writes `docs/android/reports/<lane>.md` with what works, what
   does not, and how it was verified.

### Rules for shared resources

- **Dependencies:** F0 adds all known dependencies up front. Lanes do not edit `Cargo.toml` or
  `Cargo.lock`. A missing one becomes a request.
- **New files:** add them as child modules of a file you own, such as
  `chrome/player_bar/compact.rs` declared in `player_bar.rs`. Never edit a contract `mod.rs`.
- **Strings:** add them to `assets/i18n/en-US/android-<lane>.ftl`, with keys prefixed `<lane>-`.
  The i18n build script picks up new files by itself.
- **Theme tokens and primitives:** only those in the contract exist during Wave 1. A new one is a
  request. `crates/ui/tests/a11y_tree.rs` belongs to U1.
- **Changelog:** only the integrator writes it.
- **Tests:** lanes put them in `#[cfg(test)] mod tests` at the bottom of files they own. Accepting
  this plan is the explicit request that `CLAUDE.md` requires for these tests.

### Branches

| Branch or tag | Repo | Purpose |
| --- | --- | --- |
| `android/integration` | Both | Receives every lane |
| `android-contract-1` | Both | Frozen base for every lane |
| `android/<lane>` | Whichever the lane changes | One lane's work, branched from the tag |

Lanes do not rebase on each other. Sonora's integration branch pins GPUI to the contract tag by
`rev`, and only the integrator moves that `rev`. A `[patch]` is never committed.

### Machine limits

This VM has 8 cores and 15 GB of RAM, so run **at most 4 lanes at once** with `-j 2`.
`scripts/android.py` enforces this with a build lock. Only the integrator uses the emulator. A lane
deletes its `target` directory after merging.

The suggested order delivers something visible early, but any order works:

| Batch | Lanes | Unlocks |
| --- | --- | --- |
| 1 | A1, A2, A3, R1 | First pixels |
| 2 | A4, A6, A7, A9 | Touch, text and services |
| 3 | A5, R2, R3, U1 | Typing, sound and background playback |
| 4 | U2, U3, U4, U5 | Phone layouts |
| 5 | U6, U7, R4, R5 | Remaining screens and sign-in |
| 6 | R6, A8 | Feature gating and TalkBack |

### Prompt for launching a lane

```text
You are lane <id> of the Sonora Android port. Read docs/android/PLAN.md sections 2, 3, 4, 7 and your
lane card, then your entry in docs/android/lanes.toml. Branch from tag android-contract-1. Change
only your paths and never change the contract. Do not message other agents. If you need something
outside your paths, write a request file and work around it. Finish when your lane card's "Done
when" and section 7 pass, then write your report and open a PR into android/integration.
```

## 4. Wave 0: the contract (F0, one agent)

F0 is the only serial work. Its output is a tree where every lane's files exist as compiling stubs.

### In the GPUI fork

1. Create `crates/gpui_android` with `contract.rs`, `fake.rs` and one stub module per lane.
2. Add the Android arm to `gpui_platform::current_platform`.
3. Compile it for Android and for x86 under the `fake-host` feature.

### In Sonora

1. Apply the three build fixes and correct the `WindowRounding` gate.
2. Move startup from `crates/sonora/src/main.rs` into `sonora::run()`, so the binary and an Android
   `cdylib` share it. Skip `open_window` at startup when no surface exists.
3. Create `crates/host`, `crates/android_host` and the Gradle project in `android/`, with every
   Kotlin file in `lanes.toml` as a stub and the complete manifest.
4. Replace direct `open::` calls with `host::open_url`.
5. Add `ui::touch`, the touch metrics and desktop phone mode.
6. Add `scripts/android.py` with `check`, `test`, `build`, `install` and `run`, and
   `scripts/android-lanes.py`.
7. Add the dependencies the lanes need, including `accesskit_android 0.7.5`, the last version on
   GPUI's `accesskit 0.24`.
8. Update the crate layout and dependency rules in `CLAUDE.md`.

### Contract: `gpui_android`

```rust
/// Hands the backend its host. Call once, before `gpui_platform::application()`.
pub fn install(port: Arc<dyn HostPort>, events: HostEvents);
pub fn channel() -> (HostSender, HostEvents);

pub trait HostPort: Send + Sync + 'static {
    fn send(&self, command: HostCommand);
    fn ask(&self, question: HostQuestion) -> oneshot::Receiver<HostAnswer>;
    fn a11y(&self) -> Option<Arc<dyn A11yBridge>>;
}

pub trait A11yBridge: Send + Sync + 'static {
    fn init(&self, callbacks: A11yCallbacks);
    fn update(&self, tree: accesskit::TreeUpdate);
    fn bounds_changed(&self);
}

pub enum HostEvent {
    Lifecycle(AppLifecyclePhase),
    SurfaceCreated(NativeSurface),
    SurfaceChanged { width: u32, height: u32, scale: f32 },
    /// The host blocks until `SurfaceAck` is dropped or completed.
    SurfaceDestroyed(SurfaceAck),
    Motion(MotionBatch),
    Key(HostKey),
    Ime(ImeEdit),
    Insets(HostInsets),
    Back,
    Configuration(HostConfiguration),
    TrimMemory(u32),
    Thermal(HostThermal),
    OpenUrls(Vec<String>),
}

pub enum HostCommand {
    SetBackEnabled(bool),
    ShowKeyboard,
    HideKeyboard,
    ConfigureIme(TextInputConfiguration),
    ImeState(ImeSnapshot),
    OpenUrl(String),
    WriteClipboard(String),
    KeepScreenOn(bool),
    Quit,
}

pub enum HostQuestion {
    ReadClipboard,
    PickFiles(PickOptions),
    PickFolder(PickOptions),
    ReadCredential { url: String },
    WriteCredential { url: String, user: String, secret: Vec<u8> },
    DeleteCredential { url: String },
}
```

`NativeSurface` owns one `ANativeWindow` reference and implements the `raw-window-handle` traits
with the Android variants. F0 defines the payload types, and `FakeHost` records commands, answers
questions and injects events.

### Contract: `host`

```rust
/// What this platform can do. Views hide a feature from this, never from `target_os`.
pub struct Capabilities {
    pub updater: bool,
    pub tray: bool,
    pub window_controls: bool,
    pub external_processes: bool,
    pub discord_ipc: bool,
    pub widevine: bool,
    pub output_picker: bool,
    pub reveal_in_files: bool,
}

pub fn capabilities() -> Capabilities;
pub fn open_url(url: &str);

pub trait MediaHost: Send + Sync + 'static {
    fn publish(&self, now_playing: NowPlaying);
    fn playback(&self, state: MediaState);
    fn stop(&self);
}

pub trait AudioHost: Send + Sync + 'static {
    fn acquire_focus(&self) -> bool;
    fn release_focus(&self);
}

pub trait FilesHost: Send + Sync + 'static {
    fn music_roots(&self) -> Vec<LibraryRoot>;
    fn open_read(&self, uri: &str) -> anyhow::Result<std::fs::File>;
}

pub fn install(services: Services);
```

### Contract: `ui::touch`

```rust
/// Whether touch affordances apply, from the last input or desktop phone mode.
pub fn touch_first(window: &Window) -> bool;

pub trait Secondary: InteractiveElement + Sized {
    /// Right-click on a pointer and long-press on touch, opening the same menu.
    fn on_secondary(self, handler: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static) -> Self;
}
```

Add `metrics.touch_target` (48 logical pixels) and `metrics.touch_gap` to `Theme`, every constructor
and `ThemeOverrides`.

**Phone mode** is a debug-only `SONORA_PHONE=390x844` setting. It lowers `LEAST_SIZE`, opens that
size and makes `touch_first` true. Today's 480 px minimum window means `Room::Tight` (under 420 px)
has never been exercised at full window width, so UI lanes depend on this mode.

### Gate 0

- [ ] Both repos are tagged `android-contract-1`.
- [ ] `scripts/android.py check` passes for `aarch64-linux-android` and `x86_64-linux-android`.
- [ ] The desktop build, tests and clippy pass unchanged.
- [ ] The APK installs and starts on the Android 35 emulator without crashing, even if it is blank.
- [ ] Every path in `lanes.toml` exists or has a parent its lane can create.

## 5. Wave 1: lane cards

Sizes are relative: **S** is the smallest, **L** the largest. Owned paths are in `lanes.toml`.

### Platform backend

#### A1 · Main loop and executors · M

- **Builds:** `PlatformDispatcher` on `gpui-main` using `ALooper`, an `eventfd` wake, timers, a
  priority background pool, and `spawn_realtime`.
- **Done when:** tests prove ordering, delayed tasks, cross-thread wakes and shutdown under load.
- **Watch out:** the idle loop must sleep fully, because screen-off playback depends on it. Copy the
  priority behavior from `gpui_linux/src/linux/dispatcher.rs`.

#### A2 · Surface, renderer and frame pacing · L

- **Builds:** `NativeSurface`, `WgpuRenderer` setup, surface replace and release, resize, device-loss
  recovery, and `AChoreographer` pacing that requests frames only when needed.
- **Done when:** a test scene survives 100 background and foreground cycles on the integrator's run,
  and fake-host tests cover every state transition.
- **Watch out:** release the surface before acknowledging `SurfaceDestroyed`. Test blur, backdrop and
  OpenGL ES paths, since mobile GPUs may lack features used on desktop.

#### A3 · Window and app lifecycle · L

- **Builds:** `PlatformWindow`, the single-window rule, Activity and Application hosts, lifecycle
  phases, edge-to-edge insets, rotation, split-screen and foldable resizing, and predictive back.
- **Done when:** fake-host tests cover Activity recreation, a service-only start and a first surface
  arriving late.
- **Watch out:** desktop window methods must be safe no-ops. Handle configuration changes in the
  Activity so rotation does not recreate it.

#### A4 · Touch, mouse and hardware keys · M

- **Builds:** multi-touch `MotionEvent` to `TouchEvent`, stable `TouchId`s, cancel handling, historical
  samples, mouse and stylus input, hardware keys, and `PlatformGestures` tuning from `ViewConfiguration`.
- **Done when:** recorded motion fixtures produce the expected tap, pan, fling and long press.
- **Watch out:** send raw touches and let GPUI's recognizer decide. Never reuse a `TouchId`.

#### A5 · Soft keyboard and text composition · L

- **Builds:** an `InputConnection` backed by GPUI's `InputHandler`, composition, selection, deletion,
  IME actions and keyboard insets.
- **Done when:** scripted edits pass for English, CJK composition, emoji and swipe typing.
- **Watch out:** Android counts UTF-16 and so does `InputHandler`, so never convert through bytes.

#### A6 · App platform services · M

- **Builds:** the `Platform` trait, display, appearance, clipboard, URL opening, file pickers, thermal
  and memory events, and Keystore-wrapped credentials.
- **Done when:** every required method is implemented or is a documented no-op, and
  `state/src/vault.rs` works unchanged through `read_credentials` and `write_credentials`.
- **Watch out:** a lost Keystore key must surface as a clean error, not a crash.

#### A7 · Fonts and text · S

- **Builds:** `CosmicTextSystem` on Android, system fallback for CJK, Arabic and emoji, and font scale.
- **Done when:** a fixture renders mixed scripts with no missing glyphs on the emulator image.
- **Watch out:** loading every system font is slow and memory-heavy, so load fallback faces lazily.

#### A8 · TalkBack · M

- **Builds:** `A11yBridge` over `accesskit_android`, focus, actions, scrolling and bounds updates.
- **Done when:** TalkBack can navigate a test tree and activate a button on the emulator.
- **Watch out:** `accesskit_android` uses `jni 0.21` and Sonora locks `0.22`, so keep their types apart.

#### A9 · GPUI core audit · M

- **Builds:** a review of the roughly 160 lines in `crates/gpui/src` that name Linux, macOS or
  Windows, fixing any where Android gets desktop or missing behavior. `keystroke.rs` and
  `platform.rs` come first.
- **Done when:** every condition is listed as correct or fixed in the report, with desktop tests green.
- **Watch out:** keep diffs small, since this fork follows upstream.

### Android runtime

#### R1 · Process bootstrap · M

- **Builds:** early startup that sets `HOME` and `XDG_*` to app-private folders, initializes
  `ndk_context` and rustls for Android, and sends logs to logcat.
- **Done when:** the database opens, an HTTPS request succeeds, and a panic reaches logcat.
- **Watch out:** the `dirs` crate reads these variables on Android, so setting them before any thread
  starts fixes every path without code changes. Trust Android's real CA store, including the
  updatable one on Android 14 and later.

#### R2 · Audio output and focus · M

- **Builds:** AAudio through the current engine, device changes, audio focus, ducking, and pause on
  unplugged headphones.
- **Done when:** a local file plays gaplessly and survives a route change and a focus loss.
- **Watch out:** compile out ALSA and hog-mode paths. Measure a larger buffer for screen-off battery.

#### R3 · Background playback and media session · L

- **Builds:** a foreground `PlaybackService`, `MediaSession`, notification and lock-screen controls,
  wake and Wi-Fi locks, headset buttons, and resume after process death.
- **Done when:** playback continues for 30 minutes with the screen off and the Activity gone.
- **Watch out:** the foreground service must start while the app is visible. This lane replaces MPRIS
  and `souvlaki` on Android and must not change them on desktop.

#### R4 · Browser sign-in and web sessions · M

- **Builds:** an Android backend behind `webview::Page`, Custom Tabs for OAuth, and loopback redirects.
- **Done when:** the existing `webview` API works unchanged and one cookie and one OAuth sign-in pass.
- **Watch out:** the app can be frozen while the browser is in front during a loopback sign-in.

#### R5 · Local library and file access · M

- **Builds:** `FilesHost` over MediaStore and Storage Access Framework, with scanning and playback.
- **Done when:** a granted folder scans, plays and survives a process restart.
- **Watch out:** persist URI permissions. Android may not give the scanner ordinary file paths.

#### R6 · Desktop-only features · S

- **Builds:** `Capabilities` applied to the updater, tray, dock, single-instance, Soloist, Discord IPC
  and Widevine, so unavailable features stop cleanly.
- **Done when:** no code path starts a child process on Android, and desktop behavior is unchanged.
- **Watch out:** the CDM is never shipped in any artifact, and that rule applies to Android too.

### Shared UI

UI lanes **develop and test on desktop** with `SONORA_PHONE=390x844`. Their changes must improve or
preserve desktop, branch on `Room` and `touch_first`, and never on `target_os`.

#### U1 · Touch-ready design system · L

- **Builds:** touch targets, pressed states without hover, touch-safe sliders, scrubbers, scroll bars,
  popovers, modals, dropdowns, tooltips and bottom-anchored sheets.
- **Done when:** every interactive primitive is at least `metrics.touch_target` in touch mode, and
  `a11y_tree.rs` covers any new primitive.
- **Watch out:** GPUI shows tooltips on long press and claims the gesture, so `on_secondary` must win
  on elements that have both.

#### U2 · Lists and menus · L

- **Builds:** phone track rows, tables that collapse columns, long-press menus, touch reordering, and
  menus that present as sheets.
- **Done when:** a 10,000-track list scrolls in phone mode and every menu action is reachable by touch.
- **Watch out:** a pan must never trigger a row click or a drag. Keep row IDs stable.

#### U3 · App shell and navigation · L

- **Builds:** a compact shell with bottom navigation, sidebars as drawers or pages, safe-area insets,
  system back through the router, and no title bar where `window_controls` is false.
- **Done when:** every destination is reachable and back behaves correctly in phone mode.
- **Watch out:** `root.rs` has 14 OS conditions. Move what you touch to `Capabilities`.

#### U4 · Player, queue and lyrics · L

- **Builds:** a mini player, an expandable full player, queue and lyrics as swipeable pages, and touch
  volume and seek.
- **Done when:** all playback controls work in phone mode at 320 to 430 px wide.
- **Watch out:** go through `state::Playback`. Stop continuous animation when the window is hidden.

#### U5 · Home, search and library · M

- **Builds:** phone layouts for shelves, cards, search, library filters and downloads.
- **Done when:** these screens have no clipping or horizontal page scroll from 320 to 430 px.
- **Watch out:** artwork grids are the likely memory peak, so keep decoded image sizes small.

#### U6 · Detail screens and editors · M

- **Builds:** phone layouts for artist, album, playlist, song, genre, radio, history and user screens,
  plus the tag, playlist and smart-playlist editors.
- **Done when:** each screen and editor works by touch from 320 to 430 px.
- **Watch out:** editors must keep their focused field above the keyboard using window insets.

#### U7 · Settings, sign-in and equalizer · M

- **Builds:** phone layouts for settings, sign-in and the equalizer, with unavailable options hidden
  through `Capabilities`.
- **Done when:** all settings are usable and no desktop-only option appears on Android.
- **Watch out:** `settings/mod.rs` and `general.rs` hold many OS conditions, so preserve each desktop
  path while converting them.

## 6. Integration gates

One **integrator** agent runs at each gate. It merges finished lanes, moves the GPUI `rev`, tests on
the emulator or a phone, handles request files, and writes `CHANGELOG.md`. Bugs go to
`docs/android/bugs/<owner-lane>-<slug>.md`, and a fresh agent fixes each one inside that lane's paths.

Lanes do not wait for gates. A gate simply runs when its lanes are finished.

| Gate | Needs | Passes when |
| --- | --- | --- |
| **1. First pixels** | A1, A2, A3, R1 | Sonora's real root view renders and survives rotation and background |
| **2. Touchable** | A4, A6, A7, A9, U1 | Scrolling, taps and menus work with correct text |
| **3. Plays music** | A5, R2, R3 | Sign in to Subsonic or Jellyfin and listen with the screen off |
| **4. Phone UI** | U2, U3, U4, U5, U6, U7 | Every screen is usable on a phone |
| **5. Feature complete** | R4, R5, R6, A8 | All supported providers work and TalkBack can operate the app |
| **6. Release candidate** | All, plus Section 8 | Performance budgets pass on real phones |

## 7. Definition of done for every lane

- [ ] `scripts/android-lanes.py check <lane>` passes.
- [ ] `cargo fmt`, and clippy for Android and desktop, are clean.
- [ ] `scripts/android.py test <lane>` passes.
- [ ] Desktop `cargo check --workspace` passes.
- [ ] No contract signature changed.
- [ ] User-facing text is in Fluent, and interactive elements have `.id()`, `.role()` and `aria_label`.
- [ ] `docs/android/reports/<lane>.md` lists what works, what does not and how it was verified.
- [ ] The PR targets `android/integration`, and build output has been cleaned up.

## 8. Performance budgets

Measured on real phones at Gate 6. An emulator cannot validate these numbers.

| Metric | Mid-range phone | Flagship |
| --- | --- | --- |
| Library scroll | 60 fps, under 1% janky frames | 120 fps, under 1% janky frames |
| Cold start to interactive | Under 2.5 s | Under 1.5 s |
| Tap to visible response | Under 100 ms | Under 70 ms |
| Memory while browsing | Under 350 MB | Under 450 MB |
| Screen-off battery | Within 1.5x of a comparable music app | Same |
| APK size per ABI | Under 60 MB | Same |

If a budget fails, reduce effects before changing architecture. Blur, backdrops and continuous
animation become a quality setting in the same UI code.

## 9. Risks

| Risk | Impact | Response |
| --- | --- | --- |
| A GPU driver breaks a shader | Blank or wrong rendering | Gate 1 tests Vulkan and OpenGL ES, with lighter effects as fallback |
| Audio or rendering drains the battery | Poor reviews | Measure at Gate 3, enlarge buffers, and stop all frames when hidden |
| IME behavior varies by keyboard | Broken typing | A5 tests Gboard, Samsung and a CJK keyboard |
| Upstream GPUI changes the platform traits | Merge work | Keep Android in its own crate and core diffs small |
| The contract misses a need | Lane blocked | Request file and local workaround, then `android-contract-2` at a gate |
| Provider terms or DRM differ on Android | Some providers unavailable | Gate per provider through `Capabilities` |

## 10. Open decisions

These do not block Wave 0.

1. **Application ID.** The plan uses `app.sonora` for development. It is permanent once published.
2. **Distribution.** Play Store, GitHub releases or F-Droid change the signing and policy work.
3. **Real test phones.** Gate 6 needs at least one mid-range and one flagship device.
