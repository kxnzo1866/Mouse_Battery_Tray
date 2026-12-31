// Drawing shared by the windows: double-buffered painting, text, tray icon, cards, small shapes.

use crate::gp::*;
use crate::settings;
use crate::theme::{self, *};
use crate::win::w;
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{GetClientRect, HICON, WM_PRINTCLIENT},
};

// ---- Painting without flicker ----

// Surface in memory, drawn with GDI+ (shapes) and GDI (text).
pub struct Canvas {
    pub g: Gfx,
    dc: HDC,
}

impl Canvas {
    pub fn text(&self, s: &str, font: HFONT, r: RECT, c: Color, flags: u32) {
        self.g.flush();
        let mut r = r;
        unsafe {
            let old = SelectObject(self.dc, font);
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, colorref(c));
            DrawTextW(self.dc, w(s).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
            SelectObject(self.dc, old);
        }
    }
    pub fn focus_rect(&self, r: RECT) {
        self.g.flush();
        unsafe {
            SetTextColor(self.dc, 0xFF_FFFF);
            SetBkColor(self.dc, 0);
            DrawFocusRect(self.dc, &r);
        }
    }
}

pub fn width(r: &RECT) -> i32 {
    r.right - r.left
}
pub fn height(r: &RECT) -> i32 {
    r.bottom - r.top
}
pub fn area(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}
pub fn frect(r: &RECT) -> Rect {
    rect(r.left as f32, r.top as f32, width(r) as f32, height(r) as f32)
}
pub fn client(h: HWND) -> RECT {
    let mut r = area(0, 0, 0, 0);
    unsafe { GetClientRect(h, &mut r) };
    r
}

// Draws into a 32-bit surface, then copies it to `target`.
pub fn buffered(target: HDC, w: i32, h: i32, f: impl FnOnce(&Canvas)) {
    if w <= 0 || h <= 0 {
        return;
    }
    unsafe {
        let dc = CreateCompatibleDC(target);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bmp.is_null() {
            let old = SelectObject(dc, bmp);
            let c = Canvas { g: Gfx::from_hdc(dc), dc };
            f(&c);
            drop(c);
            BitBlt(target, 0, 0, w, h, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteObject(bmp);
        }
        DeleteDC(dc);
    }
}

// Answer to WM_PAINT and WM_PRINTCLIENT.
pub fn paint(h: HWND, msg: u32, wp: WPARAM, f: impl FnOnce(&Canvas, i32, i32)) {
    let r = client(h);
    let (cw, ch) = (width(&r), height(&r));
    if msg == WM_PRINTCLIENT {
        return buffered(wp as HDC, cw, ch, |c| f(c, cw, ch));
    }
    unsafe {
        let mut ps = std::mem::zeroed();
        let dc = BeginPaint(h, &mut ps);
        buffered(dc, cw, ch, |c| f(c, cw, ch));
        EndPaint(h, &ps);
    }
}

// ---- Text (GDI) ----

pub const WRAP: u32 = DT_WORDBREAK | DT_NOPREFIX;
pub const ONE: u32 = DT_SINGLELINE | DT_NOPREFIX;

// Size of a text, wrapped at `max` pixels (0 = one line).
pub fn measure(s: &str, font: HFONT, max: i32) -> (i32, i32) {
    let mut r = area(0, 0, max.max(1), 0);
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let old = SelectObject(dc, font);
        DrawTextW(dc, w(s).as_ptr(), -1, &mut r, DT_CALCRECT | if max > 0 { WRAP } else { ONE });
        SelectObject(dc, old);
        DeleteDC(dc);
    }
    (width(&r), height(&r))
}

// ---- Shapes ----

pub const CHARGE_BLUE: Color = rgb(31, 111, 235);

pub fn level_color(percent: i32) -> Color {
    if percent >= settings::green_level() {
        rgb(40, 160, 70)
    } else if percent >= settings::yellow_level() {
        rgb(214, 134, 0)
    } else {
        rgb(214, 48, 49)
    }
}

// Lightning bolt fitted inside the given rectangle.
pub fn bolt(r: Rect) -> [(f32, f32); 6] {
    [(0.62, 0.0), (0.16, 0.57), (0.46, 0.57), (0.36, 1.0), (0.84, 0.40), (0.54, 0.40)].map(|(x, y)| (r.x + x * r.w, r.y + y * r.h))
}

pub fn gear(r: Rect) -> Path {
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let outer = r.w.min(r.h) / 2.0;
    let (inner, hole) = (outer * 0.72, outer * 0.32);
    let step = std::f64::consts::TAU / 8.0;
    let mut pts = Vec::new();
    for i in 0..8 {
        let a = i as f64 * step - std::f64::consts::FRAC_PI_2;
        for (d, radius) in [(-0.30, inner), (-0.18, outer), (0.18, outer), (0.30, inner), (0.5, inner)] {
            let angle = a + step * d;
            pts.push((cx + radius * angle.cos() as f32, cy + radius * angle.sin() as f32));
        }
    }
    Path::new().polygon(&pts).ellipse(rect(cx - hole, cy - hole, hole * 2.0, hole * 2.0))
}

pub fn chevron(g: &Gfx, cx: f32, cy: f32, w: f32, up: bool, c: Color) {
    let h = if up { -w / 2.0 } else { w / 2.0 };
    let pen = Pen::new(c, (1.4 * scale()).max(1.2)).round();
    g.lines(&pen, &[(cx - w / 2.0, cy - h / 2.0), (cx, cy + h / 2.0), (cx + w / 2.0, cy - h / 2.0)]);
}

// Thickness of the thin lines.
pub fn hairline() -> f32 {
    scale().round().max(1.0)
}

// Radius of small controls (list, number) in the current style.
fn control_radius(p: &Palette, height: f32) -> f32 {
    let s = scale();
    if p.square() { 0.0 } else if p.radius >= 99.0 { (height / 2.0).min(10.0 * s) } else { p.radius.max(3.0) * s }
}

// Rounded surface behind a group of settings.
pub fn card(g: &Gfx, r: &RECT, p: &Palette) {
    let line = hairline();
    g.smooth(OFFSET_HIGH_QUALITY);
    let path = Path::rounded(frect(r).inflate(-line / 2.0), if p.square() { 0.0 } else { p.card_radius.clamp(6.0, 12.0) * scale() });
    g.fill(&Brush::solid(p.surface), &path);
    if !p.card_rows {
        g.stroke(&Pen::new(mix(p.border, p.surface, 0.45), line), &path);
    }
}

// Frame of a list or a number box.
pub fn input(g: &Gfx, w: i32, h: i32, p: &Palette, hot: bool, focused: bool, enabled: bool) {
    let line = hairline();
    g.clear(p.surface);
    g.smooth(OFFSET_HIGH_QUALITY);
    let path = Path::rounded(rect(0.0, 0.0, w as f32, h as f32).inflate(-line / 2.0), control_radius(p, h as f32).min(6.0 * scale()));
    g.fill(&Brush::solid(p.input()), &path);
    let c = if !enabled { mix(p.border, p.surface, 0.5) } else if focused { p.accent } else if hot { p.sub } else { p.border };
    g.stroke(&Pen::new(c, line), &path);
}

// ---- Tray icon ----

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum IconMode {
    Normal,
    Charging,
    Dim,
    Empty,
}

// digits: the percentage is written (with a thin level bar below) instead of the battery. Only used when a level
// is known (Normal / Dim); charging and "no level" keep the battery.
pub fn battery_bitmap(percent: i32, mode: IconMode, size: i32, dark: bool, digits: bool) -> Bitmap {
    let bmp = Bitmap::new(size, size);
    let g = bmp.gfx();
    g.smooth(OFFSET_HALF);
    g.clear(0);
    let percent = percent.clamp(0, 100);
    let (sz, u) = (size as f32, size as f32 / 16.0);
    let line = if dark { WHITE } else { rgb(30, 30, 30) };

    if digits && matches!(mode, IconMode::Normal | IconMode::Dim) {
        let dim = mode == IconMode::Dim;
        let level = if dim { rgb(140, 140, 140) } else { level_color(percent) };
        // Digits in the taskbar colour (best contrast), red when the battery is low.
        let text = if dim { alpha(150, line) } else if percent < settings::yellow_level() { level } else { line };
        let bar = (2.5 * u).round_ties_even().max(2.0);
        let top = rect(0.0, 0.0, sz, sz - bar - u.round_ties_even().max(1.0));
        g.fill(&Brush::solid(text), &Path::digits(&percent.to_string(), top));
        g.fill_rect(&Brush::solid(alpha(70, line)), rect(0.0, sz - bar, sz, bar));
        if percent > 0 {
            g.fill_rect(&Brush::solid(level), rect(0.0, sz - bar, (sz * percent as f32 / 100.0).max(u), bar));
        }
        return bmp;
    }

    let line = if mode == IconMode::Empty { alpha(140, line) } else { line };
    let pw = (1.2 * u).round_ties_even().max(1.0);
    let body = rect(pw / 2.0, 3.5 * u, 13.0 * u, 9.0 * u);
    g.stroke(&Pen::new(line, pw), &Path::rounded(body, 2.0 * u));
    g.fill(&Brush::solid(line), &Path::rounded(rect(body.right() + pw / 2.0, 6.0 * u, 1.7 * u, 4.0 * u), 0.6 * u));
    let inner = body.inflate(-(pw / 2.0 + u));
    if mode == IconMode::Charging {
        g.fill_rect(&Brush::solid(CHARGE_BLUE), inner);
        g.fill_polygon(&Brush::solid(WHITE), &bolt(rect(body.x + body.w / 2.0 - 2.6 * u, body.y + 0.6 * u, 5.2 * u, body.h - 1.2 * u)));
    } else if mode != IconMode::Empty && percent > 0 {
        let c = if mode == IconMode::Dim { rgb(140, 140, 140) } else { level_color(percent) };
        g.fill_rect(&Brush::solid(c), rect(inner.x, inner.y, (inner.w * percent as f32 / 100.0).max(1.5 * u), inner.h));
    }
    bmp
}

pub fn battery_icon(percent: i32, mode: IconMode, size: i32, dark: bool, digits: bool) -> HICON {
    battery_bitmap(percent, mode, size, dark, digits).icon()
}

// ---- Sample wallpaper of the style previews ----

pub struct Wallpaper {
    pub sharp: Bitmap,
    pub blurred: Bitmap,
    pub w: i32,
    pub h: i32,
}

impl Wallpaper {
    pub fn new(w: i32, h: i32, blur_factor: i32) -> Wallpaper {
        let sharp = Bitmap::new(w, h);
        draw_wallpaper(&sharp.gfx(), w as f32, h as f32);
        let blurred = blur(&sharp, w, h, blur_factor);
        Wallpaper { sharp, blurred, w, h }
    }
    pub fn all(&self) -> Rect {
        rect(0.0, 0.0, self.w as f32, self.h as f32)
    }
}

// Colourful, with sharp details, so the blur shows.
fn draw_wallpaper(g: &Gfx, w: f32, h: f32) {
    g.smooth(0);
    let all = rect(0.0, 0.0, w, h);
    g.fill_rect(&Brush::linear(all, rgb(46, 70, 170), rgb(226, 88, 118), 25.0), all);
    for (cx, cy, r, c) in [(w * 0.18, h * 0.85, h * 0.75, rgb(255, 196, 80)), (w * 0.86, h * 0.12, h * 0.65, rgb(40, 210, 190))] {
        let p = Path::new().ellipse(rect(cx - r, cy - r, r * 2.0, r * 2.0));
        g.fill(&Brush::radial(&p, alpha(230, c), alpha(0, c)), &p);
    }
    let pen = Pen::new(alpha(150, WHITE), (h / 60.0).max(1.0));
    for i in 0..4 {
        let d = h * (0.35 + 0.22 * i as f32);
        g.stroke_ellipse(&pen, rect(w * 0.62 - d / 2.0, h * 0.62 - d / 2.0, d, d));
    }
    for i in 0..7 {
        let x = i as f32 * w / 6.0;
        g.lines(&pen, &[(x, h), (x + h * 0.5, 0.0)]);
    }
}

// Brushes given to Windows for the background of the controls. A few colours: kept for the whole run.
pub fn brush(c: Color) -> HBRUSH {
    thread_local!(static CACHE: RefCell<Vec<(Color, HBRUSH)>> = const { RefCell::new(Vec::new()) });
    CACHE.with_borrow_mut(|b| {
        if let Some(x) = b.iter().find(|x| x.0 == c) {
            return x.1;
        }
        let h = unsafe { CreateSolidBrush(theme::colorref(c)) };
        b.push((c, h));
        h
    })
}
