use std::borrow::Cow;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use env_logger::{Env, Logger, Target};
use log::{Log, Metadata, Record};

const CONSOLE: &str = "warn,symphonia=error,lofty=error,discord_rich_presence=error";
const DISK: &str = "warn,symphonia=error,lofty=error,discord_rich_presence=error,sonora=debug,sonora::memory=info,ui=debug,music=debug,sound=debug,engine=debug,spotify=debug,spotiffi=debug,soloist=debug,deezer=debug,youtube=debug,tidal=debug,subsonic=debug,plex=debug,jellyfin=debug,apple=debug,soundcloud=debug,artwork=debug,local=debug,scrobble=debug,lyrics=debug,lyric_sources=debug,ytmusic=debug,state::ahead=debug,state::potoken=debug,state::lyrics=debug,state::listening=debug,rooms=debug,state::playback=debug,logic::playback=debug,logic::origin=debug,logic::queue=debug,state::ai_filter=info,logic::ai=info,logic::lyrics=debug,webview=debug,gpui::window=info,gpui::window::a11y=warn";
const FILTER: &str = "SONORA_LOG";
const PREVIOUS: &str = "sonora.log.1";
const LIMIT: u64 = 16 * 1024 * 1024;
/// How many runs the log keeps, counting the one that is starting.
const SESSIONS: usize = 5;
/// The first line of every run, which is how a later start finds where each run began.
const STARTED: &str = "logging: sonora";

/// What a person watching the app reads: logcat on Android, where stderr is discarded.
#[cfg(target_os = "android")]
type Console = logcat::Logcat;
/// What a person watching the app reads: the terminal.
#[cfg(not(target_os = "android"))]
type Console = Logger;

/// Logs to stderr only, for a process that is not the app, such as the Widevine host.
#[cfg_attr(
    target_os = "android",
    allow(dead_code, reason = "Android starts no helper process")
)]
pub fn console() {
    env_logger::Builder::from_env(Env::default().default_filter_or(CONSOLE))
        .format_timestamp(None)
        .init();
}

pub fn init() {
    let console = env_logger::Builder::from_env(Env::default().default_filter_or(CONSOLE))
        .format_timestamp(None)
        .format_module_path(false)
        .build();
    #[cfg(target_os = "android")]
    let console = logcat::Logcat::new(console);

    let disk = open().map(|file| {
        env_logger::Builder::from_env(Env::new().filter_or(FILTER, DISK))
            .target(Target::Pipe(Box::new(file)))
            .build()
    });

    let (level, logger): (log::LevelFilter, Box<dyn Log>) = match disk {
        None => (console.filter(), Box::new(console)),
        Some(disk) => (
            console.filter().max(disk.filter()),
            Box::new(Fan { console, disk }),
        ),
    };

    if log::set_boxed_logger(Box::new(Redacted(logger))).is_ok() {
        log::set_max_level(level);
    }
    catch_panics();

    log::debug!("{STARTED} {} started", state::version());
}

/// Writes a panic to the log before the default hook prints it. A Sonora started from a
/// desktop entry or a tray has no terminal to lose it to, so this is the only place a crash
/// leaves a trace. `RUST_BACKTRACE` still decides whether there is a backtrace to write, except on
/// Android, where nothing can set it and a panic always carries one.
fn catch_panics() {
    let default = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |panic| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let backtrace = match cfg!(target_os = "android") {
            true => std::backtrace::Backtrace::force_capture(),
            false => std::backtrace::Backtrace::capture(),
        };
        match backtrace.status() {
            std::backtrace::BacktraceStatus::Captured => {
                log::error!("panic: {panic} on the {name} thread\n{backtrace}")
            }
            _ => log::error!("panic: {panic} on the {name} thread"),
        }
        log::logger().flush();
        // On Android the previous hook is the early logcat one, which would repeat this panic.
        if cfg!(not(target_os = "android")) {
            default(panic);
        }
    }));
}

/// The log file under the size limit: a write that would carry it past `LIMIT` rotates it
/// first and lands in a fresh file, so a flood of lines churns through the two files instead
/// of filling the disk.
struct Capped {
    path: PathBuf,
    file: File,
    written: u64,
}

impl Write for Capped {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let overflowing = self.written + buf.len() as u64 > LIMIT;
        if overflowing && self.written > 0 {
            rotate(&self.path);
            if let Some(file) = append(&self.path) {
                self.file = file;
                self.written = 0;
            }
        }
        let count = self.file.write(buf)?;
        self.written += count as u64;
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Passes every record on with [`music::redact`] applied to its message, so neither the terminal
/// nor the file Sonora asks people to attach to a bug report carries a token, an account name or
/// the home folder. This covers the lines other crates write as well as Sonora's own.
struct Redacted(Box<dyn Log>);

impl Log for Redacted {
    fn enabled(&self, metadata: &Metadata) -> bool {
        self.0.enabled(metadata)
    }

    fn log(&self, record: &Record) {
        if !self.0.enabled(record.metadata()) {
            return;
        }
        let text = record.args().to_string();
        match music::redact(&text) {
            Cow::Borrowed(_) => self.0.log(record),
            Cow::Owned(clean) => self.0.log(
                &Record::builder()
                    .args(format_args!("{clean}"))
                    .metadata(record.metadata().clone())
                    .module_path(record.module_path())
                    .file(record.file())
                    .line(record.line())
                    .build(),
            ),
        }
    }

    fn flush(&self) {
        self.0.flush();
    }
}

struct Fan {
    console: Console,
    disk: Logger,
}

impl Log for Fan {
    fn enabled(&self, metadata: &Metadata) -> bool {
        self.console.enabled(metadata) || self.disk.enabled(metadata)
    }

    fn log(&self, record: &Record) {
        self.console.log(record);
        self.disk.log(record);
    }

    fn flush(&self) {
        self.console.flush();
        self.disk.flush();
    }
}

fn open() -> Option<Capped> {
    let path = state::log_file()?;
    fs::create_dir_all(path.parent()?).ok()?;
    trim(&path);

    let outgrown = fs::metadata(&path).is_ok_and(|file| file.len() > LIMIT);
    if outgrown {
        rotate(&path);
    }

    let file = append(&path)?;
    let written = file.metadata().map(|file| file.len()).unwrap_or(0);
    Some(Capped {
        path,
        file,
        written,
    })
}

/// Cuts the log down to its last `SESSIONS - 1` runs, so the run that is starting makes
/// `SESSIONS`. Once the log holds that many, everything in `PREVIOUS` is older, so it goes too.
fn trim(path: &Path) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let marker = format!("] {STARTED} ");
    let starts: Vec<usize> = text
        .match_indices(&marker)
        .map(|(at, _)| text[..at].rfind('\n').map_or(0, |line| line + 1))
        .collect();
    let Some(&keep) = starts
        .len()
        .checked_sub(SESSIONS - 1)
        .and_then(|first| starts.get(first))
    else {
        return;
    };
    if let Some(folder) = path.parent() {
        let _ = fs::remove_file(folder.join(PREVIOUS));
    }
    if keep > 0 {
        let _ = fs::write(path, &text[keep..]);
    }
}

fn append(path: &Path) -> Option<File> {
    OpenOptions::new().create(true).append(true).open(path).ok()
}

/// Moves the file to `PREVIOUS`, dropping what was there, so however much is written the
/// two files together never exceed twice the limit.
fn rotate(path: &Path) {
    let Some(folder) = path.parent() else { return };
    let _ = fs::rename(path, folder.join(PREVIOUS));
}

/// Cuts `text` into lines of at most `limit` bytes without splitting a character, because logcat
/// truncates a longer entry and a backtrace would lose its end. `limit` must be at least 4.
#[cfg(any(target_os = "android", test))]
fn pieces(text: &str, limit: usize) -> Vec<&str> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while rest.len() > limit {
            let cut = (0..=limit)
                .rev()
                .find(|&at| rest.is_char_boundary(at))
                .unwrap_or(limit);
            let (head, tail) = rest.split_at(cut);
            out.push(head);
            rest = tail;
        }
        if !rest.is_empty() {
            out.push(rest);
        }
    }
    out
}

/// Android's system log.
#[cfg(target_os = "android")]
mod logcat {
    use std::ffi::{CStr, CString, c_char, c_int};

    use env_logger::Logger;
    use log::{Level, LevelFilter, Log, Metadata, Record};

    const TAG: &CStr = c"sonora";
    /// Below the limit of a logcat entry, which also has to fit the tag and a header.
    const ENTRY: usize = 4000;

    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    /// Writes records to logcat, with `filter` deciding which ones.
    pub(super) struct Logcat {
        filter: Logger,
    }

    impl Logcat {
        pub(super) fn new(filter: Logger) -> Self {
            Self { filter }
        }

        pub(super) fn filter(&self) -> LevelFilter {
            self.filter.filter()
        }
    }

    impl Log for Logcat {
        fn enabled(&self, metadata: &Metadata) -> bool {
            self.filter.enabled(metadata)
        }

        fn log(&self, record: &Record) {
            if !self.filter.matches(record) {
                return;
            }
            let text = record.args().to_string().replace('\0', " ");
            for piece in super::pieces(&text, ENTRY) {
                let Ok(piece) = CString::new(piece) else {
                    continue;
                };
                // SAFETY: both pointers are NUL-terminated and outlive the call, which copies them.
                unsafe {
                    __android_log_write(priority(record.level()), TAG.as_ptr(), piece.as_ptr());
                }
            }
        }

        fn flush(&self) {}
    }

    /// The `android_LogPriority` value of a level.
    fn priority(level: Level) -> c_int {
        match level {
            Level::Error => 6,
            Level::Warn => 5,
            Level::Info => 4,
            Level::Debug => 3,
            Level::Trace => 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pieces;

    #[test]
    fn short_lines_pass_through() {
        assert_eq!(pieces("one\ntwo", 10), ["one", "two"]);
    }

    #[test]
    fn blank_lines_are_dropped() {
        assert_eq!(pieces("one\n\ntwo\n", 10), ["one", "two"]);
        assert!(pieces("", 10).is_empty());
    }

    #[test]
    fn a_long_line_is_cut_to_the_limit() {
        let text = "a".repeat(25);
        let cut = pieces(&text, 10);
        assert_eq!(
            cut.iter().map(|piece| piece.len()).collect::<Vec<_>>(),
            [10, 10, 5]
        );
        assert_eq!(cut.concat(), text);
    }

    #[test]
    fn a_cut_never_splits_a_character() {
        let text = "aé€😀".repeat(40);
        let cut = pieces(&text, 7);
        assert!(
            cut.iter()
                .all(|piece| piece.len() <= 7 && !piece.is_empty())
        );
        assert_eq!(cut.concat(), text);
    }
}
