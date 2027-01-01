//! stremio:// links, as the add-on sites use them for "Install": Windows hands them to this app while the setting is on.
//! What had them before is written beside our entry and gets them back.
use windows::{Win32::{System::Registry::*, UI::Shell::*}, core::*};

const ROOT: &str = "Software\\Classes\\stremio";
const STREMIO5: &str = "Software\\Classes\\Stremio5.Url";
const OPEN: &str = "\\shell\\open\\command";
const BEFORE: &str = "RustemioBefore";

fn get(key: &str, name: &str) -> Option<String> {
    let mut b = [0u16; 2048];
    let mut n = size_of_val(&b) as u32;
    let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.is_ok();
    ok.then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
}
fn set(key: &str, name: &str, v: &str) {
    let w: Vec<u16> = v.encode_utf16().chain([0]).collect();
    let e = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(w.as_ptr() as _), w.len() as u32 * 2) };
    if e.is_err() { eprintln!("links: {key} {e:?}"); }
}
fn ours(cmd: &str) -> bool { cmd.to_lowercase().contains("rustemio.exe") }
fn notify_shell() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None); }
}
fn claim(root: &str, exe: &str) {
    let open = &format!("{root}{OPEN}");
    let icon = &format!("{root}\\DefaultIcon");
    let mine = format!("\"{exe}\" \"%1\"");
    let now = get(open, "");
    if now.as_ref() == Some(&mine) { return }
    if let Some(b) = now.filter(|c| !ours(c) && !c.is_empty()) { set(open, BEFORE, &b); }
    set(root, "", "URL:Rustemio Protocol");
    set(root, "URL Protocol", "");
    set(icon, "", &format!("\"{exe}\",0"));
    set(open, "", &mine);
    notify_shell();
}
fn release(root: &str) {
    let open = &format!("{root}{OPEN}");
    if !get(open, "").is_some_and(|c| ours(&c)) { return }
    unsafe {
        match get(open, BEFORE) {
            Some(b) => { set(open, "", &b); let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(open), &HSTRING::from(BEFORE)); }
            None => { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(root)); }
        }
    }
    notify_shell();
}
/// Test runs and copies with a data folder of their own leave the system alone.
pub fn apply(on: bool) {
    if std::env::var_os("RUSTEMIO_TEST").is_some() || std::env::var_os("RUSTEMIO_DATA").is_some() { return }
    if !on {
        release(ROOT);
        release(STREMIO5);
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let s = exe.display().to_string();
        claim(ROOT, &s);
        // Stremio 5 registers a ProgID (`Stremio5.Url`) that Windows 11 UserChoiceLatest can point to.
        if get(&format!("{STREMIO5}{OPEN}"), "").is_some() { claim(STREMIO5, &s); }
    }
}
/// What a link points at.
#[derive(Debug, PartialEq)]
pub enum Link { Addon(String), Title { ty: String, id: String, video: Option<String> }, Nothing }
pub fn read(s: &str) -> Link {
    let s = s.trim().trim_matches('"');
    let rest = if s.len() < 4000 && s.get(..10).is_some_and(|p| p.eq_ignore_ascii_case("stremio://")) { &s[10..] } else { return Link::Nothing };
    if rest.split(['?', '#']).next().unwrap_or("").ends_with("manifest.json") { return Link::Addon(s.into()) }
    let clean = |p: &str| url::form_urlencoded::parse(format!("x={}", p.replace('+', "%2B")).as_bytes()).next().map(|x| x.1.into_owned()).unwrap_or_default();
    let p: Vec<String> = rest.split(['?', '#']).next().unwrap_or("").split('/').filter(|p| !p.is_empty()).map(clean).collect();
    match p.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["detail", ty, id] => Link::Title { ty: ty.into(), id: id.into(), video: None },
        ["detail", ty, id, v, ..] => Link::Title { ty: ty.into(), id: id.into(), video: Some(v.into()).filter(|v| v != id) },
        _ => Link::Nothing,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// On a made-up kind of link, so real ones stay untouched.
    #[test]
    fn taken_and_given_back() {
        let root = "Software\\Classes\\rustemio-selftest";
        let open = &format!("{root}{OPEN}");
        claim(root, "C:\\a b\\rustemio.exe");
        assert_eq!(get(open, "").unwrap(), "\"C:\\a b\\rustemio.exe\" \"%1\"");
        release(root);
        assert_eq!(get(root, "URL Protocol"), None);
        set(open, "", "stremio.exe %1");
        claim(root, "C:\\rustemio.exe");
        claim(root, "D:\\rustemio.exe");
        assert_eq!(get(open, BEFORE).unwrap(), "stremio.exe %1");
        release(root);
        assert_eq!((get(open, "").unwrap().as_str(), get(open, BEFORE)), ("stremio.exe %1", None));
        release(root);
        assert!(get(open, "").is_some());
        unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(root)); }
    }
    #[test]
    fn kinds() {
        assert_eq!(read("stremio://a.b/x%7Cy/manifest.json"), Link::Addon("stremio://a.b/x%7Cy/manifest.json".into()));
        assert_eq!(read("stremio:///detail/series/tt1/tt1%3A1%3A2"), Link::Title { ty: "series".into(), id: "tt1".into(), video: Some("tt1:1:2".into()) });
        assert_eq!(read("stremio:///detail/movie/tt1/tt1"), Link::Title { ty: "movie".into(), id: "tt1".into(), video: None });
        assert_eq!(read("https://a.b/manifest.json"), Link::Nothing);
        assert_eq!(read("stremio:///board"), Link::Nothing);
    }
}
