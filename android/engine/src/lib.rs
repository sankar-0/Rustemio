//! What the app calls of the engine. Everything else goes over the engine's own address on the device.
#![cfg(target_os = "android")]
use jni::{EnvUnowned, errors::ThrowRuntimeExAndDefault, objects::{JClass, JObject, JString}};

/// Starts the engine with a folder that it may empty; its address, or an empty text.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_sankar0_rustemio_Native_start<'l>(mut env: EnvUnowned<'l>, _c: JClass<'l>, context: JObject<'l>, dir: JString<'l>) -> JString<'l> {
    env.with_env(|env| -> jni::errors::Result<JString<'l>> {
        // Certificates are checked by the system, which has to be known before anything is asked of the net.
        rustls_platform_verifier::android::init_with_env(env, context)?;
        let dir = std::ffi::CString::new(dir.to_string()).unwrap_or_default();
        let p = unsafe { engine::rustemio_engine_start(dir.as_ptr()) };
        let s = if p.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned() };
        env.new_string(s)
    }).resolve::<ThrowRuntimeExAndDefault>()
}
