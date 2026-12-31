// Light / dark theme ("system" follows Windows) and visual style of the app windows and menu: colours, fonts and
// shapes of the 6 styles, plus the Windows calls for title bars, corners, Mica and Acrylic.
// Only used from the interface thread. The tray icon itself always follows the taskbar colour.

use crate::gp::{self, Color};
use crate::win::{self, w};
use std::{cell::{Cell, RefCell}, ffi::c_void, rc::Rc};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
    System::{LibraryLoader::*, Registry::*},
    UI::{Controls::SetWindowTheme, WindowsAndMessaging::*},
};

pub const MODES: [&str; 3] = ["system", "light", "dark"];
pub const STYLES: [&str; 6] = ["classic", "fluent", "glass", "material", "metro", "aero"];

pub fn normalize_mode(m: &str) -> &'static str {
    MODES.into_iter().find(|x| *x == m).unwrap_or("system")
}
pub fn normalize_style(s: &str) -> &'static str {
    STYLES.into_iter().find(|x| *x == s).unwrap_or("classic")
}

// ---- Colours ----

pub const NONE: Color = 0; // "not set"
pub const WHITE: Color = 0xFFFF_FFFF;
pub const BLACK: Color = 0xFF00_0000;

pub const fn argb(a: u32, r: u32, g: u32, b: u32) -> Color {
    a << 24 | r << 16 | g << 8 | b
}
pub const fn rgb(r: u32, g: u32, b: u32) -> Color {
    argb(255, r, g, b)
}
const fn gray(v: u32) -> Color {
    rgb(v, v, v)
}
pub const fn alpha(a: u32, c: Color) -> Color {
    a << 24 | c & 0xFF_FFFF
}
fn parts(c: Color) -> [f32; 3] {
    [(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32]
}
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let (a, b, t) = (parts(a), parts(b), t.clamp(0.0, 1.0));
    let m = |i: usize| (a[i] + (b[i] - a[i]) * t).round_ties_even() as u32;
    rgb(m(0), m(1), m(2))
}
fn luminance(c: Color) -> f32 {
    let [r, g, b] = parts(c);
    (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0
}
// Colour of the GDI functions: 0x00BBGGRR.
pub fn colorref(c: Color) -> u32 {
    (c & 255) << 16 | c & 0xFF00 | c >> 16 & 255
}
// Darkens (or lightens) a colour until white (or black) text reads well on it.
fn for_white_text(mut c: Color) -> Color {
    for _ in 0..12 {
        if luminance(c) > 0.42 {
            c = mix(c, BLACK, 0.12);
        }
    }
    c
}
fn for_dark_bg(mut c: Color) -> Color {
    for _ in 0..12 {
        if luminance(c) < 0.45 {
            c = mix(c, WHITE, 0.12);
        }
    }
    c
}

// ---- Palettes ----

pub struct Palette {
    pub style: &'static str,
    pub dark: bool,
    pub bg: Color,
    pub fg: Color,
    pub sub: Color,
    pub track: Color,
    pub border: Color,
    pub surface: Color,
    pub hover: Color,
    pub pressed: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub header_fg: Color,
    pub menu_bg: Color,
    pub menu_hover: Color,
    pub menu_hover_text: Color,
    pub radius: f32,      // buttons (px at 96 dpi); 99 = capsule
    pub card_radius: f32, // cards
    pub window_corner: i32, // DWMWA_WINDOW_CORNER_PREFERENCE: 1 square, 2 round
    pub menu_rounded: bool,
    pub title_font: &'static str,
    pub big_font: &'static str,
    pub body_font: &'static str,
    pub header_font: &'static str,
    pub title_size: f32,
    pub big_size: f32,
    pub header_size: f32,
    pub bar_height: f32,
    pub bar_radius: f32,
    pub translucent: bool, // details window behind Acrylic when the effects are on
    pub tint: Color,       // Acrylic tint (alpha = opacity)
    pub settings_backdrop: i32, // DWMWA_SYSTEMBACKDROP_TYPE of the settings window: 0 none, 2 Mica, 3 Acrylic
    pub caption: Color,    // title bar (Windows 11)
    pub caption_text: Color,
    pub frame_border: Color,
    pub filled_buttons: bool, // buttons filled with the accent colour (Material)
    pub gloss: bool,          // Aero reflection
    pub shine: bool,          // Liquid Glass highlight and bright edge
    pub band: bool,           // Metro: title on a coloured tile band
    pub card_rows: bool,      // Material: rows on a raised card
    pub text_shadow: bool,    // halo behind text drawn over glass
}

impl Palette {
    // Background of the lists and number boxes.
    pub fn input(&self) -> Color {
        if self.dark { mix(self.surface, WHITE, 0.05) } else { mix(self.surface, self.bg, 0.55) }
    }
    pub fn square(&self) -> bool {
        self.window_corner == 1
    }
}

#[rustfmt::skip]
fn build(style: &'static str, dark: bool, src: Color) -> Palette {
    let mut p = Palette {
        style, dark, bg: NONE, fg: NONE, sub: NONE, track: NONE, border: NONE, surface: NONE, hover: NONE, pressed: NONE,
        accent: NONE, on_accent: NONE, header_fg: NONE, menu_bg: NONE, menu_hover: NONE, menu_hover_text: NONE,
        radius: 0.0, card_radius: 4.0, window_corner: 2, menu_rounded: false,
        title_font: "Segoe UI Semibold", big_font: "Segoe UI Light", body_font: "Segoe UI", header_font: "Segoe UI Semibold",
        title_size: 10.5, big_size: 32.0, header_size: 10.5, bar_height: 8.0, bar_radius: 4.0,
        translucent: false, tint: NONE, settings_backdrop: 0, caption: NONE, caption_text: NONE, frame_border: NONE,
        filled_buttons: false, gloss: false, shine: false, band: false, card_rows: false, text_shadow: false,
    };
    match style {
                "fluent" => {
                    p.bg = if dark { gray(32) } else { gray(243) };
                    p.fg = if dark { gray(255) } else { gray(27) };
                    p.sub = if dark { gray(197) } else { gray(96) };
                    p.track = if dark { gray(72) } else { gray(212) };
                    p.border = if dark { gray(64) } else { gray(222) };
                    p.surface = if dark { gray(45) } else { gray(251) };
                    p.hover = if dark { gray(52) } else { gray(240) };
                    p.pressed = if dark { gray(40) } else { gray(232) };
                    p.accent = if dark { for_dark_bg(src) } else { for_white_text(src) };
                    p.on_accent = if dark { BLACK } else { WHITE };
                    p.menu_bg = if dark { gray(44) } else { gray(249) };
                    p.menu_hover = if dark { gray(61) } else { gray(236) };
                    p.radius = 4.0; p.card_radius = 8.0; p.menu_rounded = true;
                    p.title_font = "Segoe UI Variable Display Semib"; p.big_font = "Segoe UI Variable Display Light";
                    p.body_font = "Segoe UI Variable Text"; p.header_font = "Segoe UI Variable Display Semib"; p.header_size = 11.0;
                    p.bar_height = 6.0; p.bar_radius = 3.0;
                    p.translucent = true;
                    p.tint = if dark { argb(175, 32, 32, 32) } else { argb(165, 243, 243, 243) };
                    p.settings_backdrop = 2;
            }
                "glass" => {
                    p.bg = if dark { rgb(26, 28, 34) } else { rgb(232, 236, 243) };
                    p.fg = if dark { rgb(245, 245, 247) } else { rgb(18, 18, 22) };
                    p.sub = if dark { rgb(168, 172, 182) } else { rgb(84, 88, 98) };
                    p.track = if dark { rgb(62, 66, 78) } else { rgb(206, 212, 224) };
                    p.border = if dark { rgb(78, 84, 98) } else { rgb(196, 204, 218) };
                    p.surface = if dark { rgb(40, 43, 52) } else { rgb(248, 250, 253) };
                    p.hover = if dark { rgb(52, 56, 68) } else { rgb(226, 232, 242) };
                    p.pressed = if dark { rgb(64, 69, 84) } else { rgb(212, 220, 234) };
                    p.accent = if dark { rgb(64, 156, 255) } else { rgb(0, 113, 227) };
                    p.on_accent = WHITE;
                    p.menu_bg = if dark { rgb(36, 39, 47) } else { rgb(242, 245, 250) };
                    p.menu_hover = if dark { rgb(58, 63, 77) } else { rgb(222, 229, 241) };
                    p.radius = 99.0; p.card_radius = 14.0; p.menu_rounded = true;
                    p.big_font = "Segoe UI Semilight";
                    p.bar_height = 8.0; p.bar_radius = 4.0;
                    p.translucent = true; p.shine = true; p.text_shadow = true;
                    p.tint = if dark { argb(105, 14, 14, 20) } else { argb(115, 255, 255, 255) };
                    p.settings_backdrop = 3;
                    p.frame_border = if dark { rgb(96, 102, 118) } else { rgb(214, 222, 236) };
            }
                "material" => {
                    // Material You: every colour is a tone of one source colour (the Windows accent colour).
                    let primary = if dark { for_dark_bg(mix(src, WHITE, 0.35)) } else { for_white_text(src) };
                    let mix_to = if dark { BLACK } else { WHITE };
                    p.bg = mix(src, mix_to, if dark { 0.90 } else { 0.94 });
                    p.surface = mix(src, mix_to, if dark { 0.80 } else { 0.86 });
                    p.hover = mix(src, mix_to, if dark { 0.72 } else { 0.78 });
                    p.pressed = mix(src, mix_to, if dark { 0.64 } else { 0.70 });
                    p.track = mix(src, mix_to, if dark { 0.66 } else { 0.76 });
                    p.border = mix(src, if dark { gray(140) } else { gray(120) }, 0.75);
                    p.fg = mix(src, if dark { WHITE } else { BLACK }, 0.88);
                    p.sub = mix(src, if dark { gray(196) } else { gray(72) }, 0.80);
                    p.accent = primary;
                    p.on_accent = if dark { mix(src, BLACK, 0.82) } else { WHITE };
                    p.header_fg = primary;
                    p.menu_bg = mix(src, mix_to, if dark { 0.84 } else { 0.90 });
                    p.menu_hover = mix(src, mix_to, if dark { 0.70 } else { 0.78 });
                    p.radius = 99.0; p.card_radius = 12.0; p.menu_rounded = true;
                    p.filled_buttons = true; p.card_rows = true;
                    p.title_size = 11.0; p.big_font = "Segoe UI"; p.big_size = 30.0; p.header_size = 11.0;
                    p.bar_height = 12.0; p.bar_radius = 6.0;
                    p.caption = p.bg; p.caption_text = p.fg; p.frame_border = p.bg;
            }
                "metro" => {
                    let tile = for_white_text(src);
                    p.bg = if dark { gray(17) } else { WHITE };
                    p.fg = if dark { WHITE } else { gray(17) };
                    p.sub = if dark { gray(160) } else { gray(100) };
                    p.track = if dark { gray(58) } else { gray(222) };
                    p.border = if dark { gray(130) } else { gray(120) };
                    p.surface = if dark { gray(30) } else { WHITE };
                    p.hover = if dark { gray(52) } else { gray(226) };
                    p.pressed = tile;
                    p.accent = if dark { for_dark_bg(src) } else { tile };
                    p.on_accent = WHITE;
                    p.menu_bg = if dark { gray(30) } else { WHITE };
                    p.menu_hover = tile;
                    p.menu_hover_text = WHITE;
                    p.radius = 0.0; p.card_radius = 0.0; p.window_corner = 1;
                    p.title_font = "Segoe UI Light"; p.title_size = 13.0; p.big_font = "Segoe UI Light"; p.big_size = 34.0;
                    p.body_font = "Segoe UI"; p.header_font = "Segoe UI Light"; p.header_size = 15.0;
                    p.bar_height = 6.0; p.bar_radius = 0.0;
                    p.band = true;
                    p.caption = tile; p.caption_text = WHITE; p.frame_border = tile;
            }
                "aero" => {
                    p.bg = if dark { rgb(22, 30, 42) } else { rgb(238, 243, 250) };
                    p.fg = if dark { rgb(240, 244, 250) } else { rgb(24, 28, 34) };
                    p.sub = if dark { rgb(150, 166, 188) } else { rgb(84, 96, 114) };
                    p.track = if dark { rgb(48, 60, 78) } else { rgb(212, 221, 233) };
                    p.border = if dark { rgb(88, 114, 150) } else { rgb(112, 138, 170) };
                    p.surface = if dark { rgb(40, 52, 70) } else { rgb(246, 249, 253) };
                    p.hover = if dark { rgb(52, 74, 104) } else { rgb(212, 234, 252) };
                    p.pressed = if dark { rgb(62, 90, 128) } else { rgb(184, 218, 246) };
                    p.accent = if dark { rgb(120, 186, 255) } else { rgb(0, 84, 166) };
                    p.on_accent = WHITE;
                    p.header_fg = if dark { rgb(150, 200, 255) } else { rgb(0, 51, 153) };
                    p.menu_bg = if dark { rgb(30, 40, 56) } else { rgb(241, 245, 251) };
                    p.menu_hover = if dark { rgb(52, 78, 114) } else { rgb(216, 235, 252) };
                    p.radius = 3.0; p.card_radius = 4.0;
                    p.title_font = "Segoe UI"; p.title_size = 11.0; p.big_font = "Segoe UI"; p.big_size = 30.0;
                    p.header_font = "Segoe UI"; p.header_size = 11.5;
                    p.bar_height = 10.0; p.bar_radius = 2.0;
                    p.translucent = true; p.gloss = true; p.text_shadow = true;
                    p.tint = if dark { argb(175, 18, 40, 78) } else { argb(145, 160, 198, 240) };
                    p.caption = if dark { rgb(32, 54, 88) } else { rgb(176, 205, 238) };
                    p.caption_text = p.fg;
                    p.frame_border = if dark { rgb(70, 110, 170) } else { rgb(96, 136, 186) };
            }
                _ => {
                    p.style = "classic";
                    p.bg = if dark { gray(32) } else { gray(249) };
                    p.fg = if dark { gray(242) } else { gray(26) };
                    p.sub = if dark { gray(160) } else { gray(96) };
                    p.track = if dark { gray(62) } else { gray(222) };
                    p.border = if dark { gray(70) } else { gray(200) };
                    p.surface = if dark { gray(45) } else { WHITE };
                    p.hover = if dark { gray(62) } else { gray(229) };
                    p.pressed = p.track;
                    p.accent = if dark { rgb(96, 205, 255) } else { rgb(0, 95, 184) };
                    p.on_accent = if dark { BLACK } else { WHITE };
                    p.menu_bg = if dark { gray(43) } else { gray(249) };
                    p.menu_hover = p.hover;
                    p.radius = 0.0;
            }
    }
    if p.header_fg == NONE { p.header_fg = p.fg; }
    p
}

// ---- Current look ----

thread_local! {
    static MODE: Cell<&'static str> = const { Cell::new("system") };
    static STYLE: Cell<&'static str> = const { Cell::new("classic") };
    static EFFECTS: Cell<bool> = const { Cell::new(true) };
    static VERSION: Cell<u32> = const { Cell::new(0) };
    static CACHE: RefCell<Vec<Rc<Palette>>> = const { RefCell::new(Vec::new()) };
    static WINDOWS: Cell<Option<Look>> = const { Cell::new(None) };
    static SCALE: Cell<f32> = const { Cell::new(0.0) };
}

pub fn mode() -> &'static str { MODE.get() }
pub fn style() -> &'static str { STYLE.get() }
pub fn effects() -> bool { EFFECTS.get() } // wanted by the user
pub fn version() -> u32 { VERSION.get() } // changes with every theme or style change (cached drawings)

pub fn set(mode: &str, style: &str, effects: bool) {
    MODE.set(normalize_mode(mode));
    STYLE.set(normalize_style(style));
    EFFECTS.set(effects);
    reset();
}

// Forgets the cached colours; also called when a Windows setting changes.
pub fn reset() {
    CACHE.with_borrow_mut(Vec::clear);
    VERSION.set(VERSION.get() + 1);
    WINDOWS.set(Some(Look::read()));
}

// What the app follows in the Windows settings.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    dark: bool,
    dark_bar: bool,
    transparency: bool,
    accent: Color,
}

impl Look {
    fn read() -> Look {
        let n = |name| win::reg_number(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", name);
        let accent = win::reg_number(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\DWM", "AccentColor");
        Look {
            dark: n("AppsUseLightTheme") == Some(0),
            dark_bar: n("SystemUsesLightTheme").unwrap_or(0) == 0,
            transparency: n("EnableTransparency") != Some(0),
            accent: accent.map_or(rgb(0, 120, 215), |c| rgb(c & 255, c >> 8 & 255, c >> 16 & 255)),
        }
    }
    fn get() -> Look {
        WINDOWS.get().unwrap_or_else(|| {
            WINDOWS.set(Some(Look::read()));
            Look::get()
        })
    }
}

// Windows sends "setting changed" for many unrelated reasons: tells whether the look really changed.
pub fn windows_look_changed() -> bool { WINDOWS.get() != Some(Look::read()) }
pub fn dark() -> bool { mode() == "dark" || (mode() == "system" && Look::get().dark) }
pub fn taskbar_dark() -> bool { Look::get().dark_bar }

pub fn palette() -> Rc<Palette> { palette_of(style(), dark()) }

pub fn palette_of(style: &'static str, dark: bool) -> Rc<Palette> {
    CACHE.with_borrow_mut(|c| {
        if let Some(p) = c.iter().find(|p| p.style == style && p.dark == dark) {
            return p.clone();
        }
        let p = Rc::new(build(style, dark, Look::get().accent));
        c.push(p.clone());
        p
    })
}

// Windows build number (22000+ = Windows 11).
pub fn windows_build() -> u32 {
    static B: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *B.get_or_init(|| match win::reg_get(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber") {
        Some(win::Value::Text(t)) => t.trim().parse().unwrap_or(0),
        _ => 0,
    })
}

// ---- Scale and fonts ----

// Display scale of Windows: 1 = 100 %.
pub fn scale() -> f32 {
    if SCALE.get() == 0.0 {
        unsafe {
            let dc = GetDC(std::ptr::null_mut());
            SCALE.set(GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.0);
            ReleaseDC(std::ptr::null_mut(), dc);
        }
    }
    SCALE.get()
}
pub fn force_scale(s: f32) { SCALE.set(s); }
pub fn px(v: i32) -> i32 { (v as f32 * scale()).round_ties_even() as i32 }

// Segoe UI replaces a family that is not installed (Segoe UI Variable before Windows 11).
fn installed(family: &str) -> String {
    thread_local!(static KNOWN: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) });
    KNOWN.with_borrow_mut(|k| {
        if let Some(f) = k.iter().find(|f| f.0 == family) {
            return f.1.clone();
        }
        let real = if gp::has_family(family) { family }
            else if family.contains("Semib") { "Segoe UI Semibold" }
            else if family.contains("Semil") { "Segoe UI Semilight" }
            else if family.contains("Light") { "Segoe UI Light" }
            else { "Segoe UI" };
        k.push((family.into(), real.into()));
        real.into()
    })
}

// Font for GDI+ drawing; size in points.
pub fn font(family: &str, points: f32) -> Rc<gp::Font> {
    gp::Font::get(&installed(family), points * scale() * 96.0 / 72.0)
}

// Font for controls and GDI text. Kept for the whole run: never delete it.
pub fn hfont(family: &str, points: f32) -> HFONT {
    thread_local!(static FONTS: RefCell<Vec<(String, i32, HFONT)>> = const { RefCell::new(Vec::new()) });
    let height = -(points * scale() * 96.0 / 72.0).round() as i32;
    let name = installed(family);
    FONTS.with_borrow_mut(|c| {
        if let Some(f) = c.iter().find(|f| f.0 == name && f.1 == height) {
            return f.2;
        }
        let f = unsafe { CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, 0, 0, w(&name).as_ptr()) };
        c.push((name, height, f));
        f
    })
}

// ---- Windows ----

fn dwm_int(h: HWND, attribute: i32, v: i32) -> bool {
    unsafe { DwmSetWindowAttribute(h, attribute as _, &v as *const i32 as *const c_void, 4) == 0 }
}
fn dwm_color(h: HWND, attribute: i32, c: Color) {
    dwm_int(h, attribute, if c == NONE { -1 } else { colorref(c) as i32 });
}

// Title bar of a normal window: dark or light, plus the style (corners, colours, Mica / Acrylic on Windows 11).
pub fn apply_title_bar(h: HWND) {
    let p = palette();
    if !dwm_int(h, 20, p.dark as i32) {
        dwm_int(h, 19, p.dark as i32);
    }
    if windows_build() >= 22000 {
        dwm_int(h, 33, p.square() as i32);
        dwm_color(h, 34, p.frame_border);
        dwm_color(h, 35, p.caption);
        dwm_color(h, 36, p.caption_text);
        if windows_build() >= 22621 {
            dwm_int(h, 38, if effects() && Look::get().transparency { p.settings_backdrop } else { 0 });
        }
    }
    // Redraw the frame so the change shows at once.
    unsafe { SetWindowPos(h, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED) };
}

// Corners and Acrylic of the details window. True: Windows blurs behind it, its background must be painted transparent.
pub fn apply_popup(h: HWND) -> bool {
    let p = palette();
    dwm_int(h, 33, p.window_corner);
    let want = p.translucent && effects() && windows_build() >= 17134 && Look::get().transparency;
    let on = want && set_acrylic(h, p.tint);
    if !on {
        set_acrylic(h, NONE);
    }
    on
}

// Corners and border of the right-click menu (Windows 11).
pub fn apply_menu_window(h: HWND) {
    if windows_build() >= 22000 {
        let p = palette();
        dwm_int(h, 33, if p.menu_rounded { 3 } else { 1 });
        dwm_color(h, 34, if p.style == "metro" { p.accent } else { p.border });
    }
}

// Acrylic blur behind the whole window (Windows 10 1803+); NONE turns it off.
fn set_acrylic(h: HWND, tint: Color) -> bool {
    #[repr(C)]
    struct Policy { state: i32, flags: i32, gradient: u32, animation: i32 }
    #[repr(C)]
    struct Data { attribute: i32, data: *const Policy, size: usize }
    type F = unsafe extern "system" fn(HWND, *const Data) -> i32;
    let p = Policy { state: if tint == NONE { 0 } else { 4 }, flags: 2, gradient: tint & 0xFF00_0000 | colorref(tint), animation: 0 };
    unsafe {
        let Some(f) = GetProcAddress(GetModuleHandleW(w("user32.dll").as_ptr()), c"SetWindowCompositionAttribute".as_ptr() as _) else { return false };
        std::mem::transmute::<_, F>(f)(h, &Data { attribute: 19, data: &p, size: size_of::<Policy>() }) != 0
    }
}

// Parts drawn by Windows (drop-down lists, scroll bars).
pub fn apply_native(h: HWND, combo: bool) {
    let name = if !dark() { "Explorer" } else if combo { "DarkMode_CFD" } else { "DarkMode_Explorer" };
    unsafe { SetWindowTheme(h, w(name).as_ptr(), std::ptr::null()) };
}

// Frame of the menus in dark or light (functions without a name, present since Windows 10 1903).
pub fn apply_menu_mode() {
    if windows_build() < 18362 {
        return;
    }
    unsafe {
        let lib = LoadLibraryExW(w("uxtheme.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if let (Some(set), Some(flush)) = (GetProcAddress(lib, 135 as _), GetProcAddress(lib, 136 as _)) {
            std::mem::transmute::<_, unsafe extern "system" fn(i32) -> i32>(set)(if dark() { 2 } else { 3 });
            std::mem::transmute::<_, unsafe extern "system" fn()>(flush)();
        }
    }
}
