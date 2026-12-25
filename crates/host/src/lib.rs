//! What only the operating system can do, behind one small seam. This crate knows neither GPUI
//! nor JNI. A desktop build runs on the defaults here, and Android installs its services at start.

mod widget;

use std::fmt;
use std::fs::File;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures::channel::oneshot;

pub use widget::TappedWidget;

static SERVICES: OnceLock<Services> = OnceLock::new();
static TOP_CUTOUT: Mutex<Option<Range<i32>>> = Mutex::new(None);
static WINDOW_CORNER_RADIUS: Mutex<Option<i32>> = Mutex::new(None);

/// Reports the span of top cutouts in physical pixels, whether or not the status bar shows. An
/// empty span means there is no cutout.
pub fn set_top_cutout(span: Range<i32>) {
    *TOP_CUTOUT.lock().unwrap() = (!span.is_empty()).then_some(span);
}

/// A page that hides the status bar can place controls on either side of this span.
pub fn top_cutout() -> Option<Range<i32>> {
    TOP_CUTOUT.lock().unwrap().clone()
}

/// Reports the display's rounded corner radius in physical pixels on Android.
pub fn set_window_corner_radius(radius: i32) {
    *WINDOW_CORNER_RADIUS.lock().unwrap() = (radius > 0).then_some(radius);
}

/// Returns the display's rounded corner radius in physical pixels, if the platform reports one.
pub fn window_corner_radius() -> Option<i32> {
    *WINDOW_CORNER_RADIUS.lock().unwrap()
}

/// Opens a link or path somewhere outside the app.
type Opener = Box<dyn Fn(&str) + Send + Sync>;

/// What this platform can do. Views hide a feature from this, never from `target_os`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub updater: bool,
    pub tray: bool,
    pub window_controls: bool,
    pub keyboard_shortcuts: bool,
    pub external_processes: bool,
    pub discord_ipc: bool,
    pub widevine: bool,
    pub output_picker: bool,
    pub reveal_in_files: bool,
    /// Whether the app may change and delete the listener's music files, or only read them.
    pub edit_music_files: bool,
}

impl Capabilities {
    /// Everything a desktop build has always done.
    const DESKTOP: Self = Self {
        updater: true,
        tray: true,
        window_controls: true,
        keyboard_shortcuts: true,
        external_processes: true,
        discord_ipc: true,
        widevine: true,
        output_picker: true,
        reveal_in_files: true,
        edit_music_files: true,
    };

    /// Nothing, until the Android host says otherwise.
    pub const NONE: Self = Self {
        updater: false,
        tray: false,
        window_controls: false,
        keyboard_shortcuts: false,
        external_processes: false,
        discord_ipc: false,
        widevine: false,
        output_picker: false,
        reveal_in_files: false,
        edit_music_files: false,
    };
}

/// What kind of device Sonora runs on, for the words and icons that name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormFactor {
    Computer,
    Phone,
    /// A device Sonora does not name more precisely, such as a tablet or a Chromebook.
    Unknown,
}

impl FormFactor {
    /// The name a Fluent string picks its wording for this device by.
    pub fn id(self) -> &'static str {
        match self {
            Self::Computer => "computer",
            Self::Phone => "phone",
            Self::Unknown => "device",
        }
    }
}

/// The track a system media surface should show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub artwork_url: Option<String>,
    pub duration: Option<Duration>,
}

/// Where playback stands, for a system media surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MediaState {
    pub playing: bool,
    pub position: Duration,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_seek: bool,
}

/// A folder the platform lets the local library read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryRoot {
    /// A path on desktop and a content URI on Android.
    pub uri: String,
    pub name: String,
}

/// Why the local library cannot read the folder the user chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderRefusal {
    /// The user did not let the app read music files.
    Denied,
    /// The app has no path to the folder, as on a memory card or a cloud drive.
    Unreachable,
}

impl fmt::Display for FolderRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Denied => "the app may not read music files",
            Self::Unreachable => "the app has no path to the folder",
        })
    }
}

impl std::error::Error for FolderRefusal {}

/// Where a folder picker sends the chosen folders, or `None` when the user backed out. The error
/// is a [`FolderRefusal`] when the library cannot read the folder.
pub type FolderAnswer = oneshot::Sender<anyhow::Result<Option<Vec<PathBuf>>>>;

/// Where a save dialog sends the file the user made, or `None` when they backed out.
pub type DocumentAnswer = oneshot::Sender<anyhow::Result<Option<PathBuf>>>;

/// Writes the file at an address the system gave.
type DocumentWriter = fn(&str, &[u8]) -> std::io::Result<()>;

/// How the address of a file starts that only the system can write to.
const DOCUMENT: &str = "content://";

/// A request from the system's media controls, buttons or audio focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCommand {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Seek(Duration),
    /// Another app took audio focus for good.
    FocusLost,
    /// Audio focus came back after a `FocusLost` the listener paused for.
    FocusReturned,
    /// Headphones were unplugged.
    Noisy,
}

/// Publishes playback to the system's media controls and carries their requests back.
pub trait MediaHost: Send + Sync + 'static {
    fn publish(&self, now_playing: NowPlaying);
    fn playback(&self, state: MediaState);
    fn stop(&self);
    /// Where the controls' requests go. Call once, before anything publishes.
    fn on_command(&self, handler: Box<dyn Fn(MediaCommand) + Send + Sync>);
}

/// Holds the system's audio focus while Sonora plays.
pub trait AudioHost: Send + Sync + 'static {
    /// Asks for focus and reports whether it was granted.
    fn acquire_focus(&self) -> bool;
    fn release_focus(&self);
}

/// Reaches music files the app cannot open by an ordinary path.
pub trait FilesHost: Send + Sync + 'static {
    fn music_roots(&self) -> Vec<LibraryRoot>;
    fn open_read(&self, uri: &str) -> anyhow::Result<File>;
}

/// Keeps secrets across restarts, sealed by the system. A platform whose keychain this seam
/// replaces installs one; elsewhere the platform's own keychain answers.
pub trait Credentials: Send + Sync + 'static {
    /// The secret stored under `url`, or `None` when there is none.
    fn read(&self, url: &str) -> anyhow::Result<Option<Vec<u8>>>;
    /// Replaces the secret stored under `url`.
    fn write(&self, url: &str, secret: &[u8]) -> anyhow::Result<()>;
}

/// Pages without a toolbar keep the same safe area as the status icons disappear.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StatusBar {
    Hidden,
    Scrolled,
    Visible { dark_icons: bool },
}

/// Updates the system clock and battery icons on platforms that control them.
pub fn status_bar(mode: StatusBar) {
    if let Some(apply) = SERVICES.get().and_then(|services| services.status_bar) {
        apply(mode);
    }
}

/// Hides the system's gesture bar, or shows it again. Its room and its gestures stay.
pub fn hide_gesture_bar(hidden: bool) {
    if let Some(hide) = SERVICES.get().and_then(|services| services.gesture_bar) {
        hide(hidden);
    }
}

/// Tells the system whether its back action has something to do in the app. Where it has not, the
/// system goes back to what was open before the app, and shows it under the gesture.
pub fn hold_back(held: bool) {
    if let Some(hold) = SERVICES.get().and_then(|services| services.back) {
        hold(held);
    }
}

/// What a platform installs at start. Anything left unset keeps the default behavior.
#[derive(Default)]
pub struct Services {
    pub capabilities: Option<Capabilities>,
    pub form_factor: Option<FormFactor>,
    pub status_bar: Option<fn(StatusBar)>,
    /// Hears whether the gesture bar is hidden.
    pub gesture_bar: Option<fn(bool)>,
    /// Hears whether the system's back action has something to do in the app.
    pub back: Option<fn(bool)>,
    pub opener: Option<Opener>,
    pub media: Option<Arc<dyn MediaHost>>,
    pub audio: Option<Arc<dyn AudioHost>>,
    pub files: Option<Arc<dyn FilesHost>>,
    /// Opens the system's folder picker and returns without waiting for the answer.
    pub folder_picker: Option<fn(FolderAnswer)>,
    /// Opens the system's save dialog for a file of this name and returns at once.
    pub document_picker: Option<fn(&str, DocumentAnswer)>,
    /// Writes a file `document_picker` answered with. It blocks.
    pub document_writer: Option<DocumentWriter>,
    /// Offers a link to other apps on the system's share sheet.
    pub sharer: Option<fn(&str)>,
    pub credentials: Option<Arc<dyn Credentials>>,
}

/// Installs the platform's services. Call once, before anything reads them. A later call is
/// ignored, so what the app has already read cannot change under it.
pub fn install(services: Services) {
    if SERVICES.set(services).is_err() {
        log::warn!("host: services were already installed");
    }
}

/// What this platform can do.
pub fn capabilities() -> Capabilities {
    SERVICES
        .get()
        .and_then(|services| services.capabilities)
        .unwrap_or(match cfg!(target_os = "android") {
            true => Capabilities::NONE,
            false => Capabilities::DESKTOP,
        })
}

/// What kind of device Sonora runs on. A desktop build is a computer, and Android says which.
pub fn form_factor() -> FormFactor {
    SERVICES
        .get()
        .and_then(|services| services.form_factor)
        .unwrap_or(match cfg!(target_os = "android") {
            true => FormFactor::Unknown,
            false => FormFactor::Computer,
        })
}

/// Opens a link or a local path in whatever the system uses for it, without blocking the caller.
/// A failure is logged, and the target is left out because a sign-in link carries secrets.
pub fn open_url(url: &str) {
    match SERVICES.get().and_then(|services| services.opener.as_ref()) {
        Some(opener) => opener(url),
        None => open_with_system(url),
    }
}

/// The installed media controls, if this platform has any.
pub fn media() -> Option<Arc<dyn MediaHost>> {
    SERVICES.get()?.media.clone()
}

/// The installed audio focus, if this platform has any.
pub fn audio() -> Option<Arc<dyn AudioHost>> {
    SERVICES.get()?.audio.clone()
}

/// The installed file access, if this platform needs one.
pub fn files() -> Option<Arc<dyn FilesHost>> {
    SERVICES.get()?.files.clone()
}

/// Opens the platform's folder picker, or returns `None` where GPUI's own file dialog chooses
/// folders. The receiver is what `prompt_for_paths` returns, so a caller can await either.
pub fn pick_folder() -> Option<oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>>> {
    let open = SERVICES.get()?.folder_picker?;
    let (answer, chosen) = oneshot::channel();
    open(answer);
    Some(chosen)
}

/// Opens the platform's save dialog for a file named `name`, or returns `None` where GPUI's own
/// dialog does it. What it answers may only be written with [`write_file`].
pub fn save_file(name: &str) -> Option<oneshot::Receiver<anyhow::Result<Option<PathBuf>>>> {
    let open = SERVICES.get()?.document_picker?;
    let (answer, chosen) = oneshot::channel();
    open(name, answer);
    Some(chosen)
}

/// Writes a file the user chose in a save dialog, whichever dialog it was. It blocks.
pub fn write_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let writer = SERVICES.get().and_then(|services| services.document_writer);
    match (writer, path.to_str()) {
        (Some(write), Some(document)) if document.starts_with(DOCUMENT) => write(document, data),
        _ => std::fs::write(path, data),
    }
}

/// Offers a link to other apps, where the platform has a share sheet. A link is copied elsewhere.
pub fn sharer() -> Option<fn(&str)> {
    SERVICES.get()?.sharer
}

/// The installed secret store, if this platform has one in place of a keychain.
pub fn credentials() -> Option<Arc<dyn Credentials>> {
    SERVICES.get()?.credentials.clone()
}

#[cfg(not(target_os = "android"))]
fn open_with_system(url: &str) {
    let target = url.to_owned();
    std::thread::spawn(move || {
        if let Err(error) = open::that(&target) {
            log::warn!("host: cannot open a link or path: {error}");
        }
    });
}

#[cfg(target_os = "android")]
fn open_with_system(_url: &str) {
    log::warn!("host: no opener is installed");
}
