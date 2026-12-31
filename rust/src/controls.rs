// Controls of the settings window, drawn in the current visual style. Buttons, switches, lists, links and style cards
// are the standard Windows controls with their drawing replaced, so keyboard use and screen readers keep working.

use crate::details::{self, state_text};
use crate::devices::{Reading, State};
use crate::draw::*;
use crate::gp::*;
use crate::lang::{self, t};
use crate::theme::{self, *};
use crate::track::{is_settling, Track};
use crate::win::{from_w, w};
use std::{cell::RefCell, collections::HashMap, ptr::{null, null_mut}, rc::Rc};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

const SS_NOPREFIX: u32 = 0x80;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Label,
    Hint,  // smaller contrast, a little more space below
    Title, // title of a card
    Toggle,
    Button,
    Link,
    Card(usize), // choice of a style
    Combo,
    Number,
    Status, // battery, name and state of the mouse
}

#[derive(Clone)]
struct Look {
    kind: Kind,
    hot: bool,
    knob: f32,      // switch: 0 = off, 1 = on (moves during the animation)
    prefix: String, // link: plain text before it
    preview: Option<(String, Rc<Bitmap>)>,
}

// Content of the status card.
#[derive(Default, Clone)]
pub struct Status {
    pub current: Reading,
    pub track: Option<Track>,
    pub times: String, // last and next reading
    pub right: i32,    // where the button starts
}

thread_local! {
    static LOOKS: RefCell<HashMap<usize, Look>> = RefCell::new(HashMap::new());
    static STATUS: RefCell<Status> = RefCell::new(Status::default());
}

fn look(h: HWND) -> Option<Look> {
    LOOKS.with_borrow(|l| l.get(&(h as usize)).cloned())
}

fn with_look(h: HWND, f: impl FnOnce(&mut Look)) {
    LOOKS.with_borrow_mut(|l| {
        if let Some(x) = l.get_mut(&(h as usize)) {
            f(x);
        }
    });
}

pub fn redraw(h: HWND) {
    unsafe { InvalidateRect(h, null(), 0) };
}

pub fn text_of(h: HWND) -> String {
    let mut b = vec![0u16; unsafe { GetWindowTextLengthW(h) } as usize + 1];
    unsafe { GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32) };
    from_w(&b)
}

pub fn set_text(h: HWND, text: &str) {
    if text_of(h) != text {
        unsafe { SetWindowTextW(h, w(text).as_ptr()) };
    }
}

pub fn set_prefix(h: HWND, text: &str) {
    with_look(h, |l| l.prefix = text.into());
    redraw(h);
}

pub fn set_status(h: HWND, s: Status) {
    // Text read by screen readers.
    let (name, state, level, ..) = status_texts(&s);
    set_text(h, &[name, state, level].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(", "));
    STATUS.set(s);
    redraw(h);
}

pub fn register(class: &str, proc: WNDPROC, icon: HICON) {
    unsafe {
        let name = w(class);
        let mut c: WNDCLASSW = std::mem::zeroed();
        c.lpfnWndProc = proc;
        c.hInstance = GetModuleHandleW(null());
        c.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        c.hIcon = icon;
        c.lpszClassName = name.as_ptr();
        RegisterClassW(&c);
    }
}

pub fn window(class: &str, parent: HWND, id: i32, style: u32, ex: u32) -> HWND {
    unsafe {
        CreateWindowExW(ex, w(class).as_ptr(), null(), WS_CHILD | WS_VISIBLE | style, 0, 0, 10, 10, parent, id as usize as HMENU, GetModuleHandleW(null()), null())
    }
}

pub fn create(kind: Kind, parent: HWND, id: i32) -> HWND {
    let tab = WS_TABSTOP;
    let h = match kind {
        Kind::Label | Kind::Hint | Kind::Title => return window("STATIC", parent, id, SS_NOPREFIX, 0),
        Kind::Number => return number(parent, id),
        Kind::Status => window("STATIC", parent, id, SS_NOPREFIX | WS_CLIPSIBLINGS, 0),
        Kind::Toggle => window("BUTTON", parent, id, tab | BS_AUTOCHECKBOX as u32, 0),
        // Not a radio button: those change the choice as soon as the keyboard reaches them.
        Kind::Card(_) => window("BUTTON", parent, id, tab | BS_CHECKBOX as u32, 0),
        Kind::Button | Kind::Link => window("BUTTON", parent, id, tab | BS_PUSHBUTTON as u32, 0),
        Kind::Combo => window("COMBOBOX", parent, id, tab | WS_VSCROLL | (CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS) as u32, 0),
    };
    LOOKS.with_borrow_mut(|l| l.insert(h as usize, Look { kind, hot: false, knob: 0.0, prefix: String::new(), preview: None }));
    unsafe {
        SetWindowSubclass(h, Some(sub_proc), 1, 0);
        if kind == Kind::Combo {
            SendMessageW(h, CB_SETITEMHEIGHT, usize::MAX, px(22) as LPARAM);
            SendMessageW(h, CB_SETITEMHEIGHT, 0, px(22) as LPARAM);
        }
    }
    h
}

// The standard controls sometimes draw themselves outside WM_PAINT: hidden during these messages, then redrawn here.
unsafe fn quiet(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let style = GetWindowLongW(h, GWL_STYLE) as u32;
    if style & WS_VISIBLE == 0 {
        return DefSubclassProc(h, msg, wp, lp);
    }
    SetWindowLongW(h, GWL_STYLE, (style & !WS_VISIBLE) as i32);
    let r = DefSubclassProc(h, msg, wp, lp);
    SetWindowLongW(h, GWL_STYLE, GetWindowLongW(h, GWL_STYLE) | WS_VISIBLE as i32);
    redraw(h);
    r
}

const ANIMATION: usize = 77;

fn animations() -> bool {
    let mut on = 0i32;
    unsafe { SystemParametersInfoW(SPI_GETUIEFFECTS, 0, &mut on as *mut i32 as _, 0) };
    on != 0
}

pub fn checked(h: HWND) -> bool {
    unsafe { SendMessageW(h, BM_GETCHECK, 0, 0) == BST_CHECKED as LRESULT }
}

pub fn set_checked(h: HWND, on: bool) {
    if checked(h) != on {
        unsafe { SendMessageW(h, BM_SETCHECK, on as usize, 0) };
    }
}

unsafe extern "system" fn sub_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let Some(l) = look(h) else { return DefSubclassProc(h, msg, wp, lp) };
    let button = matches!(l.kind, Kind::Toggle | Kind::Button | Kind::Link | Kind::Card(_));
    match msg {
        WM_NCDESTROY => {
            LOOKS.with_borrow_mut(|x| x.remove(&(h as usize)));
            RemoveWindowSubclass(h, Some(sub_proc), 1);
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT | WM_PRINTCLIENT => {
            paint(h, msg, wp, |c, cw, ch| draw(h, &l, c, cw, ch));
            return 0;
        }
        WM_MOUSEMOVE => {
            if !l.hot {
                with_look(h, |l| l.hot = true);
                redraw(h);
            }
            TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
        }
        WM_MOUSELEAVE => {
            with_look(h, |l| l.hot = false);
            redraw(h);
        }
        WM_SETCURSOR if matches!(l.kind, Kind::Link | Kind::Card(_)) => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            return 1;
        }
        // Enter chooses a style, like the space bar.
        WM_GETDLGCODE if matches!(l.kind, Kind::Card(_)) && lp != 0 && (*(lp as *const MSG)).wParam == VK_RETURN as usize => {
            return DefSubclassProc(h, msg, wp, lp) | DLGC_WANTMESSAGE as LRESULT;
        }
        WM_KEYDOWN if matches!(l.kind, Kind::Card(_)) && wp == VK_RETURN as usize => {
            SendMessageW(h, BM_CLICK, 0, 0);
            return 0;
        }
        WM_CHAR if matches!(l.kind, Kind::Card(_)) && wp == VK_RETURN as usize => return 0,
        WM_TIMER if wp == ANIMATION => {
            let target = checked(h) as i32 as f32;
            let mut knob = l.knob + (target - l.knob).signum() * 0.14;
            if (target - knob).abs() < 0.15 {
                knob = target;
                KillTimer(h, ANIMATION);
            }
            with_look(h, |l| l.knob = knob);
            redraw(h);
            return 0;
        }
        BM_SETCHECK if button => {
            let r = quiet(h, msg, wp, lp);
            if l.kind == Kind::Toggle && IsWindowVisible(h) != 0 && animations() {
                SetTimer(h, ANIMATION, 15, None);
            } else {
                with_look(h, |l| l.knob = wp as f32);
            }
            return r;
        }
        BM_SETSTATE | BM_SETSTYLE | WM_ENABLE | WM_SETTEXT | WM_UPDATEUISTATE | WM_SETFOCUS | WM_KILLFOCUS if button => return quiet(h, msg, wp, lp),
        WM_ENABLE | WM_SETFOCUS | WM_KILLFOCUS | WM_UPDATEUISTATE | CB_SETCURSEL | CB_SHOWDROPDOWN if l.kind == Kind::Combo => {
            let r = DefSubclassProc(h, msg, wp, lp);
            redraw(h);
            return r;
        }
        // Scrolling a page must not change the setting that happens to be under the mouse.
        WM_MOUSEWHEEL if l.kind == Kind::Combo && SendMessageW(h, CB_GETDROPPEDSTATE, 0, 0) == 0 && crate::settings_window::wheel(wp) => return 0,
        _ => {}
    }
    DefSubclassProc(h, msg, wp, lp)
}

// The control has the keyboard and Windows wants it shown (after Tab was used).
fn focus_cue(h: HWND) -> bool {
    unsafe { GetFocus() == h && SendMessageW(h, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS as LRESULT == 0 }
}

// Colour behind a control: a card, or the window itself.
fn back(h: HWND, p: &Palette) -> Color {
    unsafe {
        let mut class = [0u16; 32];
        GetClassNameW(GetParent(h), class.as_mut_ptr(), 32);
        if from_w(&class) == "MouseBatteryTraySettings" { p.bg } else { p.surface }
    }
}

fn font_of(h: HWND) -> HFONT {
    unsafe { SendMessageW(h, WM_GETFONT, 0, 0) as HFONT }
}

fn draw(h: HWND, l: &Look, c: &Canvas, cw: i32, ch: i32) {
    let p = &*theme::palette();
    let enabled = unsafe { IsWindowEnabled(h) } != 0;
    let text = text_of(h);
    match l.kind {
        Kind::Toggle => draw_toggle(h, l, c, cw, ch, p, enabled, &text),
        Kind::Button => draw_button(h, l, c, cw, ch, p, enabled, &text),
        Kind::Link => draw_link(h, l, c, cw, ch, p, enabled, &text),
        Kind::Card(i) => draw_card(h, l, c, cw, ch, p, i, &text),
        Kind::Combo => draw_combo(h, l, c, cw, ch, p, enabled),
        Kind::Status => STATUS.with_borrow(|s| draw_status(h, c, cw, ch, p, s)),
        _ => {}
    }
}

// ---- Switch: text on the left, switch on the right. The whole row can be clicked. ----

pub fn toggle_height(h: HWND, width: i32) -> i32 {
    let s = scale();
    let text = measure(&text_of(h), font_of(h), width - px(40) - (14.0 * s) as i32 - px(4)).1;
    px(32).max(text + (8.0 * s) as i32)
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle(h: HWND, l: &Look, c: &Canvas, cw: i32, ch: i32, p: &Palette, enabled: bool, text: &str) {
    let (s, g, font) = (scale(), &c.g, font_of(h));
    g.clear(p.surface);
    g.smooth(OFFSET_HIGH_QUALITY);
    let sw = px(40);
    let tw = cw - sw - (14.0 * s) as i32 - px(4);
    let th = measure(text, font, tw).1;

    let (sh, line) = (20.0 * s, (1.2 * s).round().max(1.0));
    let r = rect((cw - sw) as f32 + line / 2.0, (ch as f32 - sh) / 2.0, sw as f32 - line, sh);
    let radius = if p.square() { 0.0 } else if p.gloss { 4.0 * s } else { sh / 2.0 };
    let off = if l.hot { p.hover } else { p.input() };
    let on = if l.hot { mix(p.accent, p.fg, 0.12) } else { p.accent };
    let path = Path::rounded(r, radius);
    g.fill(&Brush::solid(mix(off, on, l.knob)), &path);
    g.stroke(&Pen::new(mix(p.sub, on, l.knob), line), &path);
    let d = if l.hot { 14.0 } else { 12.0 } * s;
    let inset = (sh - d) / 2.0;
    let k = rect(r.x + inset + (r.w - 2.0 * inset - d) * l.knob, r.y + inset, d, d);
    let kr = if p.square() { 0.0 } else if p.gloss { 3.0 * s } else { d / 2.0 };
    g.fill(&Brush::solid(mix(p.sub, p.on_accent, l.knob)), &Path::rounded(k, kr));
    if focus_cue(h) {
        g.stroke(&Pen::new(p.fg, line), &Path::rounded(r.inflate(3.0 * s), if radius > 0.0 { radius + 3.0 * s } else { 0.0 }));
    }
    c.text(text, font, area(0, (ch - th) / 2, tw, th), if enabled { p.fg } else { p.sub }, WRAP);
}

// ---- Button (square, rounded, capsule, filled, glossy) ----

pub fn button_size(h: HWND) -> (i32, i32) {
    let (tw, th) = measure(&text_of(h), font_of(h), 0);
    (tw + px(39), th + px(16))
}

#[allow(clippy::too_many_arguments)]
fn draw_button(h: HWND, l: &Look, c: &Canvas, cw: i32, ch: i32, p: &Palette, enabled: bool, text: &str) {
    let (s, g) = (scale(), &c.g);
    g.clear(back(h, p));
    g.smooth(OFFSET_HIGH_QUALITY);
    let down = enabled && unsafe { SendMessageW(h, BM_GETSTATE, 0, 0) } & BST_PUSHED as LRESULT != 0;
    let metro = p.style == "metro";
    let bw = if metro { (2.0 * s).round().max(2.0) } else { hairline() };
    let r = rect(0.0, 0.0, cw as f32, ch as f32).inflate(-bw / 2.0);
    let radius = if p.radius >= 99.0 { r.h / 2.0 } else { p.radius * s };
    let filled = p.filled_buttons || (metro && down);
    let (fill, color, border) = if !enabled {
        (if filled { mix(p.accent, p.bg, 0.65) } else { p.surface }, p.sub, mix(p.border, p.bg, 0.4))
    } else if filled {
        let f = if down { mix(p.accent, p.on_accent, 0.22) } else if l.hot { mix(p.accent, p.on_accent, 0.12) } else { p.accent };
        (f, p.on_accent, f)
    } else {
        (if down { p.pressed } else if l.hot { p.hover } else { p.surface }, p.fg, if metro && l.hot { p.fg } else { p.border })
    };
    let path = Path::rounded(r, radius);
    g.fill(&Brush::solid(fill), &path);
    if p.gloss || p.shine {
        // Aero: brighter upper half; Liquid Glass: soft highlight fading downwards.
        let top = rect(r.x, r.y, r.w, if p.gloss { r.h / 2.0 } else { r.h * 0.7 });
        let (a1, a2) = match (p.gloss, p.dark) { (true, true) => (60, 20), (true, false) => (170, 70), (false, true) => (40, 0), _ => (120, 0) };
        g.scoped(|| {
            g.clip(&path);
            g.fill_rect(&Brush::linear(rect(top.x, top.y - 1.0, top.w, top.h + 2.0), alpha(a1, WHITE), alpha(a2, WHITE), 90.0), top);
        });
    }
    if !filled || p.gloss {
        g.stroke(&Pen::new(border, bw), &path);
    }
    if focus_cue(h) {
        let i = 3.0 * s;
        g.stroke(&Pen::new(if filled { p.on_accent } else { p.accent }, s.max(1.0)).dotted(), &Path::rounded(r.inflate(-i), (radius - i).max(0.0)));
    }
    c.text(text, font_of(h), area(0, 0, cw, ch), color, ONE | DT_CENTER | DT_VCENTER);
}

// ---- Link ----

pub fn link_size(h: HWND) -> (i32, i32) {
    let prefix = look(h).map_or(String::new(), |l| l.prefix);
    let (tw, th) = measure(&(prefix + &text_of(h)), font_of(h), 0);
    (tw + px(3), th + px(2))
}

#[allow(clippy::too_many_arguments)]
fn draw_link(h: HWND, l: &Look, c: &Canvas, cw: i32, ch: i32, p: &Palette, enabled: bool, text: &str) {
    let font = font_of(h);
    c.g.clear(back(h, p));
    let (pw, th) = measure(&l.prefix, font, 0);
    let pw = if l.prefix.is_empty() { 0 } else { pw };
    c.text(&l.prefix, font, area(0, 0, cw, ch), p.sub, ONE);
    c.text(text, font, area(pw, 0, cw - pw, ch), if enabled { p.accent } else { p.sub }, ONE | DT_END_ELLIPSIS);
    let tw = measure(text, font, 0).0.min(cw - pw);
    let y = (th - px(2)) as f32;
    c.g.fill_rect(&Brush::solid(p.accent), rect(pw as f32, y, tw as f32, hairline()));
    if focus_cue(h) {
        c.focus_rect(area(pw, 0, cw - pw, ch));
    }
}

// ---- Drop-down list ----

fn item_text(h: HWND, i: usize) -> String {
    unsafe {
        let n = SendMessageW(h, CB_GETLBTEXTLEN, i, 0);
        if n < 0 {
            return String::new();
        }
        let mut b = vec![0u16; n as usize + 1];
        SendMessageW(h, CB_GETLBTEXT, i, b.as_mut_ptr() as LPARAM);
        from_w(&b)
    }
}

pub fn items(h: HWND) -> Vec<String> {
    let n = unsafe { SendMessageW(h, CB_GETCOUNT, 0, 0) };
    (0..n.max(0) as usize).map(|i| item_text(h, i)).collect()
}

pub fn selected(h: HWND) -> usize {
    unsafe { SendMessageW(h, CB_GETCURSEL, 0, 0) }.max(0) as usize
}

// Rebuilt only when something changed: an open list must not flicker after each reading.
pub fn set_items(h: HWND, list: &[String], select: usize) {
    unsafe {
        if items(h) != list {
            SendMessageW(h, CB_RESETCONTENT, 0, 0);
            for i in list {
                SendMessageW(h, CB_ADDSTRING, 0, w(i).as_ptr() as LPARAM);
            }
            SendMessageW(h, CB_SETCURSEL, select, 0);
        } else if selected(h) != select {
            SendMessageW(h, CB_SETCURSEL, select, 0);
        }
    }
}

fn draw_combo(h: HWND, l: &Look, c: &Canvas, cw: i32, ch: i32, p: &Palette, enabled: bool) {
    let s = scale();
    let open = unsafe { SendMessageW(h, CB_GETDROPPEDSTATE, 0, 0) != 0 || GetFocus() == h };
    input(&c.g, cw, ch, p, l.hot, open, enabled);
    let (pad, arrow) = ((9.0 * s) as i32, (26.0 * s) as i32);
    chevron(&c.g, cw as f32 - arrow as f32 / 2.0 - s, ch as f32 / 2.0, 9.0 * s, false, if enabled { p.sub } else { p.border });
    c.text(&item_text(h, selected(h)), font_of(h), area(pad, 0, cw - pad - arrow, ch), if enabled { p.fg } else { p.sub }, ONE | DT_VCENTER | DT_END_ELLIPSIS);
}

// WM_DRAWITEM of the open list.
pub unsafe fn draw_item(lp: LPARAM) {
    let d = &*(lp as *const DRAWITEMSTRUCT);
    if d.CtlType != ODT_COMBOBOX || d.itemID == u32::MAX || d.itemState & ODS_COMBOBOXEDIT != 0 {
        return;
    }
    let (p, s, r) = (theme::palette(), scale(), d.rcItem);
    let sel = d.itemState & ODS_SELECTED != 0;
    FillRect(d.hDC, &r, brush(if sel { p.menu_hover } else { p.input() }));
    SetBkMode(d.hDC, TRANSPARENT as i32);
    SetTextColor(d.hDC, colorref(if sel && p.menu_hover_text != NONE { p.menu_hover_text } else { p.fg }));
    let mut tr = area(r.left + (8.0 * s) as i32, r.top, width(&r) - (10.0 * s) as i32, height(&r));
    let old = SelectObject(d.hDC, font_of(d.hwndItem));
    DrawTextW(d.hDC, w(&item_text(d.hwndItem, d.itemID as usize)).as_ptr(), -1, &mut tr, ONE | DT_VCENTER | DT_END_ELLIPSIS);
    SelectObject(d.hDC, old);
}

// ---- One choice of the Styles tab: a live preview of the details window in that style ----

thread_local!(static WALL: RefCell<Option<Rc<Wallpaper>>> = const { RefCell::new(None) });

fn wallpaper(w: i32, h: i32) -> Rc<Wallpaper> {
    WALL.with_borrow_mut(|c| match c {
        Some(x) if (x.w, x.h) == (w, h) => x.clone(),
        _ => c.insert(Rc::new(Wallpaper::new(w, h, 6))).clone(),
    })
}

// Drawn once per size and theme: it is the slow part of the card.
fn card_preview(h: HWND, l: &Look, style: &'static str, w: i32, ht: i32) -> Rc<Bitmap> {
    let key = format!("{w}/{ht}/{}/{}/{}/{}", theme::version(), lang::code(), crate::settings::green_level(), crate::settings::yellow_level());
    if let Some((_, b)) = l.preview.as_ref().filter(|p| p.0 == key) {
        return b.clone();
    }
    let (s, wall, bmp) = (scale(), wallpaper(w, ht), Rc::new(Bitmap::new(w, ht)));
    let g = bmp.gfx();
    g.smooth(OFFSET_HIGH_QUALITY);
    g.image(&wall.sharp, wall.all(), wall.all());
    let sample = Reading {
        state: State::Ok, percent: 72, millivolts: 3920, name: "Wireless Mouse".into(), connection: "2.4 GHz wireless receiver".into(), ..Default::default()
    };
    let p = theme::palette_of(style, theme::dark());
    let ph = ht as f32 - 18.0 * s;
    let pw = ph * 310.0 / 237.0;
    details::paint_preview(&g, rect((w as f32 - pw) / 2.0, 9.0 * s, pw, ph), &p, theme::effects() && p.translucent, &sample, None, &wall);
    with_look(h, |l| l.preview = Some((key, bmp.clone())));
    bmp
}

#[allow(clippy::too_many_arguments)]
fn draw_card(h: HWND, l: &Look, c: &Canvas, cw: i32, ch: i32, p: &Palette, index: usize, title: &str) {
    let (s, g, sel) = (scale(), &c.g, checked(h));
    g.clear(p.bg);
    g.smooth(OFFSET_HIGH_QUALITY);
    let bw = if sel { (2.0 * s).round().max(2.0) } else { hairline() };
    let radius = p.card_radius.min(12.0) * s;
    let path = Path::rounded(rect(0.0, 0.0, cw as f32, ch as f32).inflate(-bw / 2.0), radius);
    g.fill(&Brush::solid(if l.hot && !sel { p.hover } else { p.surface }), &path);
    g.stroke(&Pen::new(if sel { p.accent } else { p.border }, bw), &path);

    let pad = px(8);
    let (sw, sh) = (cw - 2 * pad, px(108));
    let strip = rect(pad as f32, pad as f32, sw as f32, sh as f32);
    let preview = card_preview(h, l, STYLES[index], sw, sh);
    g.scoped(|| {
        g.clip(&Path::rounded(strip, (radius - pad as f32 / 2.0).max(0.0)));
        g.image(&preview, strip, rect(0.0, 0.0, sw as f32, sh as f32));
    });
    if sel {
        // Check badge in the corner of the preview.
        let d = 18.0 * s;
        let (x, y) = (strip.right() - d - 5.0 * s, strip.y + 5.0 * s);
        g.fill_ellipse(&Brush::solid(p.accent), rect(x, y, d, d));
        g.lines(&Pen::new(p.on_accent, 1.8 * s).round(), &[(x + d * 0.28, y + d * 0.52), (x + d * 0.44, y + d * 0.68), (x + d * 0.73, y + d * 0.35)]);
    }
    let bold = theme::hfont(if p.style == "metro" { "Segoe UI Semilight" } else { "Segoe UI Semibold" }, 9.5);
    let (x, ty) = (pad + px(3), pad + sh + px(6));
    c.text(title, bold, area(x, ty, cw - pad - x, px(20)), p.fg, ONE | DT_END_ELLIPSIS);
    let ty = ty + px(20);
    c.text(&t(&format!("Style.{}.Desc", STYLES[index])), font_of(h), area(x, ty, cw - pad - x - px(4), ch - ty - pad / 2), p.sub, WRAP | DT_END_ELLIPSIS);
    if focus_cue(h) {
        let i = (3.0 * s) as i32;
        c.focus_rect(area(i, i, cw - 2 * i, ch - 2 * i));
    }
}

// ---- Status card: battery, name, state and level of the displayed mouse ----

// Name, state, level as text, level (-1 = unknown), and whether it is current.
fn status_texts(st: &Status) -> (String, String, String, i32, bool) {
    let (cur, track) = (&st.current, st.track.as_ref());
    let ok = cur.state == State::Ok;
    let charging = ok && cur.charging;
    let settling = is_settling(cur, track);
    let live = ok && !settling && (!charging || !cur.voltage_based || cur.full);
    let known = if live { Some(cur) } else { track.and_then(|t| t.last_trusted.as_ref()) };
    let level = known.map_or(-1, |k| if live && cur.full { 100 } else { k.percent });
    let named = !cur.name.is_empty();
    let name = if named { cur.name.clone() } else { track.map_or_else(|| t("NoMouse"), |t| t.name.clone()) };
    let mut state = if named || track.is_some() { state_text(cur, track) } else { String::new() };
    if !live && level >= 0 && !charging && !settling {
        state = format!("{state} · {}", t("LastKnown"));
    }
    (name, state, if level < 0 { "—".into() } else { lang::pct(level) }, level, live)
}

fn draw_status(h: HWND, c: &Canvas, cw: i32, ch: i32, p: &Palette, st: &Status) {
    let (s, g, font) = (scale(), &c.g, font_of(h));
    let (name, state, pct, level, live) = status_texts(st);
    let cur = &st.current;
    let charging = cur.state == State::Ok && cur.charging;
    g.clear(p.bg);
    card(g, &area(0, 0, cw, ch), p);

    // Battery
    let corner = |r: f32| if p.square() { 0.0 } else { r };
    let body = rect(20.0 * s, ch as f32 / 2.0 - 16.0 * s, 60.0 * s, 32.0 * s);
    let outline = if level < 0 && !charging { p.border } else { p.sub };
    g.stroke(&Pen::new(outline, 2.0 * s), &Path::rounded(body, corner(7.0 * s)));
    g.fill(&Brush::solid(outline), &Path::rounded(rect(body.right() + 2.5 * s, body.y + 10.0 * s, 4.0 * s, 12.0 * s), corner(1.5 * s)));
    let inner = body.inflate(-4.5 * s);
    let fw = if charging && cur.voltage_based { inner.w } else if level > 0 { (inner.w * level as f32 / 100.0).max(5.0 * s) } else { 0.0 };
    let fill = if charging && !cur.full { CHARGE_BLUE } else if live { level_color(level) } else { p.border };
    if fw > 0.0 {
        g.fill(&Brush::solid(fill), &Path::rounded(rect(inner.x, inner.y, fw, inner.h), corner((3.5 * s).min(fw / 2.0))));
    }
    if charging {
        g.fill_polygon(&Brush::solid(WHITE), &bolt(rect(body.x + body.w / 2.0 - 7.0 * s, body.y + 5.0 * s, 14.0 * s, 22.0 * s)));
    }

    // Level, left of the button
    let mut right = st.right - (22.0 * s) as i32;
    let left = (102.0 * s) as i32;
    let big = theme::hfont(p.big_font, 24.0);
    let z = measure(&pct, big, 0).0;
    c.text(&pct, big, area(right - z, 0, z + px(2), ch), if live && level >= 0 { p.fg } else { p.sub }, ONE | DT_VCENTER);
    right -= z + (12.0 * s) as i32;

    // Name, state, times
    let title = theme::hfont(p.title_font, 12.0);
    let one = ONE | DT_END_ELLIPSIS;
    let (h1, h2, sp) = (measure(&name, title, 0).1, measure("X", font, 0).1, (2.0 * s) as i32);
    let lines = !state.is_empty() as i32 + !st.times.is_empty() as i32;
    let mut y = (ch - h1 - lines * (h2 + sp)) / 2;
    c.text(&name, title, area(left, y, right - left, h1), p.fg, one);
    y += h1 + sp;
    if !state.is_empty() {
        let d = 7.0 * s;
        let dot = if live || charging { fill } else { p.sub };
        g.fill_ellipse(&Brush::solid(dot), rect(left as f32 + s, y as f32 + (h2 as f32 - d) / 2.0 + s * 0.5, d, d));
        let dx = (14.0 * s) as i32;
        c.text(&state, font, area(left + dx, y, right - left - dx, h2), p.fg, one);
        y += h2 + sp;
    }
    c.text(&st.times, font, area(left, y, right - left, h2), p.sub, one);
}

// ---- Number box: an edit field between 0 and 100, with arrows, followed by "%" ----

pub const NUMBER_CHANGED: u32 = 0x700; // notification code sent to the parent
const STEP: i32 = 5;

#[derive(Clone, Copy)]
struct Number {
    edit: HWND,
    label: HWND,
    min: i32,
    max: i32,
    value: i32,
    hot: i32, // arrow under the mouse: 0 up, 1 down, -1 none
}

thread_local!(static NUMBERS: RefCell<HashMap<usize, Number>> = RefCell::new(HashMap::new()));

fn num(h: HWND) -> Option<Number> {
    NUMBERS.with_borrow(|n| n.get(&(h as usize)).copied())
}

fn number(parent: HWND, id: i32) -> HWND {
    register("MouseBatteryTrayNumber", Some(number_proc), null_mut());
    let h = window("MouseBatteryTrayNumber", parent, id, WS_CLIPCHILDREN, WS_EX_CONTROLPARENT);
    // Invisible text just before the field: the name given by screen readers.
    let label = window("STATIC", h, 0, 0, 0);
    let edit = window("EDIT", h, 1, WS_TABSTOP | (ES_NUMBER | ES_CENTER | ES_AUTOHSCROLL) as u32, 0);
    unsafe {
        MoveWindow(label, 0, 0, 0, 0, 0);
        SendMessageW(edit, EM_SETLIMITTEXT, 3, 0);
        SetWindowSubclass(edit, Some(edit_proc), 1, 0);
    }
    NUMBERS.with_borrow_mut(|n| n.insert(h as usize, Number { edit, label, min: 0, max: 100, value: -1, hot: -1 }));
    h
}

pub fn number_edit(h: HWND) -> HWND {
    num(h).map_or(null_mut(), |n| n.edit)
}

pub fn number_value(h: HWND) -> i32 {
    num(h).map_or(0, |n| n.value)
}

pub fn set_number_name(h: HWND, name: &str) {
    if let Some(n) = num(h) {
        set_text(n.label, name);
    }
}

// Sets the range and the value, without telling the parent.
pub fn set_number(h: HWND, min: i32, max: i32, value: i32) {
    NUMBERS.with_borrow_mut(|n| {
        if let Some(n) = n.get_mut(&(h as usize)) {
            (n.min, n.max, n.value) = (min, max, value);
        }
    });
    set_text(number_edit(h), &value.to_string());
}

pub fn number_size() -> (i32, i32) {
    (px(82), measure("0", theme::hfont(theme::palette().body_font, 9.0), 0).1 + px(8))
}

fn box_width() -> i32 {
    px(62)
}

fn change(h: HWND, value: i32) {
    let Some(n) = num(h) else { return };
    let v = value.clamp(n.min, n.max);
    set_text(n.edit, &v.to_string());
    if v != n.value {
        NUMBERS.with_borrow_mut(|m| {
            if let Some(n) = m.get_mut(&(h as usize)) {
                n.value = v;
            }
        });
        unsafe { SendMessageW(GetParent(h), WM_COMMAND, (GetDlgCtrlID(h) as u32 & 0xFFFF | NUMBER_CHANGED << 16) as usize, h as LPARAM) };
    }
}

// Takes the typed number into account (left as it was when nothing readable was typed).
fn commit(h: HWND) {
    if let Some(n) = num(h) {
        change(h, text_of(n.edit).trim().parse().unwrap_or(n.value));
    }
}

fn step(h: HWND, by: i32) {
    if let Some(n) = num(h) {
        change(h, text_of(n.edit).trim().parse().unwrap_or(n.value) + by);
    }
}

unsafe extern "system" fn edit_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let parent = GetParent(h);
    match msg {
        WM_GETDLGCODE if lp != 0 && (*(lp as *const MSG)).wParam == VK_RETURN as usize => return DefSubclassProc(h, msg, wp, lp) | DLGC_WANTMESSAGE as LRESULT,
        WM_KEYDOWN if wp == VK_RETURN as usize => {
            commit(parent);
            return 0;
        }
        WM_CHAR if wp == VK_RETURN as usize => return 0,
        WM_KEYDOWN if wp == VK_UP as usize || wp == VK_DOWN as usize => {
            step(parent, if wp == VK_UP as usize { STEP } else { -STEP });
            return 0;
        }
        WM_MOUSEWHEEL => {
            if !crate::settings_window::wheel(wp) {
                step(parent, if (wp >> 16) as i16 > 0 { STEP } else { -STEP });
            }
            return 0;
        }
        WM_SETFOCUS => redraw(parent),
        WM_KILLFOCUS => {
            commit(parent);
            redraw(parent);
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(edit_proc), 1);
        }
        _ => {}
    }
    DefSubclassProc(h, msg, wp, lp)
}

fn arrow_at(lp: LPARAM, h: HWND) -> i32 {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    let bw = box_width();
    if x < bw - px(18) || x >= bw { -1 } else { (y >= height(&client(h)) / 2) as i32 }
}

unsafe extern "system" fn number_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(n) = num(h) else { return DefWindowProcW(h, msg, wp, lp) };
    let set_hot = |v: i32| {
        if v != n.hot {
            NUMBERS.with_borrow_mut(|m| {
                if let Some(n) = m.get_mut(&(h as usize)) {
                    n.hot = v;
                }
            });
            redraw(h);
        }
    };
    const REPEAT: usize = 1;
    match msg {
        WM_NCDESTROY => {
            NUMBERS.with_borrow_mut(|m| m.remove(&(h as usize)));
        }
        WM_ERASEBKGND => return 1,
        WM_SIZE | WM_SETFONT => {
            let r = client(h);
            if msg == WM_SETFONT {
                SendMessageW(n.edit, WM_SETFONT, wp, lp);
            }
            let th = measure("0", font_of(n.edit), 0).1;
            MoveWindow(n.edit, px(4), (height(&r) - th) / 2, box_width() - px(4) - px(18), th, 1);
        }
        WM_ENABLE => {
            EnableWindow(n.edit, wp as i32);
            redraw(h);
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let p = theme::palette();
            SetTextColor(wp as HDC, colorref(if msg == WM_CTLCOLOREDIT { p.fg } else { p.sub }));
            SetBkColor(wp as HDC, colorref(p.input()));
            return brush(p.input()) as LRESULT;
        }
        WM_PAINT | WM_PRINTCLIENT => {
            paint(h, msg, wp, |c, _, ch| {
                let (p, s, bw) = (theme::palette(), scale(), box_width());
                let enabled = IsWindowEnabled(h) != 0;
                input(&c.g, bw, ch, &p, false, GetFocus() == n.edit, enabled);
                let half = ch as f32 / 2.0;
                let x = bw as f32 - 10.0 * s;
                let color = |i: i32| if !enabled { p.border } else if n.hot == i { p.fg } else { p.sub };
                if n.hot >= 0 && enabled {
                    let line = hairline();
                    let y = if n.hot == 0 { line } else { half };
                    c.g.fill_rect(&Brush::solid(p.hover), rect(bw as f32 - 18.0 * s, y, 16.0 * s, half - line));
                }
                chevron(&c.g, x, half * 0.62, 6.5 * s, true, color(0));
                chevron(&c.g, x, half * 1.38, 6.5 * s, false, color(1));
                c.text("%", font_of(n.edit), area(bw + px(6), 0, px(14), ch), p.fg, ONE | DT_VCENTER);
            });
            return 0;
        }
        WM_MOUSEMOVE => {
            set_hot(arrow_at(lp, h));
            TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
        }
        WM_MOUSELEAVE => set_hot(-1),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let a = arrow_at(lp, h);
            SetFocus(n.edit);
            if a >= 0 {
                SetCapture(h);
                step(h, if a == 0 { STEP } else { -STEP });
                SetTimer(h, REPEAT, 400, None);
            }
        }
        WM_TIMER if wp == REPEAT => {
            if n.hot >= 0 {
                step(h, if n.hot == 0 { STEP } else { -STEP });
            }
            SetTimer(h, REPEAT, 80, None);
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
        }
        WM_CAPTURECHANGED => {
            KillTimer(h, REPEAT);
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

// ---- Tabs ----

#[derive(Default, Clone)]
struct Tabs {
    items: Vec<String>,
    boxes: Vec<RECT>,
    selected: usize,
    hot: i32,
}

pub const TAB_CHANGED: u32 = 0x701;

thread_local!(static TABS: RefCell<Tabs> = RefCell::new(Tabs { hot: -1, ..Default::default() }));

fn tab_font(p: &Palette) -> HFONT {
    if p.style == "metro" { theme::hfont("Segoe UI Light", 15.0) } else { theme::hfont(p.body_font, 10.5) }
}

pub fn create_tabs(parent: HWND, id: i32) -> HWND {
    register("MouseBatteryTrayTabs", Some(tabs_proc), null_mut());
    TABS.set(Tabs { hot: -1, ..Default::default() });
    window("MouseBatteryTrayTabs", parent, id, WS_TABSTOP, 0)
}

// Places the tabs; returns the height of the strip.
pub fn arrange_tabs(h: HWND, items: Vec<String>) -> i32 {
    let p = theme::palette();
    let metro = p.style == "metro";
    let (pad, gap, pad_y) = (px(if metro { 8 } else { 18 }), px(if metro { 22 } else { 5 }), px(7));
    let sizes: Vec<_> = items.iter().map(|i| measure(i, tab_font(&p), 0)).collect();
    let th = sizes.iter().map(|z| z.1).max().unwrap_or(0) + 2 * pad_y + px(3);
    let mut x = 0;
    TABS.with_borrow_mut(|t| {
        t.boxes = sizes.iter().map(|z| {
            let b = area(x, 0, z.0 + 2 * pad, th);
            x += z.0 + 2 * pad + gap;
            b
        }).collect();
        t.items = items;
    });
    set_text(h, &TABS.with_borrow(|t| t.items[t.selected].clone()));
    redraw(h);
    th
}

pub fn selected_tab() -> usize {
    TABS.with_borrow(|t| t.selected)
}

pub fn select_tab(h: HWND, i: i32) {
    let Some(name) = TABS.with_borrow_mut(|t| {
        if i < 0 || i as usize >= t.items.len() || i as usize == t.selected {
            return None;
        }
        t.selected = i as usize;
        Some(t.items[t.selected].clone())
    }) else { return };
    set_text(h, &name);
    redraw(h);
    unsafe {
        NotifyWinEvent(EVENT_OBJECT_NAMECHANGE, h, OBJID_WINDOW, 0);
        SendMessageW(GetParent(h), WM_COMMAND, (GetDlgCtrlID(h) as u32 & 0xFFFF | TAB_CHANGED << 16) as usize, h as LPARAM);
    }
}

windows_targets::link!("user32.dll" "system" fn NotifyWinEvent(event: u32, hwnd: HWND, object: i32, child: i32));

unsafe extern "system" fn tabs_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let hit = || {
        let pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
        TABS.with_borrow(|t| t.boxes.iter().position(|b| PtInRect(b, pt) != 0)).map_or(-1, |i| i as i32)
    };
    let set_hot = |i: i32| {
        if TABS.with_borrow_mut(|t| std::mem::replace(&mut t.hot, i)) != i {
            redraw(h);
        }
    };
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT | WM_PRINTCLIENT => {
            let t = TABS.with_borrow(|t| t.clone());
            paint(h, msg, wp, |c, cw, ch| draw_tabs(h, c, cw, ch, &t));
            return 0;
        }
        WM_MOUSEMOVE => {
            let i = hit();
            set_hot(i);
            SetCursor(LoadCursorW(null_mut(), if i >= 0 { IDC_HAND } else { IDC_ARROW }));
            TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
        }
        WM_SETCURSOR if lp & 0xFFFF == HTCLIENT as isize => return 1,
        WM_MOUSELEAVE => set_hot(-1),
        WM_LBUTTONDOWN => {
            let i = hit();
            if i >= 0 {
                SetFocus(h);
                select_tab(h, i);
            }
        }
        WM_GETDLGCODE => return DLGC_WANTARROWS as LRESULT,
        WM_KEYDOWN if wp == VK_LEFT as usize => select_tab(h, selected_tab() as i32 - 1),
        WM_KEYDOWN if wp == VK_RIGHT as usize => select_tab(h, selected_tab() as i32 + 1),
        WM_SETFOCUS | WM_KILLFOCUS | WM_UPDATEUISTATE => redraw(h),
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

fn draw_tabs(h: HWND, c: &Canvas, cw: i32, ch: i32, t: &Tabs) {
    let (p, s, g, line) = (theme::palette(), scale(), &c.g, hairline());
    let (w, hh) = (cw as f32, ch as f32);
    g.clear(p.bg);
    g.smooth(OFFSET_HIGH_QUALITY);
    if !["metro", "material", "glass"].contains(&p.style) {
        g.fill_rect(&Brush::solid(p.border), rect(0.0, hh - line, w, line));
    }
    for (i, b) in t.boxes.iter().enumerate() {
        let sel = i == t.selected;
        let r = frect(b);
        let pill = rect(r.x + 0.5, r.y + 2.0 * s, r.w - 1.0, r.h - 6.0 * s);
        match p.style {
            _ if !sel => {}
            "material" => g.fill(&Brush::solid(p.hover), &Path::rounded(pill, pill.h / 2.0)),
            "glass" => {
                let path = Path::rounded(pill, pill.h / 2.0);
                g.fill(&Brush::solid(p.surface), &path);
                g.stroke(&Pen::new(p.border, line), &path);
            }
            "aero" => {
                let tab = rect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h);
                let path = Path::rounded(tab, 3.0 * s);
                g.fill(&Brush::linear(tab, mix(p.surface, WHITE, if p.dark { 0.1 } else { 0.6 }), p.surface, 90.0), &path);
                g.stroke(&Pen::new(p.border, line), &path);
                g.fill_rect(&Brush::solid(p.surface), rect(r.x + line, hh - line, r.w - 2.0 * line, line));
            }
            "fluent" => {
                let (bw, bh) = ((r.w - 8.0 * s).min(18.0 * s), 3.0 * s);
                g.fill(&Brush::solid(p.accent), &Path::rounded(rect(r.x + (r.w - bw) / 2.0, hh - bh, bw, bh), bh / 2.0));
            }
            "classic" => g.fill_rect(&Brush::solid(p.accent), rect(r.x, hh - 2.0 * line, r.w, 2.0 * line)),
            _ => {}
        }
        let color = if sel && p.style == "metro" { p.accent } else if sel || i as i32 == t.hot { p.fg } else { p.sub };
        c.text(&t.items[i], tab_font(&p), area(b.left, b.top, width(b), height(b) - px(2)), color, ONE | DT_CENTER | DT_VCENTER);
        if sel && focus_cue(h) {
            c.focus_rect(area(b.left + 2, b.top + 2, width(b) - 4, height(b) - (3.0 * s) as i32 - 4));
        }
    }
}
