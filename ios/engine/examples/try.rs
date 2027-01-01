//! cargo run --release --example try -- folder: starts the engine and stays, for trying it with curl.
fn main() {
    let d = std::ffi::CString::new(std::env::args().nth(1).expect("a folder")).unwrap();
    let p = unsafe { engine::rustemio_engine_start(d.as_ptr()) };
    assert!(!p.is_null());
    println!("{}", unsafe { std::ffi::CStr::from_ptr(p) }.to_str().unwrap());
    std::thread::sleep(std::time::Duration::from_secs(std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(90)));
}
