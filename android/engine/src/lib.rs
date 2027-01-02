//! What the app calls of the engine. Everything else goes over the engine's own address on the device.
#![cfg(target_os = "android")]
use jni::{EnvUnowned, errors::ThrowRuntimeExAndDefault, objects::{JClass, JObject, JString}};

/// Starts the engine with a folder that it may empty; its address, or an empty text.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_sankar0_rustemio_Native_start<'l>(mut env: EnvUnowned<'l>, _c: JClass<'l>, context: JObject<'l>, dir: JString<'l>) -> JString<'l> {
    env.with_env(|env| -> jni::errors::Result<JString<'l>> {
        // Certificates are checked by the system, which has to be known before anything is asked of the net.
        rustls_platform_verifier::android::init_with_env(env, context)?;
        let dir = dir.to_string();
        speak();
        // Libraries that look for the folder of a user find the app's own; nothing else of the engine runs yet.
        unsafe { std::env::set_var("HOME", &dir) };
        let dir = std::ffi::CString::new(dir).unwrap_or_default();
        let p = unsafe { engine::rustemio_engine_start(dir.as_ptr()) };
        let s = if p.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned() };
        env.new_string(s)
    }).resolve::<ThrowRuntimeExAndDefault>()
}

/// What the engine says of its troubles goes to the system's log, where there is no terminal.
fn speak() {
    use std::io::BufRead;
    unsafe {
        let mut p = [0; 2];
        if libc::pipe(p.as_mut_ptr()) != 0 { return }
        libc::dup2(p[1], 2);
        libc::close(p[1]);
        let r = <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(p[0]);
        std::thread::spawn(move || for l in std::io::BufReader::new(r).lines() {
            let Ok(l) = l else { return };
            if let Ok(l) = std::ffi::CString::new(l) { __android_log_write(4, c"rustemio".as_ptr(), l.as_ptr()); }
        });
    }
}
#[link(name = "log")]
unsafe extern "C" { fn __android_log_write(level: i32, tag: *const std::ffi::c_char, text: *const std::ffi::c_char) -> i32; }
