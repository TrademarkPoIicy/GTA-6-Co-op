//! The indicator in the game: a small sign at the top left corner of the
//! game's window that says 6M is there and where the session stands ("6M ·
//! hosting · 2 players"), with a dot for how it goes (green in a session,
//! amber on the way in, red when something is wrong, grey with no session)
//! and, for a few seconds, who has just joined or left.
//!
//! It is a window of its own laid over the game's, not something the game
//! draws: it works the same on every layer, takes no clicks and no keys, and
//! never becomes the active window. It follows the game's window, and it is
//! shown only while a window of the game is the one in front.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use victory_online::{Indicator, Mood};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateFontW, CreateRoundRectRgn, CreateSolidBrush, DeleteObject,
    Ellipse, EndPaint, FillRect, GetDC, GetStockObject, GetTextExtentPoint32W, HFONT,
    InvalidateRect, NULL_PEN, PAINTSTRUCT, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    SetWindowRgn, TRANSPARENT, TextOutW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, EnumWindows, GetClientRect,
    GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, HWND_TOPMOST, IsIconic,
    IsWindowVisible, LWA_ALPHA, MSG, RegisterClassW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow, TranslateMessage,
    WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

/// How often the indicator looks at the session and at the game's window.
const EVERY_MS: u32 = 250;
/// How long a join or a leave is said.
const NEWS_FOR: Duration = Duration::from_secs(6);
/// The game's window is at least this large (smaller ones are not it).
const SMALLEST: (i32, i32) = (320, 200);

static STARTED: AtomicBool = AtomicBool::new(false);
static ALWAYS: AtomicBool = AtomicBool::new(false);
static LOOK: Mutex<Option<Look>> = Mutex::new(None);

/// What is on the indicator now, and where.
#[derive(Clone, PartialEq)]
struct Look {
    mood: Mood,
    text: Vec<u16>,
    /// The height of its letters, in pixels.
    letters: i32,
    place: (i32, i32),
    size: (i32, i32),
}

/// What changes between two looks at the session.
struct Watch {
    /// The others in the session at the last look, once in one.
    others: Option<Vec<String>>,
    news: Option<(String, Instant)>,
    /// The font made for letters of a height (the handle, as a number).
    font: Option<(i32, usize)>,
    shown: bool,
}

/// Starts the indicator (once). `always`: it is there with no session too.
pub fn start(always: bool) {
    ALWAYS.store(always, Ordering::Relaxed);
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let made = std::thread::Builder::new().name("6M indicator".into()).spawn(|| {
        // SAFETY: a window of this thread's own, and its messages.
        unsafe { run() }
    });
    if made.is_err() {
        STARTED.store(false, Ordering::Release);
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// For letters of a height: the room at each end, the dot's width, and the
/// room between the dot and the words.
fn spacing(letters: i32) -> (i32, i32, i32) {
    (letters * 2 / 3, letters * 6 / 10, letters * 4 / 10)
}

/// What the session's players did since the last look: one line, or nothing.
fn news(before: &[String], now: &[String]) -> Option<String> {
    let joined: Vec<&str> = now.iter().filter(|n| !before.contains(n)).map(String::as_str).collect();
    let left: Vec<&str> = before.iter().filter(|n| !now.contains(n)).map(String::as_str).collect();
    let said = |names: &[&str], did: &str| match names {
        [] => None,
        [one] => Some(format!("{one} {did}")),
        [one, more @ ..] => Some(format!("{one} and {} more {did}", more.len())),
    };
    match (said(&joined, "joined"), said(&left, "left")) {
        (Some(j), Some(l)) => Some(format!("{j}, {l}")),
        (j, l) => j.or(l),
    }
}

/// The game's window: the largest visible window of this process that is
/// not the indicator's own. (client corner on the screen, client size)
unsafe fn game_window(own: HWND) -> Option<((i32, i32), (i32, i32))> {
    struct Search {
        own: HWND,
        process: u32,
        best: Option<(HWND, i32, i32)>,
    }
    unsafe extern "system" fn each(window: HWND, search: LPARAM) -> i32 {
        // SAFETY: `search` is the `Search` of the call below, alive for it.
        unsafe {
            let search = &mut *(search as *mut Search);
            let mut process = 0;
            GetWindowThreadProcessId(window, &mut process);
            if process != search.process
                || window == search.own
                || IsWindowVisible(window) == 0
                || IsIconic(window) != 0
            {
                return 1;
            }
            let mut client: RECT = std::mem::zeroed();
            if GetClientRect(window, &mut client) == 0 {
                return 1;
            }
            let (w, h) = (client.right - client.left, client.bottom - client.top);
            if w >= SMALLEST.0
                && h >= SMALLEST.1
                && search.best.is_none_or(|(_, bw, bh)| i64::from(w) * i64::from(h) > i64::from(bw) * i64::from(bh))
            {
                search.best = Some((window, w, h));
            }
            1
        }
    }
    // SAFETY: plain window listing; the search outlives the call.
    unsafe {
        let mut search = Search {
            own,
            process: GetCurrentProcessId(),
            best: None,
        };
        EnumWindows(Some(each), &mut search as *mut Search as LPARAM);
        let (window, w, h) = search.best?;
        let mut corner = POINT { x: 0, y: 0 };
        ClientToScreen(window, &mut corner);
        Some(((corner.x, corner.y), (w, h)))
    }
}

/// Whether a window of this process is the one in front.
unsafe fn in_front() -> bool {
    // SAFETY: plain queries.
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null() {
            return false;
        }
        let mut process = 0;
        GetWindowThreadProcessId(front, &mut process);
        process == GetCurrentProcessId()
    }
}

/// The font for letters `height` pixels high (made once per height).
unsafe fn font(watch: &mut Watch, height: i32) -> HFONT {
    // SAFETY: plain GDI objects of this thread's.
    unsafe {
        if let Some((had, font)) = watch.font {
            if had == height {
                return font as HFONT;
            }
            DeleteObject(font as HFONT);
        }
        let face = wide("Segoe UI");
        // Semibold, with the system's smoothing.
        let made = CreateFontW(-height, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        watch.font = Some((height, made as usize));
        made
    }
}

/// One look at the session and at the game's window: the indicator is
/// moved, re-worded or hidden to match.
unsafe fn look(window: HWND, watch: &mut Watch) {
    // SAFETY (whole body): this thread's window and GDI objects.
    unsafe {
        let status = victory_online::status();
        // Who came and went, while in a session.
        if status.phase == victory_online::Phase::Joined {
            let now = status.others();
            if let Some(before) = &watch.others
                && let Some(line) = news(before, &now)
            {
                watch.news = Some((line, Instant::now()));
            }
            watch.others = Some(now);
        } else {
            watch.others = None;
        }
        if watch.news.as_ref().is_some_and(|(_, since)| since.elapsed() > NEWS_FOR) {
            watch.news = None;
        }
        let said = if victory_online::indicator_wanted() {
            status.indicator(ALWAYS.load(Ordering::Relaxed))
        } else {
            None
        };
        let where_ = if said.is_some() && in_front() { game_window(window) } else { None };
        let (Some(Indicator { mood, mut text }), Some((corner, client))) = (said, where_) else {
            if watch.shown {
                ShowWindow(window, SW_HIDE);
                watch.shown = false;
            }
            return;
        };
        if let Some((line, _)) = &watch.news {
            text.push_str("  \u{2013}  ");
            text.push_str(line);
        }
        // Sized to the game's picture: readable on a small window and on a
        // large one alike.
        let letters = (client.1 / 48).clamp(14, 34);
        let text: Vec<u16> = text.encode_utf16().collect();
        let font = font(watch, letters);
        let dc = GetDC(window);
        let was = SelectObject(dc, font);
        let mut extent = std::mem::zeroed();
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut extent);
        SelectObject(dc, was);
        ReleaseDC(window, dc);
        let (pad, dot, gap) = spacing(letters);
        let size = (pad + dot + gap + extent.cx + pad, letters + letters / 2);
        let margin = (client.1 / 60).max(8);
        let next = Look {
            mood,
            text,
            letters,
            place: (corner.0 + margin, corner.1 + margin),
            size,
        };
        let mut shown = LOOK.lock().unwrap_or_else(|e| e.into_inner());
        if watch.shown && shown.as_ref() == Some(&next) {
            return;
        }
        let resized = shown.as_ref().is_none_or(|l| l.size != next.size);
        let first = !watch.shown;
        *shown = Some(next.clone());
        drop(shown);
        // Never activated: the game keeps the keys, the mouse and the front.
        SetWindowPos(
            window,
            HWND_TOPMOST,
            next.place.0,
            next.place.1,
            size.0,
            size.1,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        if resized {
            // A pill: the corners are rounded by the window's own shape,
            // given once the window has its new size.
            let shape = CreateRoundRectRgn(0, 0, size.0 + 1, size.1 + 1, size.1, size.1);
            SetWindowRgn(window, shape, 1);
        }
        InvalidateRect(window, std::ptr::null(), 1);
        watch.shown = true;
        if first {
            tracing::info!(
                x = next.place.0,
                y = next.place.1,
                width = size.0,
                height = size.1,
                says = %String::from_utf16_lossy(&next.text),
                "online: the indicator is shown over the game"
            );
        }
    }
}

/// Draws the indicator: a dark pill, the dot, the words.
unsafe fn paint(window: HWND) {
    // SAFETY (whole body): painting this thread's own window.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(window, &mut paint);
        let look = LOOK.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(look) = look {
            let rgb = |r: u32, g: u32, b: u32| r | g << 8 | b << 16;
            let whole = RECT {
                left: 0,
                top: 0,
                right: look.size.0,
                bottom: look.size.1,
            };
            let ground = CreateSolidBrush(rgb(16, 18, 22));
            FillRect(dc, &whole, ground);
            DeleteObject(ground);
            let colour = match look.mood {
                Mood::Good => rgb(60, 208, 112),
                Mood::Working => rgb(240, 180, 40),
                Mood::Bad => rgb(235, 80, 70),
                Mood::Quiet => rgb(150, 156, 166),
            };
            let (pad, dot, gap) = spacing(look.letters);
            let top = (look.size.1 - dot) / 2;
            let brush = CreateSolidBrush(colour);
            let was_brush = SelectObject(dc, brush);
            let was_pen = SelectObject(dc, GetStockObject(NULL_PEN));
            Ellipse(dc, pad, top, pad + dot + 1, top + dot + 1);
            SelectObject(dc, was_pen);
            SelectObject(dc, was_brush);
            DeleteObject(brush);
            let font = CreateFontW(-look.letters, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
            let was_font = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, rgb(240, 242, 246));
            TextOutW(
                dc,
                pad + dot + gap,
                (look.size.1 - look.letters) / 2 - look.letters / 8,
                look.text.as_ptr(),
                look.text.len() as i32,
            );
            SelectObject(dc, was_font);
            DeleteObject(font);
        }
        EndPaint(window, &paint);
    }
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

unsafe extern "system" fn handle(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: as Windows calls it, for this thread's window.
    unsafe {
        match message {
            WM_TIMER => {
                // A look that goes wrong ends the indicator, not the game.
                let done = std::panic::catch_unwind(|| {
                    let mut watch = WATCH.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(watch) = watch.as_mut() {
                        look(window, watch);
                    }
                });
                if done.is_err() {
                    ShowWindow(window, SW_HIDE);
                    *WATCH.lock().unwrap_or_else(|e| e.into_inner()) = None;
                }
                0
            }
            WM_PAINT => {
                paint(window);
                0
            }
            // No clicks land on it (they go to the game beneath), and a
            // click never makes it the active window.
            WM_NCHITTEST => -1,
            WM_MOUSEACTIVATE => 3,
            _ => DefWindowProcW(window, message, w, l),
        }
    }
}

/// The indicator's thread: its window, then its messages for good.
unsafe fn run() {
    // SAFETY (whole body): a window class and a window of this thread's.
    unsafe {
        let class = wide("6M indicator");
        let module = GetModuleHandleW(std::ptr::null());
        let mut kind: WNDCLASSW = std::mem::zeroed();
        kind.lpfnWndProc = Some(handle);
        kind.hInstance = module;
        kind.lpszClassName = class.as_ptr();
        if RegisterClassW(&kind) == 0 {
            tracing::warn!("online: no indicator (its window class was refused)");
            return;
        }
        // A popup with no frame: above the game, out of the task bar, never
        // active, and passed through by the mouse.
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            16,
            16,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            module,
            std::ptr::null(),
        );
        if window.is_null() {
            tracing::warn!("online: no indicator (its window was refused)");
            return;
        }
        // Slightly see-through, so the game shows under it.
        SetLayeredWindowAttributes(window, 0, 232, LWA_ALPHA);
        *WATCH.lock().unwrap_or_else(|e| e.into_inner()) = Some(Watch {
            others: None,
            news: None,
            font: None,
            shown: false,
        });
        SetTimer(window, 1, EVERY_MS, None);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_came_and_went_is_said_in_one_line() {
        let names = |list: &[&str]| list.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert_eq!(news(&names(&["Ann"]), &names(&["Ann"])), None);
        assert_eq!(news(&names(&[]), &names(&["Ann"])).as_deref(), Some("Ann joined"));
        assert_eq!(news(&names(&["Ann", "Bo"]), &names(&["Bo"])).as_deref(), Some("Ann left"));
        assert_eq!(
            news(&names(&["Ann"]), &names(&["Bo", "Cy", "Di"])).as_deref(),
            Some("Bo and 2 more joined, Ann left")
        );
    }
}
