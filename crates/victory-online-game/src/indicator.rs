//! The indicator in the game: a small tag under the clock of the game's own
//! map that says the co-op is there and how the session stands: a dot (green in
//! a session, amber on the way in, red when something is wrong, grey with
//! no session), the name, and the number of players in the session ("Co-op ·
//! 2"). For a few seconds it says instead who has just joined or left
//! ("+Ann", "−Bo").
//!
//! It is made to look like the game's clock (the same rounded, see-through
//! grey shape, the same plain white letters with a thin dark line round
//! them), a little smaller than it, and sits right under it with its end
//! under the clock's end, so that it reads as a small part of the game's
//! own interface. It comes and goes with the game's clock: the game shows
//! its clock (with its bars and the money) for some seconds when the player
//! brings the HUD up with the pad's down, and the tag is there just then.
//! Who joined or left is said the next time it is there. (Where it cannot
//! be told whether the clock is up, on another build of the title, the tag
//! is there all the time.)
//!
//! It is a window of its own laid over the game's, not something the game
//! draws: it works the same on every layer, takes no clicks and no keys, and
//! never becomes the active window. It follows the game's window, and it is
//! shown only while a window of the game is the one in front. It is drawn as
//! a picture in which every pixel says how much of the game shows through,
//! so its round ends and its letters are smooth against the game.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use victory_online::{Indicator, Mood};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, ClientToScreen,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush,
    GetDC, GetTextExtentPoint32W, GetTextMetricsW, HBITMAP, HDC, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    TEXTMETRICW, TRANSPARENT, TextOutW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, EnumWindows, GetClientRect,
    GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, HWND_TOPMOST, IsIconic,
    IsWindowVisible, MSG, RegisterClassW, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, ULW_ALPHA,
    UpdateLayeredWindow, WM_MOUSEACTIVATE, WM_NCHITTEST, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

/// How often the indicator looks at the session, at the game's window and
/// at whether the game's clock is up.
const EVERY_MS: u32 = 100;
/// How long a join or a leave is said, from when it is first on the screen.
const NEWS_FOR: Duration = Duration::from_secs(5);
/// A player's name in that is cut to this many letters.
const NAME_AT_MOST: usize = 10;
/// The game's window is at least this large (smaller ones are not it).
const SMALLEST: (i32, i32) = (320, 200);

/// The game's picture the measures below were taken on: 2560 by 1440, with
/// the game's map shown (it is at the picture's left foot, the clock in its
/// right top corner). On a picture of another size everything is in
/// proportion.
const PICTURE: (i32, i32) = (2560, 1440);
/// The game's own clock on that picture: its right end and its foot (its
/// top is at 1189: it is 31 high, with letters of 21).
const CLOCK_RIGHT: i32 = 434;
const CLOCK_FOOT: i32 = 1220;
/// The room between the clock and the sign under it.
const UNDER_BY: i32 = 6;
/// The left edge of the game's map: a sign too long to end under the
/// clock's end starts here instead.
const MAP_LEFT: i32 = 43;
/// The sign's own height and the height of its letters: a little smaller
/// than the clock's (31 and 21), which it sits under.
const SIGN_HEIGHT: i32 = 26;
const LETTERS: i32 = 17;
/// The clock's ground: its colour, and how solid it is (of 255): a quarter,
/// the game showing through the rest.
const GROUND: [u32; 3] = [4, 4, 16];
const GROUND_SOLID: u32 = 64;
/// The clock's letters: white, with a thin dark line round them (which is
/// what keeps them readable on a bright picture).
const WORDS: [u32; 3] = [255, 255, 255];
const LINE: [u32; 3] = [10, 10, 10];
/// How many times larger than shown the letters are drawn before they are
/// shrunk to their size.
const FINER: i32 = 3;

static STARTED: AtomicBool = AtomicBool::new(false);
static ALWAYS: AtomicBool = AtomicBool::new(false);

/// What is on the indicator now, and where.
#[derive(Clone, PartialEq)]
struct Look {
    mood: Mood,
    text: Vec<u16>,
    /// The height of its letters and of the whole sign, in pixels.
    letters: i32,
    height: i32,
    /// Where it is on the screen: its top, where its right end is (under
    /// the clock's), and the furthest left it may start.
    top: i32,
    right: i32,
    left_most: i32,
}

/// What changes between two looks at the session.
struct Watch {
    /// The others in the session at the last look, once in one.
    others: Option<Vec<String>>,
    /// Who came or went, and since when that is on the screen (not yet,
    /// while the sign is hidden: it waits to be seen).
    news: Option<(String, Option<Instant>)>,
    /// What is shown, if it is.
    shown: Option<Look>,
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

/// Starts the indicator (once). `always`: it is there with no session too.
pub fn start(always: bool) {
    ALWAYS.store(always, Ordering::Relaxed);
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let made = std::thread::Builder::new().name("SixM indicator".into()).spawn(|| {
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

/// What the session's players did since the last look, as short as it can
/// be said: "+Ann" for one who joined, "−Ann" for one who left, a number in
/// place of the name for several ("+3"); nothing if nobody did.
fn news(before: &[String], now: &[String]) -> Option<String> {
    let joined: Vec<&str> = now.iter().filter(|n| !before.contains(n)).map(String::as_str).collect();
    let left: Vec<&str> = before.iter().filter(|n| !now.contains(n)).map(String::as_str).collect();
    let said = |names: &[&str], sign: char| match names {
        [] => None,
        [one] => Some(format!("{sign}{}", short(one))),
        several => Some(format!("{sign}{}", several.len())),
    };
    match (said(&joined, '+'), said(&left, '\u{2212}')) {
        (Some(j), Some(l)) => Some(format!("{j} {l}")),
        (j, l) => j.or(l),
    }
}

/// A player's name, cut to fit the sign.
fn short(name: &str) -> String {
    if name.chars().count() <= NAME_AT_MOST {
        return name.to_owned();
    }
    let mut cut: String = name.chars().take(NAME_AT_MOST - 1).collect();
    cut.push('\u{2026}');
    cut
}

/// Where the sign goes in a game picture of `client` size.
struct Placed {
    /// The height of its letters, and its own.
    letters: i32,
    height: i32,
    /// Its top (a little under the clock's foot), where its right end is
    /// (under the clock's), and the furthest left it may start (the map's
    /// edge).
    top: i32,
    right: i32,
    left_most: i32,
}

fn placed(client: (i32, i32)) -> Placed {
    let scaled = |measure: i32, of: i32, whole: i32| {
        ((i64::from(measure) * i64::from(of) * 2 + i64::from(whole)) / (i64::from(whole) * 2)) as i32
    };
    let across = |measure: i32| scaled(measure, client.0, PICTURE.0);
    let down = |measure: i32| scaled(measure, client.1, PICTURE.1);
    Placed {
        letters: down(LETTERS).max(10),
        height: down(SIGN_HEIGHT).max(15),
        top: down(CLOCK_FOOT + UNDER_BY),
        right: across(CLOCK_RIGHT),
        left_most: across(MAP_LEFT),
    }
}

/// Where a sign `width` wide starts: so that it ends at `right`, unless
/// that would start it left of `left_most` (then it starts there, and ends
/// further right).
fn starts_at(width: i32, right: i32, left_most: i32) -> i32 {
    (right - width).max(left_most)
}

/// How much of each pixel the dark line round the letters covers, from how
/// much of each the letters cover (`letters`, rows of `width`): a pixel is
/// in the line as far as a letter is near it, within `reach` pixels. (A
/// pixel a letter covers by half already counts as the letter's, so that
/// the line is as dark round thin strokes as round thick ones.)
fn lined(letters: &[f32], width: usize, reach: f32) -> Vec<f32> {
    let height = letters.len() / width.max(1);
    let far = (reach + 0.5).ceil() as isize;
    let mut line = vec![0.0f32; letters.len()];
    for y in 0..height as isize {
        for x in 0..width as isize {
            let mut most = 0.0f32;
            for dy in -far..=far {
                for dx in -far..=far {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= width as isize || ny >= height as isize {
                        continue;
                    }
                    let near = (reach + 0.5 - ((dx * dx + dy * dy) as f32).sqrt()).clamp(0.0, 1.0);
                    if near > 0.0 {
                        let letter = (letters[ny as usize * width + nx as usize] * 2.0).min(1.0);
                        most = most.max(letter * near);
                    }
                }
            }
            line[y as usize * width + x as usize] = most;
        }
    }
    line
}

/// The share of the pixel at (`x`, `y`) for which `inside` holds, from four
/// by four points within it: 1 well inside, 0 well outside, between the two
/// where an edge cuts the pixel (which is what makes the edge smooth).
fn covered(x: i32, y: i32, inside: impl Fn(f32, f32) -> bool) -> f32 {
    let mut hits = 0;
    for sy in 0..4 {
        for sx in 0..4 {
            if inside(x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0) {
                hits += 1;
            }
        }
    }
    hits as f32 / 16.0
}

/// How much of the pixel lies inside the sign's shape, `width` by `height`
/// with half circles for ends.
fn in_shape(x: i32, y: i32, width: f32, height: f32) -> f32 {
    let r = height / 2.0;
    covered(x, y, |px, py| {
        let cx = px.clamp(r, (width - r).max(r));
        (px - cx).powi(2) + (py - r).powi(2) <= r * r
    })
}

/// How much of the pixel lies inside the circle of radius `r` round
/// (`cx`, `cy`).
fn in_dot(x: i32, y: i32, cx: f32, cy: f32, r: f32) -> f32 {
    covered(x, y, |px, py| (px - cx).powi(2) + (py - cy).powi(2) <= r * r)
}

/// One pixel of the sign: the ground as far as the shape covers it
/// (`shape`), the dot over that (`dot`: its colour and how much of the
/// pixel it covers), then the letters' dark line (`line`) and the letters
/// (`letter`). Colours 0 to 255, shares 0 to 1. The pixel as a see-through
/// picture wants it: how solid in the top byte, and the colours already
/// weighed by that.
fn pixel(shape: f32, dot: ([u32; 3], f32), line: f32, letter: f32) -> u32 {
    let mut solid = shape * GROUND_SOLID as f32 / 255.0;
    let mut colour = GROUND.map(|c| c as f32 * solid);
    let mut over = |with: [u32; 3], share: f32| {
        let share = share * shape;
        for (c, w) in colour.iter_mut().zip(with) {
            *c = w as f32 * share + *c * (1.0 - share);
        }
        solid = share + solid * (1.0 - share);
    };
    over(dot.0, dot.1);
    over(LINE, line);
    over(WORDS, letter);
    let byte = |v: f32| v.round().clamp(0.0, 255.0) as u32;
    byte(solid * 255.0) << 24 | byte(colour[0]) << 16 | byte(colour[1]) << 8 | byte(colour[2])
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

/// A picture of `width` by `height` to draw into, top row first: the
/// picture, and its pixels.
unsafe fn canvas(dc: HDC, width: i32, height: i32) -> Option<(HBITMAP, *mut u32)> {
    // SAFETY: a plain GDI picture, deleted by whoever asked.
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Top row first.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let picture = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        (!picture.is_null() && !bits.is_null()).then_some((picture, bits.cast::<u32>()))
    }
}

/// How much of each pixel the letters cover, from the letters drawn `finer`
/// times larger in white on black (`fine`, rows of `width * finer` pixels):
/// the share of white in each pixel's block of `finer` by `finer`.
fn shrunk(fine: &[u32], width: usize, finer: usize) -> Vec<f32> {
    let fine_width = width * finer;
    let height = fine.len() / fine_width.max(1) / finer.max(1);
    let mut letters = vec![0.0f32; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut white = 0;
            for fy in 0..finer {
                let row = (y * finer + fy) * fine_width + x * finer;
                for pixel in &fine[row..row + finer] {
                    white += pixel >> 8 & 0xff;
                }
            }
            letters[y * width + x] = white as f32 / (255 * finer * finer) as f32;
        }
    }
    letters
}

/// Draws the sign as `look` has it and puts it on the screen. Gives where
/// its left top corner went and how wide it is, or nothing if it could not
/// be drawn.
unsafe fn draw(window: HWND, look: &Look) -> Option<((i32, i32), i32)> {
    // SAFETY (whole body): GDI objects of this thread's, made and let go
    // here; the pictures' memory is read and written within their bounds.
    unsafe {
        let (letters, height) = (look.letters, look.height);
        // Plain letters as the game's clock has them. They are drawn
        // `FINER` times larger and shrunk from that, which smooths them the
        // same at every size and on every system (small letters drawn at
        // their own size come out unsmoothed where the font or the system
        // says so, and a see-through picture cannot take coloured
        // smoothing).
        let face = wide("Arial");
        let font = CreateFontW(-letters * FINER, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr());
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let was_font = SelectObject(memory, font);
        let mut extent: SIZE = std::mem::zeroed();
        GetTextExtentPoint32W(memory, look.text.as_ptr(), look.text.len() as i32, &mut extent);
        let mut metrics: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(memory, &mut metrics);
        // The sign's measures, from its height: the room at each end, the
        // dot, the room between the dot and the words.
        let pad = height * 50 / 100;
        let dot = (height * 29 / 100).max(5);
        let gap = height * 24 / 100;
        let text_at = pad + dot + gap;
        let width = text_at + (extent.cx + FINER - 1) / FINER + pad;
        // The letters stand with the middle of their capitals (about seven
        // tenths of the letters' height) on the sign's middle.
        let fine_top = (height * FINER + letters * FINER * 72 / 100) / 2 - metrics.tmAscent;
        // The letters first, white on black.
        let mut letter = None;
        if let Some((fine, pixels)) = canvas(memory, width * FINER, height * FINER) {
            let was_picture = SelectObject(memory, fine);
            let pixels = std::slice::from_raw_parts_mut(pixels, (width * FINER * height * FINER) as usize);
            pixels.fill(0);
            SetBkMode(memory, TRANSPARENT as i32);
            SetTextColor(memory, 0x00ff_ffff);
            TextOutW(memory, text_at * FINER, fine_top, look.text.as_ptr(), look.text.len() as i32);
            GdiFlush();
            letter = Some(shrunk(pixels, width as usize, FINER as usize));
            SelectObject(memory, was_picture);
            DeleteObject(fine);
        }
        let mut put = None;
        if let (Some(letter), Some((picture, pixels))) = (letter, canvas(memory, width, height)) {
            let was_picture = SelectObject(memory, picture);
            let pixels = std::slice::from_raw_parts_mut(pixels, (width * height) as usize);
            let dot_colour: [u32; 3] = match look.mood {
                Mood::Good => [70, 214, 110],
                Mood::Working => [255, 190, 60],
                Mood::Bad => [255, 96, 84],
                Mood::Quiet => [176, 180, 188],
            };
            let (dot_x, dot_y, dot_r) = (pad as f32 + dot as f32 / 2.0, height as f32 / 2.0, dot as f32 / 2.0);
            // The line round the letters is as thick as the clock's: about
            // a fourteenth of the letters' height, and a pixel at the least.
            let line = lined(&letter, width as usize, (letters as f32 / 14.0).max(1.0));
            for y in 0..height {
                for x in 0..width {
                    let at = (y * width + x) as usize;
                    let shape = in_shape(x, y, width as f32, height as f32);
                    let near_dot = (x as f32 + 0.5 - dot_x).abs() <= dot_r + 1.0;
                    let dotted = if near_dot { in_dot(x, y, dot_x, dot_y, dot_r) } else { 0.0 };
                    pixels[at] = pixel(shape, (dot_colour, dotted), line[at], letter[at]);
                }
            }
            let place = POINT {
                x: starts_at(width, look.right, look.left_most),
                y: look.top,
            };
            let size = SIZE {
                cx: width,
                cy: height,
            };
            let from = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            // The window is given its place and size first, and the picture
            // after: under Wine a shown window that is told both only with
            // its picture moves but keeps its old size, which cuts a sign
            // that grew (tried on Proton's, 5 Dec 2026).
            SetWindowPos(
                window,
                std::ptr::null_mut(),
                place.x,
                place.y,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            if UpdateLayeredWindow(window, screen, &place, &size, memory, &from, 0, &blend, ULW_ALPHA) != 0 {
                put = Some(((place.x, place.y), width));
            }
            SelectObject(memory, was_picture);
            DeleteObject(picture);
        }
        SelectObject(memory, was_font);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        DeleteObject(font);
        put
    }
}

/// One look at the session and at the game's window: the indicator is
/// moved, re-worded or hidden to match.
unsafe fn look(window: HWND, watch: &mut Watch) {
    // SAFETY (whole body): this thread's window.
    unsafe {
        let status = victory_online::status();
        // Who came and went, while in a session.
        if status.phase == victory_online::Phase::Joined {
            let now = status.others();
            if let Some(before) = &watch.others
                && let Some(line) = news(before, &now)
            {
                watch.news = Some((line, None));
            }
            watch.others = Some(now);
        } else {
            watch.others = None;
        }
        if watch.news.as_ref().is_some_and(|(_, since)| since.is_some_and(|since| since.elapsed() > NEWS_FOR)) {
            watch.news = None;
        }
        let said = if victory_online::indicator_wanted() {
            status.indicator(ALWAYS.load(Ordering::Relaxed))
        } else {
            None
        };
        // It goes with the game's clock: not there while the clock is not.
        let with_the_clock = crate::hud_up() != Some(false);
        let where_ = if said.is_some() && with_the_clock && in_front() { game_window(window) } else { None };
        let (Some(Indicator { mood, mut text }), Some((corner, client))) = (said, where_) else {
            if watch.shown.take().is_some() {
                ShowWindow(window, SW_HIDE);
            }
            return;
        };
        // Who came or went is said in place of the rest, for a moment
        // that begins now that it can be seen.
        if let Some((line, since)) = &mut watch.news {
            text = line.clone();
            since.get_or_insert_with(Instant::now);
        }
        let at = placed(client);
        let next = Look {
            mood,
            text: text.encode_utf16().collect(),
            letters: at.letters,
            height: at.height,
            top: corner.1 + at.top,
            right: corner.0 + at.right,
            left_most: corner.0 + at.left_most,
        };
        if watch.shown.as_ref() == Some(&next) {
            return;
        }
        let first = watch.shown.is_none();
        let Some((place, width)) = draw(window, &next) else {
            if first {
                tracing::warn!("online: no indicator (its picture could not be put on the screen)");
            }
            return;
        };
        if first {
            // Never activated: the game keeps the keys, the mouse and the
            // front.
            SetWindowPos(
                window,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            tracing::info!(
                x = place.0,
                y = place.1,
                width,
                height = next.height,
                says = %text,
                "online: the indicator is shown over the game"
            );
        }
        watch.shown = Some(next);
    }
}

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
        let class = wide("SixM indicator");
        let module = GetModuleHandleW(std::ptr::null());
        let mut kind: WNDCLASSW = std::mem::zeroed();
        kind.lpfnWndProc = Some(handle);
        kind.hInstance = module;
        kind.lpszClassName = class.as_ptr();
        if RegisterClassW(&kind) == 0 {
            tracing::warn!("online: no indicator (its window class was refused)");
            return;
        }
        // A popup with no frame, drawn as a see-through picture: above the
        // game, out of the task bar, never active, and passed through by
        // the mouse.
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
        *WATCH.lock().unwrap_or_else(|e| e.into_inner()) = Some(Watch {
            others: None,
            news: None,
            shown: None,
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
    fn who_came_and_went_is_said_as_short_as_can_be() {
        let names = |list: &[&str]| list.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert_eq!(news(&names(&["Ann"]), &names(&["Ann"])), None);
        assert_eq!(news(&names(&[]), &names(&["Ann"])).as_deref(), Some("+Ann"));
        assert_eq!(news(&names(&["Ann", "Bo"]), &names(&["Bo"])).as_deref(), Some("\u{2212}Ann"));
        assert_eq!(news(&names(&["Ann"]), &names(&["Bo", "Cy", "Di"])).as_deref(), Some("+3 \u{2212}Ann"));
        // A long name is cut.
        assert_eq!(news(&names(&[]), &names(&["Bartholomew the Third"])).as_deref(), Some("+Bartholom\u{2026}"));
    }

    #[test]
    fn the_shapes_edge_is_part_in_and_part_out() {
        // A shape 60 wide and 20 high: its middle is all in, a corner all
        // out, and the round end's edge neither.
        assert_eq!(in_shape(30, 10, 60.0, 20.0), 1.0);
        assert_eq!(in_shape(0, 0, 60.0, 20.0), 0.0);
        let edge = in_shape(2, 3, 60.0, 20.0);
        assert!(edge > 0.0 && edge < 1.0, "{edge}");
        // A dot of radius 3 round (10.5, 10.5).
        assert_eq!(in_dot(10, 10, 10.5, 10.5, 3.0), 1.0);
        assert_eq!(in_dot(20, 10, 10.5, 10.5, 3.0), 0.0);
    }

    #[test]
    fn a_pixel_is_as_solid_as_what_lies_on_it() {
        let solid = |p: u32| p >> 24;
        let none = ([0, 0, 0], 0.0);
        // Outside the shape: nothing at all.
        assert_eq!(pixel(0.0, ([0, 255, 0], 1.0), 1.0, 1.0), 0);
        // Bare ground: as solid as the ground is, its colour weighed by it.
        let ground = pixel(1.0, none, 0.0, 0.0);
        assert_eq!(solid(ground), GROUND_SOLID);
        assert_eq!(ground & 0xff, (GROUND[2] * GROUND_SOLID + 127) / 255);
        // A letter's middle: the letters' colour, wholly solid.
        assert_eq!(pixel(1.0, none, 1.0, 1.0), 0xff00_0000 | WORDS[0] << 16 | WORDS[1] << 8 | WORDS[2]);
        // The dot's middle: its colour, wholly solid.
        assert_eq!(pixel(1.0, ([10, 200, 30], 1.0), 0.0, 0.0), 0xff00_0000 | 10 << 16 | 200 << 8 | 30);
        // Beside a letter: the dark line, wholly solid.
        assert_eq!(pixel(1.0, none, 1.0, 0.0), 0xff00_0000 | LINE[0] << 16 | LINE[1] << 8 | LINE[2]);
        // Half of the edge: half as solid as the ground.
        let edge = solid(pixel(0.5, none, 0.0, 0.0));
        assert!(edge.abs_diff(GROUND_SOLID / 2) <= 1, "{edge}");
    }

    #[test]
    fn the_line_goes_round_the_letters() {
        // One lit pixel in the middle of five by five.
        let mut letters = vec![0.0; 25];
        letters[12] = 1.0;
        let line = lined(&letters, 5, 1.2);
        // Under the letter itself and beside it; less at the corners; none
        // two away.
        assert_eq!(line[12], 1.0);
        assert!(line[11] > 0.6 && line[7] > 0.6, "{line:?}");
        assert!(line[6] > 0.0 && line[6] < line[11], "{line:?}");
        assert_eq!(line[10], 0.0);
        assert_eq!(line[2], 0.0);
        // A thinner line for smaller letters.
        assert!(lined(&letters, 5, 0.6)[11] < line[11]);
        // A pixel half covered by a letter has as dark a line as a whole
        // one.
        letters[12] = 0.5;
        assert_eq!(lined(&letters, 5, 1.2)[11], line[11]);
    }

    #[test]
    fn letters_drawn_larger_are_shrunk_to_shares() {
        // Two pixels shown, drawn three times larger: the first all white,
        // the second white in three of its nine.
        let (w, o) = (0x00ff_ffffu32, 0u32);
        #[rustfmt::skip]
        let fine = [
            w, w, w,  w, o, o,
            w, w, w,  o, w, o,
            w, w, w,  o, o, w,
        ];
        let letters = shrunk(&fine, 2, 3);
        assert_eq!(letters.len(), 2);
        assert_eq!(letters[0], 1.0);
        assert!((letters[1] - 1.0 / 3.0).abs() < 1e-6, "{letters:?}");
    }

    #[test]
    fn the_sign_goes_under_the_clock_at_every_size() {
        // On the picture it was measured on: a little smaller than the
        // clock (31 high, letters of 21), six pixels under it, ending where
        // it ends.
        let at = placed(PICTURE);
        assert_eq!((at.letters, at.height, at.top, at.right, at.left_most), (17, 26, 1226, 434, 43));
        assert!(at.height < 31 && at.letters < 21);
        // In proportion on others, and never too small to read.
        let small = placed((1280, 720));
        assert_eq!((small.letters, small.height, small.top, small.right), (10, 15, 613, 217));
        let middle = placed((1920, 1080));
        assert_eq!((middle.letters, middle.height), (13, 20));
        let large = placed((3840, 2160));
        assert_eq!((large.letters, large.height, large.top, large.right), (26, 39, 1839, 651));
        for client in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160), (1024, 768)] {
            let at = placed(client);
            assert!(at.letters < at.height && at.left_most < at.right, "{client:?}");
        }
    }

    #[test]
    fn a_long_sign_starts_at_the_maps_edge() {
        // A short one ends under the clock's end.
        assert_eq!(starts_at(103, 434, 43), 331);
        // A long one starts at the map's edge and ends further right.
        assert_eq!(starts_at(417, 434, 43), 43);
        assert_eq!(starts_at(900, 434, 43), 43);
    }
}
