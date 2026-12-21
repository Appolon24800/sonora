//! The questions startup asks the JVM.

use std::path::PathBuf;

use jni::errors::{Error, Result};
use jni::objects::{JByteArray, JObject, JString, JValue};
use jni::{Env, jni_sig, jni_str};

use super::roots;

/// Local references one certificate needs while it is read.
const CERTIFICATE_FRAME: usize = 8;

/// `Context.getFilesDir` and `Context.getCacheDir`, as absolute paths.
pub(super) fn private_folders(env: &mut Env, context: &JObject) -> Result<(PathBuf, PathBuf)> {
    let files = env
        .call_method(
            context,
            jni_str!("getFilesDir"),
            jni_sig!(() -> java.io.File),
            &[],
        )?
        .l()?;
    let cache = env
        .call_method(
            context,
            jni_str!("getCacheDir"),
            jni_sig!(() -> java.io.File),
            &[],
        )?
        .l()?;
    Ok((absolute(env, &files)?, absolute(env, &cache)?))
}

/// `Configuration.smallestScreenWidthDp` and `Configuration.uiMode`, read from the application
/// context so that no Activity has to exist yet.
pub(super) fn screen(env: &mut Env, context: &JObject) -> Result<(i32, i32)> {
    let resources = env
        .call_method(
            context,
            jni_str!("getResources"),
            jni_sig!(() -> android.content.res.Resources),
            &[],
        )?
        .l()?;
    let configuration = env
        .call_method(
            &resources,
            jni_str!("getConfiguration"),
            jni_sig!(() -> android.content.res.Configuration),
            &[],
        )?
        .l()?;
    let width = env
        .get_field(
            &configuration,
            jni_str!("smallestScreenWidthDp"),
            jni_sig!(jint),
        )?
        .i()?;
    let mode = env
        .get_field(&configuration, jni_str!("uiMode"), jni_sig!(jint))?
        .i()?;
    Ok((width, mode))
}

/// The DER of every system certificate Android currently trusts. `AndroidCAStore` already reads
/// the updatable store on Android 14 and later, and leaves out roots the user disabled.
pub(super) fn system_roots(env: &mut Env) -> Result<Vec<Vec<u8>>> {
    let name = env.new_string("AndroidCAStore")?;
    let store = env
        .call_static_method(
            jni_str!("java/security/KeyStore"),
            jni_str!("getInstance"),
            jni_sig!((JString) -> java.security.KeyStore),
            &[JValue::from(&name)],
        )?
        .l()?;
    let nothing = JObject::null();
    env.call_method(
        &store,
        jni_str!("load"),
        jni_sig!((java.io.InputStream, char[]) -> void),
        &[JValue::from(&nothing), JValue::from(&nothing)],
    )?
    .v()?;
    let aliases = env
        .call_method(
            &store,
            jni_str!("aliases"),
            jni_sig!(() -> java.util.Enumeration),
            &[],
        )?
        .l()?;

    let mut certificates = Vec::new();
    while env
        .call_method(
            &aliases,
            jni_str!("hasMoreElements"),
            jni_sig!(() -> jboolean),
            &[],
        )?
        .z()?
    {
        // A frame per certificate keeps a store of any size inside the local reference table.
        let der = env.with_local_frame(CERTIFICATE_FRAME, |env| -> Result<Option<Vec<u8>>> {
            certificate(env, &store, &aliases)
        })?;
        certificates.extend(der);
    }
    Ok(certificates)
}

/// Reads the next alias, returning its certificate unless the user installed it.
fn certificate(env: &mut Env, store: &JObject, aliases: &JObject) -> Result<Option<Vec<u8>>> {
    let alias = env
        .call_method(
            aliases,
            jni_str!("nextElement"),
            jni_sig!(() -> java.lang.Object),
            &[],
        )?
        .l()?;
    let alias = env.cast_local::<JString>(alias)?;
    if !roots::is_system(&alias.try_to_string(env)?) {
        return Ok(None);
    }
    let certificate = env
        .call_method(
            store,
            jni_str!("getCertificate"),
            jni_sig!((JString) -> java.security.cert.Certificate),
            &[JValue::from(&alias)],
        )?
        .l()?;
    if certificate.is_null() {
        return Ok(None);
    }
    let encoded = env
        .call_method(
            &certificate,
            jni_str!("getEncoded"),
            jni_sig!(() -> byte[]),
            &[],
        )?
        .l()?;
    let encoded = env.cast_local::<JByteArray>(encoded)?;
    env.convert_byte_array(&encoded).map(Some)
}

/// `File.getAbsolutePath`, refusing the null a failed `Context` call returns.
fn absolute(env: &mut Env, file: &JObject) -> Result<PathBuf> {
    if file.is_null() {
        return Err(Error::NullPtr("the app folder"));
    }
    let path = env
        .call_method(
            file,
            jni_str!("getAbsolutePath"),
            jni_sig!(() -> JString),
            &[],
        )?
        .l()?;
    let path = env.cast_local::<JString>(path)?;
    Ok(PathBuf::from(path.try_to_string(env)?))
}
