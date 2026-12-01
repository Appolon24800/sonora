//! The app-private folders that stand in for a desktop home directory. Uses only `std`, so its
//! tests run on x86 even though this crate compiles only for Android.

use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};

/// Only the app's own user may enter these folders.
const PRIVATE: u32 = 0o700;

/// Every folder the process points its environment at.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Folders {
    home: PathBuf,
    config: PathBuf,
    data: PathBuf,
    state: PathBuf,
    runtime: PathBuf,
    /// Android's cache folder itself. The system may empty it, but never removes the folder, so
    /// it also serves as the temporary directory SQLite and `std::env::temp_dir` rely on.
    cache: PathBuf,
    tls: PathBuf,
}

impl Folders {
    /// Lays the folders out inside `Context.getFilesDir` and `Context.getCacheDir`.
    pub(crate) fn inside(files: &Path, cache: &Path) -> Self {
        Self {
            home: files.join("home"),
            config: files.join("config"),
            data: files.join("data"),
            state: files.join("state"),
            runtime: files.join("run"),
            cache: cache.to_path_buf(),
            tls: files.join("tls"),
        }
    }

    /// Creates any folder that is missing. Existing folders and their contents are left alone.
    pub(crate) fn create(&self) -> io::Result<()> {
        let mut builder = DirBuilder::new();
        builder.recursive(true).mode(PRIVATE);
        [
            &self.home,
            &self.config,
            &self.data,
            &self.state,
            &self.runtime,
            &self.cache,
            &self.tls,
        ]
        .into_iter()
        .try_for_each(|folder| builder.create(folder))
    }

    /// The environment that makes the `dirs` crate and temporary files land in these folders.
    pub(crate) fn variables(&self) -> [(&'static str, &Path); 7] {
        [
            ("HOME", &self.home),
            ("XDG_CONFIG_HOME", &self.config),
            ("XDG_DATA_HOME", &self.data),
            ("XDG_STATE_HOME", &self.state),
            ("XDG_CACHE_HOME", &self.cache),
            ("XDG_RUNTIME_DIR", &self.runtime),
            ("TMPDIR", &self.cache),
        ]
    }

    /// Where the exported system certificates are written.
    pub(crate) fn root_bundle(&self) -> PathBuf {
        self.tls.join("system-roots.pem")
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("sonora-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        path
    }

    #[test]
    fn every_variable_is_absolute_and_inside_the_app() {
        let folders = Folders::inside(
            Path::new("/data/user/0/app.sonora/files"),
            Path::new("/data/user/0/app.sonora/cache"),
        );
        for (name, path) in folders.variables() {
            assert!(path.is_absolute(), "{name} must be absolute");
            assert!(path.starts_with("/data/user/0/app.sonora"), "{name}");
        }
    }

    #[test]
    fn durable_folders_stay_out_of_the_cache() {
        let folders = Folders::inside(Path::new("/app/files"), Path::new("/app/cache"));
        for (name, path) in folders.variables() {
            let cached = matches!(name, "XDG_CACHE_HOME" | "TMPDIR");
            assert_eq!(path.starts_with("/app/cache"), cached, "{name}");
        }
        assert!(folders.root_bundle().starts_with("/app/files"));
    }

    #[test]
    fn create_is_private_and_repeatable() {
        let root = scratch("folders");
        let folders = Folders::inside(&root.join("files"), &root.join("cache"));
        folders.create().unwrap();
        let kept = root.join("files/data/state.sqlite");
        fs::write(&kept, b"kept").unwrap();
        folders.create().unwrap();

        assert_eq!(fs::read(&kept).unwrap(), b"kept");
        for (name, path) in folders.variables() {
            let mode = fs::metadata(path).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "{name} is open to other users");
        }
        fs::remove_dir_all(root).unwrap();
    }
}
