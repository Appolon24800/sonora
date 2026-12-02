//! Secrets sealed by the Android Keystore, in place of a keychain. Each secret lives in its own
//! file under the app's data folder as `iv || ciphertext`, so a copy of the file opens nothing.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use gpui_mobile::android::jni as gpui_jni;
use jni::{
    jni_sig, jni_str,
    objects::{JByteArray, JValue},
};

/// Installs the Keystore as the place the vault's master key lives.
pub(super) fn credentials() -> Arc<dyn host::Credentials> {
    Arc::new(Keystore)
}

struct Keystore;

impl host::Credentials for Keystore {
    fn read(&self, url: &str) -> Result<Option<Vec<u8>>> {
        let path = sealed(url)?;
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).context("cannot read a sealed secret"),
        };
        // A key the Keystore lost, or a file from another install, leaves nothing to unlock with.
        let plain = kotlin(jni_str!("unseal"), &bytes).context("cannot unseal a secret")?;
        Ok((!plain.is_empty()).then_some(plain))
    }

    fn write(&self, url: &str, secret: &[u8]) -> Result<()> {
        let bytes = kotlin(jni_str!("seal"), secret).context("cannot seal a secret")?;
        let path = sealed(url)?;
        let parent = path.parent().context("a sealed secret has no folder")?;
        std::fs::create_dir_all(parent).context("cannot create the secrets folder")?;
        restrict(parent);
        std::fs::write(&path, bytes).context("cannot write a sealed secret")?;
        restrict(&path);
        Ok(())
    }
}

/// Asks Kotlin's `KeystoreHost` to run `method` on `bytes`. A failure clears the Java exception
/// it left, so the next call does not trip over it.
fn kotlin(method: &jni::strings::JNIStr, bytes: &[u8]) -> Result<Vec<u8>> {
    let answer = gpui_jni::with_env(|env| {
        let mut run = || -> jni::errors::Result<Option<Vec<u8>>> {
            let class = crate::bootstrap::app_class(env, jni_str!("app.sonora.host.KeystoreHost"))?;
            let array = env.byte_array_from_slice(bytes)?;
            let answer = env
                .call_static_method(
                    &class,
                    method,
                    jni_sig!("([B)[B"),
                    &[JValue::Object(&array)],
                )?
                .l()?;
            if answer.is_null() {
                return Ok(None);
            }
            let answer = env.cast_local::<JByteArray>(answer)?;
            Ok(Some(env.convert_byte_array(&answer)?))
        };
        run().map_err(|error| {
            env.exception_clear();
            error.to_string()
        })
    });
    answer
        .map_err(|error| anyhow::anyhow!("keystore: {error}"))?
        .context("the keystore refused")
}

/// The file `url`'s secret is sealed in, with a name that is the same on every launch.
fn sealed(url: &str) -> Result<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").context("the process has no data folder")?;
    let mut name: String = url
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() || c == '-' {
            true => c,
            false => '_',
        })
        .collect();
    // Two URLs can share a name once their punctuation is replaced, so the bytes tell them apart.
    let hash = url.bytes().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    });
    name.push_str(&format!("-{hash:016x}.sealed"));
    Ok(PathBuf::from(data)
        .join("sonora")
        .join("secrets")
        .join(name))
}

/// Leaves a file or folder readable by the app's user alone.
fn restrict(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = match path.is_dir() {
        true => 0o700,
        false => 0o600,
    };
    if let Err(error) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        && error.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("keystore: cannot restrict {}: {error}", path.display());
    }
}
