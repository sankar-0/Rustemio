#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod about; mod addons; mod ai;
mod beat; mod app; mod ar; mod css;
mod cue; mod design; mod discord; mod env; mod extra; mod fit; mod friends; mod gfx; mod glass; mod icons; mod img; mod index;
mod inside; mod lang; mod links; mod logos; mod mdblist; mod model; mod motion;
mod avatars; mod mpv; mod pages; mod party; mod player; mod race; mod reader; mod relay; mod said;
mod search; mod server; mod skip; mod studio; mod subs; mod update; mod views; mod webparty;

use app::*;
use std::{cell::RefCell, sync::atomic::Ordering, time::{Duration, Instant}};
use windows::{
    Win32::{
        Foundation::*, Graphics::{Dwm::*, Gdi::*},
        System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Power::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
    core::*,
};

enum In { Move(f32, f32), Down(f32, f32), Up(f32, f32), Wheel(f32), Key(VIRTUAL_KEY, bool), Char(char), Size, Back, Minimized, Leave, Link(String) }
thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static Q: RefCell<Vec<In>> = const { RefCell::new(vec![]) };
}

pub fn open_url(u: &str) {
    if u.starts_with("http://") || u.starts_with("https://") { unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(u), None, None, SW_SHOWNORMAL); } }
}
pub fn open_folder(p: &std::path::Path) { unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(p.as_os_str()), None, None, SW_SHOWNORMAL); } }
/// A text file, in an editor: what is set for .css may be a browser, or nothing.
pub fn open_text(p: &std::path::Path) { unsafe { ShellExecuteW(None, w!("open"), w!("notepad.exe"), &HSTRING::from(format!("\"{}\"", p.display())), None, SW_SHOWNORMAL); } }
pub fn on_top(a: &App) {
    let z = if a.cfg.on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe { let _ = SetWindowPos(a.hwnd, Some(z), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
}
/// Puts text on the clipboard.
pub fn copy_text(s: &str) -> bool {
    use windows::Win32::System::{DataExchange::*, Memory::*};
    let w: Vec<u16> = s.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(None).is_err() { return false }
        let _ = EmptyClipboard();
        let done = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2).ok().and_then(|m| {
            let p = GlobalLock(m) as *mut u16;
            if p.is_null() { return None }
            std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
            let _ = GlobalUnlock(m);
            SetClipboardData(13, Some(HANDLE(m.0))).ok()
        }).is_some();
        let _ = CloseClipboard();
        done
    }
}
pub fn clipboard() -> String {
    unsafe {
        if OpenClipboard(None).is_err() { return String::new() }
        let s = GetClipboardData(13).ok().map(|h| {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            let s = if p.is_null() { String::new() } else { PCWSTR(p).to_string().unwrap_or_default() };
            let _ = GlobalUnlock(g);
            s
        }).unwrap_or_default();
        let _ = CloseClipboard();
        s
    }
}
fn client(h: HWND) -> (u32, u32) { let mut c = RECT::default(); unsafe { let _ = GetClientRect(h, &mut c); } (c.right as u32, c.bottom as u32) }
fn scale(h: HWND, cfg: &Cfg) -> f32 { unsafe { GetDpiForWindow(h) as f32 / 96. * cfg.scale as f32 / 100. } }
pub fn rescale(a: &mut App) {
    let (w, h) = client(a.hwnd);
    if w == 0 || h == 0 { return }
    let s = scale(a.hwnd, &a.cfg);
    if let Err(e) = a.g.resize(w, h, s) { eprintln!("resize: {e}"); }
    unsafe { let _ = SetWindowPos(a.video, None, 0, 0, w as i32, h as i32, SWP_NOZORDER | SWP_NOACTIVATE); }
    a.dirty = true;
}
pub fn apply_theme(a: &mut App) {
    let p = gfx::theme(&a.cfg.theme);
    let bgr = (p.bg & 255) << 16 | p.bg & 0xff00 | p.bg >> 16;
    let dark = BOOL((p.id != "light") as i32);
    unsafe {
        let _ = DwmSetWindowAttribute(a.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(a.hwnd, DWMWA_CAPTION_COLOR, &bgr as *const _ as _, 4);
    }
    a.dirty = true;
}
pub fn show_video(a: &mut App, on: bool) {
    unsafe {
        let _ = ShowWindow(a.video, if on { SW_SHOWNA } else { SW_HIDE });
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
}
pub fn toggle_fullscreen(a: &mut App) {
    unsafe {
        let style = GetWindowLongPtrW(a.hwnd, GWL_STYLE);
        let frame = WS_OVERLAPPEDWINDOW.0 as isize;
        if let Some(p) = a.fullscreen.take() {
            SetWindowLongPtrW(a.hwnd, GWL_STYLE, style | frame);
            let _ = SetWindowPlacement(a.hwnd, &p);
            let _ = SetWindowPos(a.hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
        } else {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let _ = GetWindowPlacement(a.hwnd, &mut p);
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(a.hwnd, MONITOR_DEFAULTTONEAREST), &mut m);
            a.fullscreen = Some(p);
            SetWindowLongPtrW(a.hwnd, GWL_STYLE, style & !frame);
            let q = m.rcMonitor;
            let _ = SetWindowPos(a.hwnd, None, q.left, q.top, q.right - q.left, q.bottom - q.top, SWP_NOZORDER | SWP_FRAMECHANGED);
        }
    }
    rescale(a);
}

/// Applies queued input, advances state and draws if anything changed. Returns whether to keep animating.
fn pump() -> bool {
    static PERF: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("RUSTEMIO_PERF").is_some());
    let at = Instant::now();
    let busy = APP.with(|slot| {
        let Ok(mut slot) = slot.try_borrow_mut() else { return false };
        let Some(a) = slot.as_mut() else { return false };
        let k = 1. / a.g.scale;
        for i in Q.with(|q| std::mem::take(&mut *q.borrow_mut())) {
            match i {
                In::Move(x, y) => a.mouse_move((x * k, y * k)),
                In::Down(x, y) => { a.mouse = (x * k, y * k); a.mouse_down((x * k, y * k)) }
                In::Up(x, y) => a.mouse_up((x * k, y * k)),
                In::Wheel(d) => { a.wheel += d; a.dirty = true }
                In::Key(v, c) => a.key(v, c),
                In::Char(c) => a.char(c),
                In::Size => rescale(a),
                In::Back => a.back(),
                In::Link(s) => a.open_link(&s),
                In::Leave => { a.mouse = (-1., -1.); a.dirty = true }
                In::Minimized => if a.core.read().ctx.profile.settings.pause_on_minimize && !a.party_on() && let Some(m) = &a.mpv { m.set("pause", "yes") },
            }
        }
        if std::mem::take(&mut a.want_full) && a.fullscreen.is_none() { toggle_fullscreen(a); }
        a.tick();
        // Windows asks for the pointer's shape only when the mouse moves, so a still one has to be put away here.
        let hide = a.cursor_hidden();
        if std::mem::replace(&mut a.no_cursor, hide) != hide {
            let (mut p, mut over) = (POINT::default(), HWND::default());
            unsafe {
                if GetCursorPos(&mut p).is_ok() { over = WindowFromPoint(p); }
                if over == a.hwnd || IsChild(a.hwnd, over).as_bool() { SetCursor(if hide { None } else { LoadCursorW(None, IDC_ARROW).ok() }); }
            }
        }
        let visible = unsafe { !IsIconic(a.hwnd).as_bool() };
        if visible && (a.dirty || a.animating) && let Err(e) = a.draw() { eprintln!("draw: {e}"); a.animating = false; }
        visible && (a.animating || a.dirty)
    });
    if *PERF && at.elapsed().as_millis() > 16 { eprintln!("ui frame {} ms", at.elapsed().as_millis()); }
    busy
}

extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let push = |i: In| Q.with(|q| q.borrow_mut().push(i));
    let (x, y) = ((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32);
    unsafe {
        match m {
            WM_MOUSEMOVE => {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                push(In::Move(x, y))
            }
            // Scripted tests post mouse messages while the real pointer is elsewhere.
            WM_MOUSELEAVE_ => if std::env::var_os("RUSTEMIO_TEST").is_none() { push(In::Leave) },
            WM_LBUTTONDOWN => { SetCapture(h); push(In::Down(x, y)) }
            WM_LBUTTONUP => { let _ = ReleaseCapture(); push(In::Up(x, y)) }
            WM_MOUSEWHEEL => push(In::Wheel((w.0 >> 16) as i16 as f32 / 120.)),
            WM_XBUTTONUP => push(In::Back),
            WM_KEYDOWN => push(In::Key(VIRTUAL_KEY(w.0 as u16), GetKeyState(VK_CONTROL.0 as i32) < 0)),
            WM_CHAR => if let Some(c) = char::from_u32(w.0 as u32) { push(In::Char(c)) },
            WM_SIZE => {
                if w.0 as u32 == SIZE_MINIMIZED { push(In::Minimized) } else { push(In::Size) }
                pump();
            }
            WM_DPICHANGED => {
                let q = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, q.left, q.top, q.right - q.left, q.bottom - q.top, SWP_NOZORDER | SWP_NOACTIVATE);
                push(In::Size);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_TIMER | WM_APP => {}
            WM_COPYDATA => {
                let d = &*(l.0 as *const COPYDATASTRUCT);
                if d.dwData == LINK && d.cbData < 9000 && !d.lpData.is_null() { push(In::Link(String::from_utf8_lossy(std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize)).into_owned())); }
                return LRESULT(1);
            }
            WM_GETMINMAXINFO => { (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 940, y: 600 }; return LRESULT(0) }
            WM_SETCURSOR if l.0 & 0xffff == HTCLIENT as isize => {
                let (hide, hand) = APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| (a.cursor_hidden(), a.over_hit()))).unwrap_or_default());
                SetCursor(if hide { None } else { LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).ok() });
                return LRESULT(1);
            }
            // Not destroyed here: the player's own window lies in it, and both would wait for each other without end.
            WM_CLOSE => { let _ = ShowWindow(h, SW_HIDE); PostQuitMessage(0); return LRESULT(0) }
            WM_DESTROY => { PostQuitMessage(0); return LRESULT(0) }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
#[allow(non_upper_case_globals)]
const WM_MOUSELEAVE_: u32 = 0x02A3;
/// Marks a link handed over by a second launch.
const LINK: usize = 0x5255_5354;

fn main() -> Result<()> {
    let t0 = Instant::now();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("Rustemio");
        let link = std::env::args().nth(1).filter(|a| a.starts_with("stremio:"));
        // Second launch: bring the first window forward instead of sharing its data files.
        if std::env::var_os("RUSTEMIO_DATA").is_none() && let Ok(old) = FindWindowW(class, None) {
            if IsIconic(old).as_bool() { let _ = ShowWindow(old, SW_RESTORE); }
            let _ = SetForegroundWindow(old);
            if let Some(l) = &link {
                let d = COPYDATASTRUCT { dwData: LINK, cbData: l.len() as u32, lpData: l.as_ptr() as _ };
                SendMessageW(old, WM_COPYDATA, None, Some(LPARAM(&d as *const _ as isize)));
            }
            return Ok(());
        }
        let icon = LoadImageW(None, &HSTRING::from(env::exe_dir().join("rustemio.ico").as_os_str()), IMAGE_ICON, 0, 0, LR_LOADFROMFILE | LR_DEFAULTSIZE).map(|h| HICON(h.0)).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: class, hIcon: icon, ..Default::default() });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW_), hInstance: inst, lpszClassName: w!("RustemioVideo"), hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() });
        let mut cfg: Cfg = env::load("rustemio").ok().flatten().unwrap_or_default();
        // The interface starts in English since 0.2.1. Whoever used it before without choosing a language had Arabic, and keeps it.
        let saved: Option<serde_json::Value> = env::load("rustemio").ok().flatten();
        let used = saved.is_some() || std::fs::read_dir(env::DATA.join("http")).is_ok_and(|mut d| d.next().is_some());
        if used && saved.as_ref().is_none_or(|v| v.get("lang").is_none()) { cfg.lang = "ar".into(); }
        if used && cfg.lang == "ar" && saved.as_ref().is_none_or(|v| v.get("arabic").is_none()) { cfg.arabic = true; }
        if saved.is_none() { env::store("rustemio", serde_json::to_vec_pretty(&cfg).ok()); }
        lang::set(cfg.lang == "en");
        let dpi = GetDpiForSystem() as i32;
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let (ww, wh) = ((1360 * dpi / 96).min(sw * 95 / 100), (820 * dpi / 96).min(sh * 90 / 100));
        // Test runs stay off the screen and leave the keyboard alone.
        let quiet = std::env::var_os("RUSTEMIO_TEST").is_some();
        let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, class, w!("Rustemio"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, if quiet { -6000 } else { (sw - ww) / 2 }, (sh - wh) / 2, ww, wh, None, None, Some(inst), None)?;
        // The taskbar and docks enlarge whatever they are given, so both icons are handed over large.
        for (kind, px) in [(ICON_BIG, 256), (ICON_SMALL, 128)] { if let Ok(i) = LoadImageW(None, &HSTRING::from(env::exe_dir().join("rustemio.ico").as_os_str()), IMAGE_ICON, px, px, LR_LOADFROMFILE) { SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(i.0 as isize))); } }
        // Disabled: mouse and keyboard always go to the main window.
        let video = CreateWindowExW(WINDOW_EX_STYLE(0), w!("RustemioVideo"), None, WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS, 0, 0, 16, 16, Some(hwnd), None, Some(inst), None)?;
        env::HWND_MAIN.store(hwnd.0 as isize, Ordering::Relaxed);
        let (w, h) = client(hwnd);
        let g = gfx::Gfx::new(hwnd, w, h, scale(hwnd, &cfg))?;
        let mut a = App::new(hwnd, video, g, cfg);
        a.load_font();
        a.server.cache_gb = a.cfg.cache_gb;
        // Ready before the first click.
        if a.cfg.torrents { let _ = a.server.ensure(a.cfg.torrent); }
        apply_theme(&mut a);
        match a.cfg.start { 1 => a.page = Page::Discover, 2 => a.page = Page::Library, _ => {} }
        links::apply(a.cfg.links);
        APP.with(|s| *s.borrow_mut() = Some(a));
        if let Some(l) = link { Q.with(|q| q.borrow_mut().push(In::Link(l))); }
        Q.with(|q| q.borrow_mut().push(In::Size));
        pump();
        let (open, top) = APP.with(|s| s.borrow().as_ref().map(|a| (a.cfg.open, a.cfg.on_top)).unwrap_or_default());
        let _ = ShowWindow(hwnd, if quiet { SW_SHOWNOACTIVATE } else if open == 1 { SW_SHOWMAXIMIZED } else { SW_SHOW });
        APP.with(|s| if let Some(a) = s.borrow_mut().as_mut() { if open == 2 { a.want_full = true; } if top { on_top(a); } });
        eprintln!("window ready in {} ms", t0.elapsed().as_millis());
        SetTimer(Some(hwnd), 1, 200, None);
        let mut msg = MSG::default();
        let mut busy = true;
        'run: loop {
            if !busy { let _ = MsgWaitForMultipleObjects(None, false, 1000, QS_ALLINPUT); }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT { break 'run }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            APP.with(|a| if let Some(a) = a.borrow_mut().as_mut() { a.shift = GetKeyState(VK_SHIFT.0 as i32) < 0; a.active = GetForegroundWindow() == hwnd || std::env::var_os("RUSTEMIO_TEST").is_some(); });
            let t = Instant::now();
            busy = pump();
            // Present(1) paces us; this guards the case where it does not (occluded window).
            if busy && t.elapsed() < Duration::from_millis(3) { std::thread::sleep(Duration::from_millis(5)); }
        }
    }
    // The player may wait for the window that has just gone, for ever. Without this the app stayed on unseen, and kept
    // its files from being replaced by an update.
    std::thread::spawn(|| { std::thread::sleep(Duration::from_secs(4)); eprintln!("ended the hard way"); end() });
    APP.with(|a| if let Some(mut a) = a.borrow_mut().take() { a.save_cfg(); let n = a.profile_name(); let av = a.cfg.avatar; a.friends.go_offline(&n, av, &a.cfg.avatar_url); a.discord.clear(); a.web_party = None; a.party_leave(); a.server.stop(); a.close_player(); a.save_cfg(); });
    env::flush();
    end()
}
/// Without waiting for network tasks, or for libraries that would tidy up first.
fn end() -> ! {
    unsafe { let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0); }
    std::process::exit(0)
}
extern "system" fn DefWindowProcW_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe { DefWindowProcW(h, m, w, l) } }
