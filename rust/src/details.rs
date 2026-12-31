// Details window (left click on the icon). Fully drawn here, in the current visual style; the glass styles
// (Fluent, Liquid Glass, Aero) sit on a real Acrylic blur when the effects are on.

use crate::devices::{Reading, State};
use crate::draw::*;
use crate::gp::*;
use crate::lang::{self, f, t};
use crate::theme::{self, *};
use crate::track::{is_settling, Track};
use crate::win::{self, w, Time};
use std::{cell::{Cell, RefCell}, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, PartialEq)]
pub enum Backdrop {
    Opaque,
    LiveAcrylic, // Windows blurs behind: background left fully transparent
    Drawn,       // the caller drew the blurred backdrop: only the tint is added
}

pub const WIDTH: f32 = 310.0;

// One extra row while charging (level reported by the mouse).
pub fn height_for(r: &Reading) -> f32 {
    if r.state == State::Ok && r.charging { 262.0 } else { 237.0 }
}

pub fn state_text(r: &Reading, track: Option<&Track>) -> String {
    t(match r.state {
        State::Ok if r.charging && r.full => "State.Charged",
        State::Ok if r.charging => "State.Charging",
        State::Ok if is_settling(r, track) => "State.Settling",
        State::Ok => "State.OnBattery",
        State::Asleep => "State.Asleep",
        State::Error => "State.Error",
        State::NoDevice if track.is_some() => "State.NotDetected",
        State::NoDevice => "State.NoMouse",
    })
}

fn gear_rect(width: f32, s: f32, p: &Palette) -> Rect {
    let size = 20.0 * s;
    rect(width - 18.0 * s - size, if p.band { 10.0 } else { 13.0 } * s, size, size)
}

// Miniature of the window in a given style, drawn over a sample wallpaper (Styles tab, preview sheet).
pub fn paint_preview(g: &Gfx, dest: Rect, p: &Palette, translucent: bool, r: &Reading, track: Option<&Track>, wall: &Wallpaper) {
    let s = scale();
    let (lw, lh) = (WIDTH * s, height_for(r) * s);
    let k = dest.w / lw;
    let win = rect(dest.x, dest.y, dest.w, lh * k);
    let corner = if p.square() { 0.0 } else { 8.0 * s * k };
    let path = Path::rounded(win, corner);
    g.scoped(|| {
        // Soft shadow under the window.
        for i in [3.0, 2.0, 1.0] {
            g.fill(&Brush::solid(argb(22, 0, 0, 0)), &Path::rounded(rect(win.x - i * 0.5, win.y + i, win.w + i, win.h + i * 0.6), corner + i));
        }
        g.clip(&path);
        if translucent {
            g.image(&wall.blurred, wall.all(), wall.all());
        }
        g.move_scale(dest.x, dest.y, k);
        paint_content(g, lw, lh, p, if translucent { Backdrop::Drawn } else { Backdrop::Opaque }, r, track, false);
    });
    // Thin outline, like the Windows 11 window border.
    if !p.band {
        g.stroke(&Pen::new(if p.dark { alpha(60, WHITE) } else { alpha(50, BLACK) }, 1.0), &path);
    }
}

// Draws the whole window. width, height: size in pixels.
#[allow(clippy::too_many_arguments)]
pub fn paint_content(g: &Gfx, width: f32, height: f32, p: &Palette, back: Backdrop, cur: &Reading, track: Option<&Track>, gear_hot: bool) {
    let s = scale();
    let glass = back != Backdrop::Opaque;
    let white = |a: u32| alpha(a, WHITE);
    let pick = |dark: u32, light: u32| if p.dark { dark } else { light };
    let all = rect(0.0, 0.0, width, height);
    g.smooth(0);

    // ---- Background ----
    match back {
        Backdrop::LiveAcrylic => g.clear(0),
        Backdrop::Drawn => g.fill_rect(&Brush::solid(p.tint), all),
        Backdrop::Opaque => g.fill_rect(&Brush::solid(p.bg), all),
    }
    if p.shine {
        // Liquid Glass: light falling from the top, and a bright rim.
        g.fill_rect(&Brush::linear(rect(0.0, -1.0, width, height * 0.55 + 2.0), white(pick(46, 110)), white(0), 90.0), rect(0.0, 0.0, width, height * 0.55));
        g.fill_rect(&Brush::linear(rect(0.0, height * 0.7, width, height * 0.3 + 1.0), white(0), white(pick(18, 40)), 90.0), rect(0.0, height * 0.7, width, height * 0.3));
        let edge = (1.2 * s).max(1.0);
        let rim = Brush::linear(all, white(pick(150, 230)), white(pick(30, 90)), 60.0);
        g.stroke(&Pen::brush(&rim, edge), &Path::rounded(all.inflate(-edge / 2.0), 8.0 * s));
    }
    if p.gloss {
        // Aero: diagonal reflection on the upper part of the glass, dark frame with a light inner line.
        let reflection = Path::new()
            .line(0.0, 0.0, width, 0.0)
            .line(width, 0.0, width, height * 0.16)
            .bezier((width, height * 0.16), (width * 0.65, height * 0.22), (width * 0.4, height * 0.42), (0.0, height * 0.46))
            .close();
        g.fill(&Brush::linear(rect(0.0, -1.0, width, height * 0.46 + 2.0), white(pick(60, 120)), white(pick(10, 30)), 75.0), &reflection);
        g.stroke_rect(&Pen::new(argb(pick(170, 130), 20, 40, 70), 1.0), rect(0.0, 0.0, width - 1.0, height - 1.0));
        g.stroke_rect(&Pen::new(white(pick(60, 150)), 1.0), rect(1.0, 1.0, width - 3.0, height - 3.0));
    }
    if p.band {
        g.fill_rect(&Brush::solid(p.accent), rect(0.0, 0.0, width, 40.0 * s));
    }
    if p.band || p.style == "classic" {
        g.stroke_rect(&Pen::new(if p.band { p.accent } else { p.border }, 1.0), rect(0.0, 0.0, width - 1.0, height - 1.0));
    }
    g.text_mode(back != Backdrop::LiveAcrylic);

    let ok = cur.state == State::Ok;
    let charging = ok && cur.charging;
    let settling = is_settling(cur, track);
    let live = ok && !charging && !settling; // percentage is trustworthy and current
    let last_ok = track.and_then(|t| t.last_ok.as_ref());
    let shown = if live { Some(cur) } else { track.and_then(|t| t.last_trusted.as_ref()) };
    let volt = if ok { Some(cur) } else { last_ok };
    let pad = 20.0 * s;
    let w = width - 2.0 * pad;
    let (fg, sub) = (p.fg, if glass { mix(p.sub, p.fg, 0.4) } else { p.sub }); // more contrast over glass

    // Text with an optional halo, so it stays readable over glass.
    let text_halo = |text: &str, font: &Font, c: Color, r: Rect, fmt: &Format, halo: bool| {
        if halo && glass && p.text_shadow {
            let h = if p.dark { alpha(90, BLACK) } else { white(110) };
            let d = s.max(1.0);
            // Aero: glow all around the text. Otherwise: light shadow below.
            let around: &[(f32, f32)] = if p.gloss { &[(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d)] } else { &[(0.0, d)] };
            for (dx, dy) in around {
                g.text(text, font, h, rect(r.x + dx, r.y + dy, r.w, r.h), fmt);
            }
        }
        g.text(text, font, c, r, fmt);
    };
    let text = |s: &str, font: &Font, c: Color, r: Rect, fmt: &Format| text_halo(s, font, c, r, fmt, true);
    let (left, right) = (Format::line(false, false), Format::line(true, false));
    let row_font = theme::font(p.body_font, 9.5);
    let mid_font = theme::font(p.big_font, 22.0);

    // ---- Title and gear ----
    let title = if !cur.name.is_empty() { cur.name.clone() } else { track.map_or_else(|| t("NoMouse"), |t| t.name.clone()) };
    let title_font = theme::font(p.title_font, p.title_size);
    let title_format = Format::line(false, true);
    if p.band {
        text_halo(&title, &title_font, WHITE, rect(pad - 3.0 * s, 8.0 * s, w - 26.0 * s, 26.0 * s), &title_format, false);
    } else {
        text(&title, &title_font, fg, rect(pad - 2.0 * s, 14.0 * s, w - 26.0 * s, 24.0 * s), &title_format);
    }
    let gr = gear_rect(width, s, p);
    let gear_color = if p.band { white(if gear_hot { 255 } else { 200 }) } else if gear_hot { fg } else { sub };
    g.fill(&Brush::solid(gear_color), &gear(gr.inflate(-gr.w * 0.08)));

    // ---- Level bar ----
    let (bh, br) = (p.bar_height * s, p.bar_radius * s);
    let by = 104.0 * s - bh / 2.0;
    let track_color = if !glass { p.track } else if p.dark { white(56) } else { alpha(40, BLACK) };
    g.fill(&Brush::solid(track_color), &Path::rounded(rect(pad, by, w, bh), br));

    let mut fill = (0.0, NONE);
    if charging {
        // Charging: show a bolt instead of the percentage (overestimated on voltage-based mice).
        let c = if cur.full { level_color(100) } else { CHARGE_BLUE };
        g.fill_polygon(&Brush::solid(c), &bolt(rect(pad, 44.0 * s, 24.0 * s, 40.0 * s)));
        fill = (if cur.voltage_based || cur.full { w } else { (w * cur.percent as f32 / 100.0).max(8.0 * s) }, c);
        text(&t(if cur.full { "Big.Charged" } else { "Big.Charging" }), &mid_font, fg, rect(pad + 28.0 * s, 44.0 * s, w, 50.0 * s), &left);
    } else if settling {
        text(&t("Big.Settling"), &mid_font, sub, rect(pad - 6.0 * s, 44.0 * s, w, 50.0 * s), &left);
        let min = track.map_or(0.0, |t| Time::now().seconds_until(t.settle_until) / 60.0).ceil().max(1.0) as i32;
        text(&f("MinLeft", &[&min.to_string()]), &row_font, sub, rect(pad, 64.0 * s, w, 20.0 * s), &right);
    } else {
        let big = shown.map_or_else(|| lang::pct("—"), |r| lang::pct(r.percent));
        let y = if p.big_size > 32.0 { 32.0 } else { 34.0 } * s;
        text(&big, &theme::font(p.big_font, p.big_size), if live { fg } else { sub }, rect(pad - 8.0 * s, y, w + 8.0 * s, 70.0 * s), &left);
        let side = if live { state_text(cur, track) } else if shown.is_some() { t("LastKnown") } else { String::new() };
        text(&side, &row_font, sub, rect(pad, 64.0 * s, w, 20.0 * s), &right);
        if let Some(r) = shown.filter(|r| r.percent > 0) {
            fill = ((w * r.percent as f32 / 100.0).max(8.0 * s), if live { level_color(r.percent) } else { sub });
        }
    }
    if fill.0 > 0.0 {
        let fr = rect(pad, by, fill.0.max(2.0 * br), bh);
        let path = Path::rounded(fr, br);
        g.fill(&Brush::solid(fill.1), &path);
        if p.gloss || p.shine {
            // Glossy bar: light upper half (Aero progress bar, glass highlight).
            let top = rect(fr.x, fr.y, fr.w, fr.h / 2.0);
            let (a1, a2) = if p.gloss { (150, 40) } else { (110, 0) };
            g.scoped(|| {
                g.clip(&path);
                g.fill_rect(&Brush::linear(rect(top.x, top.y - 1.0, top.w, top.h + 2.0), white(a1), white(a2), 90.0), top);
            });
        }
    }

    // ---- Rows ----
    let connection = if !cur.connection.is_empty() { cur.connection.as_str() }
        else { last_ok.filter(|_| cur.state != State::NoDevice).map_or("", |r| r.connection.as_str()) };
    let mut rows = vec![
        (t("Row.Status"), state_text(cur, track)),
        (t("Row.Voltage"), volt.filter(|r| r.millivolts > 0).map_or("—".into(), |r| lang::volts(r.millivolts))),
        (t("Row.Connection"), lang::connection(connection)),
    ];
    if charging {
        let about = if cur.voltage_based && !cur.full { "≈ " } else { "" };
        rows.push((t(if cur.voltage_based { "Row.ReportedLevel" } else { "Row.Level" }), format!("{about}{}", lang::pct(cur.percent))));
    }
    rows.push((t("Row.LastReading"), last_ok.map_or("—".into(), |r| lang::when(r.time))));

    if p.card_rows {
        // Material: rows on a raised card (soft shadow = elevation).
        let card = rect(pad - 10.0 * s, 117.0 * s, w + 20.0 * s, rows.len() as f32 * 25.0 * s + 9.0 * s);
        for i in [3.0, 2.0, 1.0] {
            g.fill(&Brush::solid(alpha(pick(30, 14), BLACK)), &Path::rounded(rect(card.x, card.y + i * 0.7 * s, card.w, card.h), 12.0 * s));
        }
        g.fill(&Brush::solid(p.surface), &Path::rounded(card, 12.0 * s));
    }
    let rule = Pen::new(if glass { alpha(pick(28, 34), fg) } else { mix(if p.card_rows { p.surface } else { p.bg }, fg, 0.09) }, 1.0);
    let dot = if charging && !cur.full { CHARGE_BLUE } else if charging { level_color(100) } else if live { level_color(cur.percent) } else { sub };
    let mut y = 124.0 * s;
    for (i, (name, value)) in rows.iter().enumerate() {
        if i == 0 {
            // Coloured dot before the status.
            let (tw, d) = (g.text_width(value, &row_font, rect(0.0, 0.0, w, 22.0 * s), &right), 7.0 * s);
            g.fill_ellipse(&Brush::solid(dot), rect(pad + w + 2.0 * s - tw - d - 3.0 * s, y + 5.5 * s, d, d));
        } else {
            g.lines(&rule, &[(pad, y - 3.5 * s), (pad + w, y - 3.5 * s)]);
        }
        text(name, &row_font, sub, rect(pad - 2.0 * s, y, w, 22.0 * s), &left);
        text(value, &row_font, fg, rect(pad, y, w + 2.0 * s, 22.0 * s), &right);
        y += 25.0 * s;
    }
}

// ---- Window ----

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
    static TIP: Cell<HWND> = const { Cell::new(null_mut()) };
    static CONTENT: RefCell<(Reading, Option<Track>)> = RefCell::new((Reading::default(), None));
    static HOT: Cell<bool> = const { Cell::new(false) };
    static ACRYLIC: Cell<bool> = const { Cell::new(false) };
    static HIDDEN_AT: Cell<Time> = const { Cell::new(Time::NEVER) };
    static ON_GEAR: Cell<Option<fn()>> = const { Cell::new(None) };
}

pub fn create(on_gear: fn()) -> HWND {
    ON_GEAR.set(Some(on_gear));
    unsafe {
        let class = w("MouseBatteryTrayDetails");
        let instance = GetModuleHandleW(null());
        let mut c: WNDCLASSW = std::mem::zeroed();
        c.lpfnWndProc = Some(proc);
        c.hInstance = instance;
        c.lpszClassName = class.as_ptr();
        RegisterClassW(&c);
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, class.as_ptr(), null(), WS_POPUP, 0, 0, 100, 100, null_mut(), null_mut(), instance, null());
        WINDOW.set(h);
        let tip = CreateWindowExW(WS_EX_TOPMOST, w("tooltips_class32").as_ptr(), null(), WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP, 0, 0, 0, 0, h, null_mut(), instance, null());
        TIP.set(tip);
        ACRYLIC.set(theme::apply_popup(h));
        h
    }
}

pub fn destroy() {
    unsafe { DestroyWindow(WINDOW.replace(null_mut())) };
}

pub fn visible() -> bool {
    unsafe { IsWindowVisible(WINDOW.get()) != 0 }
}

// Hidden less than 300 ms ago: a click on the tray icon first takes the focus away and closes the window.
pub fn just_hidden() -> bool {
    (0.0..0.3).contains(&HIDDEN_AT.get().seconds_until(Time::now()))
}

pub fn hide() {
    if visible() {
        HIDDEN_AT.set(Time::now());
        unsafe { ShowWindow(WINDOW.get(), SW_HIDE) };
    }
}

pub fn set_content(r: Reading, track: Option<Track>) {
    // Text read by screen readers.
    let level = if r.state == State::Ok && !r.charging { lang::pct(r.percent) } else { String::new() };
    let title = [r.name.as_str(), &state_text(&r, track.as_ref()), &level].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(", ");
    CONTENT.replace((r, track));
    unsafe { SetWindowTextW(WINDOW.get(), w(&title).as_ptr()) };
    if visible() {
        layout();
    }
}

pub fn content() -> (Reading, Option<Track>) {
    CONTENT.with_borrow(|c| c.clone())
}

pub fn theme_changed() {
    let h = WINDOW.get();
    if !h.is_null() {
        ACRYLIC.set(theme::apply_popup(h));
        unsafe { InvalidateRect(h, null(), 0) };
    }
}

pub fn show() {
    let h = WINDOW.get();
    layout();
    unsafe {
        win::show_window(h, SW_SHOW);
        SetForegroundWindow(h);
        InvalidateRect(h, null(), 0);
    }
}

// Size, and position in the corner of the screen, next to the taskbar.
fn layout() {
    let (h, s) = (WINDOW.get(), scale());
    let (cw, ch) = ((WIDTH * s) as i32, CONTENT.with_borrow(|c| height_for(&c.0) * s) as i32);
    unsafe {
        let mut cursor = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cursor);
        let monitor = if visible() { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) } else { MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST) };
        let mut m: MONITORINFO = std::mem::zeroed();
        m.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut m);
        let b = m.rcMonitor;
        let (mut right, mut bottom) = (m.rcWork.right, m.rcWork.bottom);

        // The working area does not always exclude the taskbar (auto-hide, etc.):
        // read its real size so the window never ends up underneath it.
        let mut bar = area(0, 0, 0, 0);
        if GetWindowRect(FindWindowW(w("Shell_TrayWnd").as_ptr(), null()), &mut bar) != 0 {
            let (tw, th) = (width(&bar), height(&bar));
            if bar.left < b.right && bar.right > b.left {
                if tw >= th && bar.top + th / 2 > b.top + height(&b) / 2 {
                    bottom = bottom.min(b.bottom - th);
                } else if th > tw && bar.left + tw / 2 > b.left + width(&b) / 2 {
                    right = right.min(b.right - tw);
                }
            }
        }
        let margin = (12.0 * s) as i32;
        SetWindowPos(h, HWND_TOPMOST, right - cw - margin, bottom - ch - margin, cw, ch, SWP_NOACTIVATE);
        set_tip(h, cw);
        InvalidateRect(h, null(), 0);
    }
}

fn gear_area(cw: i32) -> RECT {
    let s = scale();
    let r = gear_rect(cw as f32, s, &theme::palette()).inflate(4.0 * s);
    area(r.x as i32, r.y as i32, r.w as i32, r.h as i32)
}

// "Settings" tip on the gear.
fn set_tip(h: HWND, cw: i32) {
    let mut text = w(&t("Gear.Tip"));
    unsafe {
        let mut info: TTTOOLINFOW = std::mem::zeroed();
        info.cbSize = size_of::<TTTOOLINFOW>() as u32;
        info.uFlags = TTF_SUBCLASS;
        info.hwnd = h;
        info.uId = 1;
        info.rect = gear_area(cw);
        info.lpszText = text.as_mut_ptr();
        SendMessageW(TIP.get(), TTM_DELTOOLW, 0, &info as *const _ as LPARAM);
        SendMessageW(TIP.get(), TTM_ADDTOOLW, 0, &info as *const _ as LPARAM);
    }
}

fn on_gear(h: HWND, lp: LPARAM) -> bool {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    unsafe { PtInRect(&gear_area(width(&client(h))), POINT { x, y }) != 0 }
}

fn set_hot(h: HWND, hot: bool) {
    if HOT.replace(hot) != hot {
        unsafe { InvalidateRect(h, null(), 0) };
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT | WM_PRINTCLIENT => {
            let (r, track) = content();
            let back = if ACRYLIC.get() { Backdrop::LiveAcrylic } else { Backdrop::Opaque };
            paint(h, msg, wp, |c, w, h| paint_content(&c.g, w as f32, h as f32, &theme::palette(), back, &r, track.as_ref(), HOT.get()));
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_ACTIVATE if wp & 0xFFFF == WA_INACTIVE as usize => hide(),
        WM_CLOSE => {
            hide();
            return 0;
        }
        WM_KEYDOWN if wp == VK_ESCAPE as usize => hide(),
        WM_MOUSEMOVE => {
            set_hot(h, on_gear(h, lp));
            TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
        }
        WM_MOUSELEAVE => set_hot(h, false),
        WM_SETCURSOR if lp & 0xFFFF == HTCLIENT as isize => {
            SetCursor(LoadCursorW(null_mut(), if HOT.get() { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        WM_LBUTTONUP if on_gear(h, lp) => {
            hide();
            if let Some(f) = ON_GEAR.get() {
                f();
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}
