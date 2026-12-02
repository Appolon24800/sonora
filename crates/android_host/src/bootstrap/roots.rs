//! Android's trusted certificates, in the form `rustls-native-certs` reads. reqwest 0.13 asks the
//! JVM directly, but librespot and the websocket clients load roots from these variables. Uses
//! only `std`, so its tests run on x86 even though this crate compiles only for Android.

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

/// The certificate folders, newest first. Android 14 and later update the first through Google
/// Play, and it replaces the second rather than adding to it, so a root removed from the updatable
/// store must not come back from the older one.
pub(crate) const STORES: [&str; 2] = [
    "/apex/com.android.conscrypt/cacerts",
    "/system/etc/security/cacerts",
];

/// How `AndroidCAStore` names a certificate that shipped with the system. Certificates the user
/// installed are `user:` and, as for any app without a network security config, are not trusted.
const SYSTEM_ALIAS: &str = "system:";
const PEM_LINE: usize = 64;
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Where TLS clients that read the environment find their roots.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Trust {
    /// The certificates exported from `AndroidCAStore`, which honors roots the user disabled.
    Bundle(PathBuf),
    /// The newest certificate folder, used when the export failed.
    Directory(PathBuf),
    /// No store was found, so these clients refuse every connection.
    Missing,
}

impl Trust {
    /// Prefers the exported `bundle`, then the first of `stores` that holds any certificate.
    pub(crate) fn choose(bundle: Option<PathBuf>, stores: &[&Path]) -> Self {
        if let Some(bundle) = bundle {
            return Self::Bundle(bundle);
        }
        stores
            .iter()
            .find(|store| populated(store))
            .map_or(Self::Missing, |store| Self::Directory(store.to_path_buf()))
    }

    /// The two variables to set, or to clear when `None`. Both are always decided, because
    /// `rustls-native-certs` would read a leftover one as well.
    pub(crate) fn variables(&self) -> [(&'static str, Option<&Path>); 2] {
        let (file, directory) = match self {
            Self::Bundle(path) => (Some(path.as_path()), None),
            Self::Directory(path) => (None, Some(path.as_path())),
            Self::Missing => (None, None),
        };
        [("SSL_CERT_FILE", file), ("SSL_CERT_DIR", directory)]
    }
}

/// Whether an `AndroidCAStore` alias names a certificate that shipped with the system.
pub(crate) fn is_system(alias: &str) -> bool {
    alias.starts_with(SYSTEM_ALIAS)
}

/// Encodes DER certificates as one PEM file.
pub(crate) fn bundle<'a>(certificates: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut out = String::new();
    for der in certificates {
        out.push_str("-----BEGIN CERTIFICATE-----\n");
        let encoded = base64(der);
        for line in encoded.as_bytes().chunks(PEM_LINE) {
            out.extend(line.iter().copied().map(char::from));
            out.push('\n');
        }
        out.push_str("-----END CERTIFICATE-----\n");
    }
    out
}

/// Keeps an identical bundle in place. Otherwise replaces it in one step, so a process killed
/// midway leaves the previous file whole.
pub(crate) fn write(path: &Path, text: &str) -> io::Result<()> {
    if matches!(fs::read(path), Ok(existing) if existing == text.as_bytes()) {
        return Ok(());
    }
    let partial = path.with_extension("partial");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&partial)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(partial, path)
}

/// Whether `folder` can be read and holds at least one file.
fn populated(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some())
}

/// Standard base64 with padding.
fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let group = chunk
            .iter()
            .fold(0u32, |group, &byte| (group << 8) | u32::from(byte))
            << (8 * (3 - chunk.len()));
        for index in 0..4 {
            match index <= chunk.len() {
                true => {
                    let sextet = (group >> (18 - 6 * index)) & 0x3f;
                    out.push(char::from(BASE64[sextet as usize]));
                }
                false => out.push('='),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("sonora-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn base64_matches_the_rfc_vectors() {
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(plain.as_bytes()), encoded);
        }
    }

    #[test]
    fn bundle_frames_each_certificate_in_short_lines() {
        let long = [7u8; 100];
        let short = [1u8, 2, 3];
        let text = bundle([long.as_slice(), short.as_slice()]);

        assert_eq!(text.matches("-----BEGIN CERTIFICATE-----\n").count(), 2);
        assert_eq!(text.matches("-----END CERTIFICATE-----\n").count(), 2);
        assert!(
            text.lines()
                .all(|line| line.len() <= PEM_LINE || line.starts_with("-----"))
        );
        assert!(text.ends_with("-----END CERTIFICATE-----\n"));
    }

    #[test]
    fn only_system_aliases_are_trusted() {
        assert!(is_system("system:9a5ba575.0"));
        assert!(!is_system("user:9a5ba575.0"));
        assert!(!is_system("9a5ba575.0"));
    }

    #[test]
    fn the_bundle_wins_and_clears_the_folder() {
        let trust = Trust::choose(Some(PathBuf::from("/app/roots.pem")), &[]);
        assert_eq!(
            trust.variables(),
            [
                ("SSL_CERT_FILE", Some(Path::new("/app/roots.pem"))),
                ("SSL_CERT_DIR", None),
            ]
        );
    }

    #[test]
    fn the_updatable_store_replaces_the_older_one() {
        let root = scratch("stores");
        let (updatable, system) = (root.join("updatable"), root.join("system"));
        fs::create_dir_all(&updatable).unwrap();
        fs::create_dir_all(&system).unwrap();
        fs::write(updatable.join("a.0"), "new").unwrap();
        fs::write(system.join("b.0"), "old").unwrap();

        let trust = Trust::choose(None, &[&updatable, &system]);
        assert_eq!(trust, Trust::Directory(updatable.clone()));
        assert_eq!(
            trust.variables(),
            [
                ("SSL_CERT_FILE", None),
                ("SSL_CERT_DIR", Some(updatable.as_path())),
            ]
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_empty_or_missing_store_falls_through() {
        let root = scratch("fallback");
        let (empty, system) = (root.join("empty"), root.join("system"));
        fs::create_dir_all(&empty).unwrap();
        fs::create_dir_all(&system).unwrap();
        fs::write(system.join("b.0"), "old").unwrap();
        let missing = root.join("missing");

        assert_eq!(
            Trust::choose(None, &[&missing, &empty, &system]),
            Trust::Directory(system.clone())
        );
        assert_eq!(Trust::choose(None, &[&missing, &empty]), Trust::Missing);
        assert_eq!(
            Trust::Missing.variables(),
            [("SSL_CERT_FILE", None), ("SSL_CERT_DIR", None)]
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn write_replaces_the_file_privately() {
        use std::os::unix::fs::PermissionsExt as _;

        let root = scratch("write");
        let path = root.join("roots.pem");
        write(&path, "first").unwrap();
        write(&path, "second").unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        assert!(!path.with_extension("partial").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
