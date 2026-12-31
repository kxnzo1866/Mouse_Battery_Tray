// Settings window: a normal window with its own taskbar button. Closing it does not stop the app.
// Three pages ("General", "Styles", "About") under a tab strip, version and Close button below them.

use crate::controls::{self, *};
use crate::draw::*;
use crate::gp::Color;
use crate::lang::{self, f, t};
use crate::theme::{self, *};
use crate::win::{self, w, Time};
use crate::{logger, settings, tray, track::Track, updater};
use std::{cell::{Cell, RefCell}, ptr::{null, null_mut}, rc::Rc};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::{SetScrollInfo, ShowScrollBar}, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const GITHUB: &str = "https://github.com/kxnzo1866/Mouse_Battery_Tray";
const CONTENT_WIDTH: i32 = 666;
const GAP: i32 = 12;

#[derive(Clone, PartialEq)]
enum Update {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading(u32),
    Error(String),
}

// Row of a group: text on the left, control on the right, or one control over the whole width.
struct Row {
    left: (HWND, Kind),
    right: Option<(HWND, Kind)>,
    hidden: Cell<bool>,
}

struct Group {
    title: HWND,
    rows: Vec<Row>,
    area: Cell<RECT>,
}

// Texts that only change with the language.
type Texts = Vec<(HWND, &'static str)>;

struct Window {
    hwnd: HWND,
    tabs: HWND,
    view: HWND, // scrolls when the screen is too small
    pages: [HWND; 3],
    groups: [Vec<Group>; 3],
    texts: Texts,
    status: HWND,
    refresh: HWND,
    language: HWND,
    startup: HWND,
    mouse: HWND,
    mouse_hint: HWND,
    interval: HWND,
    adaptive: HWND,
    alert: HWND,
    alert_label: HWND,
    alert_level: HWND,
    icon_percent: HWND,
    green: HWND,
    yellow: HWND,
    log: HWND,
    log_hint: HWND,
    theme: HWND,
    effects: HWND,
    cards: Vec<HWND>,
    current: HWND,
    update_text: HWND,
    check: HWND,
    install: HWND,
    notes: HWND,
    version: HWND,
    footer: HWND,
    close: HWND,
    mouse_keys: RefCell<Vec<String>>,
    update: RefCell<Update>,
    release: RefCell<Option<updater::Info>>,
    saving_colors: Cell<bool>,
    scroll: Cell<i32>,
    ready: Cell<bool>, // everything is created: the layout can be computed
}

thread_local!(static WINDOW: RefCell<Option<Rc<Window>>> = const { RefCell::new(None) });

fn get() -> Option<Rc<Window>> {
    WINDOW.with_borrow(|w| w.clone())
}

// Number of a control, sent back with its events.
#[derive(Clone, Copy, PartialEq)]
#[repr(i32)]
enum Id {
    Close = IDCANCEL, // also the Esc key
    Tabs = 100,
    Refresh,
    Language,
    Startup,
    Mouse,
    Interval,
    Adaptive,
    Alert,
    AlertLevel,
    IconPercent,
    Green,
    Yellow,
    Log,
    LogFolder,
    Theme,
    Effects,
    Check,
    Install,
    Notes,
    GitHub,
    License,
    Footer,
    Text,
    Card = 200,
}

// ---- Creation ----

pub fn hwnd() -> HWND {
    get().map_or(null_mut(), |w| w.hwnd)
}

// Only one settings window at a time: bring it back if it is already open.
pub fn show() {
    if get().is_none() {
        create(false);
    }
    let h = hwnd();
    unsafe {
        win::show_window(h, SW_SHOW);
        SetForegroundWindow(h);
    }
}

// hidden: created off-screen, for the preview images.
pub fn create(hidden: bool) {
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let root = unsafe {
        let instance = GetModuleHandleW(null());
        controls::register("MouseBatteryTraySettings", Some(window_proc), LoadIconW(instance, 1 as _));
        controls::register("MouseBatteryTrayPages", Some(view_proc), null_mut());
        controls::register("MouseBatteryTrayPage", Some(page_proc), null_mut());
        CreateWindowExW(WS_EX_CONTROLPARENT, w("MouseBatteryTraySettings").as_ptr(), null(), style, 0, 0, 100, 100, null_mut(), null_mut(), instance, null())
    };
    let tabs = create_tabs(root, Id::Tabs as i32);
    let view = controls::window("MouseBatteryTrayPages", root, 0, WS_CLIPCHILDREN | WS_VSCROLL, WS_EX_CONTROLPARENT);
    let pages = [(); 3].map(|_| controls::window("MouseBatteryTrayPage", view, 0, WS_CLIPCHILDREN | WS_CLIPSIBLINGS, WS_EX_CONTROLPARENT));
    let [general, styles, about] = pages;
    let texts: RefCell<Texts> = RefCell::new(Vec::new());

    let make = |kind: Kind, page: HWND, id: Id, text: &'static str| {
        let h = controls::create(kind, page, id as i32);
        if !text.is_empty() {
            texts.borrow_mut().push((h, text));
        }
        (h, kind)
    };
    let group = |page: HWND, title: &'static str| Group { title: make(Kind::Title, page, Id::Text, title).0, rows: Vec::new(), area: Cell::new(area(0, 0, 0, 0)) };
    let add = |g: &mut Group, left: (HWND, Kind), right: Option<(HWND, Kind)>| {
        g.rows.push(Row { left, right, hidden: Cell::new(false) });
        left.0
    };
    // Row with a label, then its control (created in this order: screen readers use the label as its name).
    let labelled = |g: &mut Group, page: HWND, text: &'static str, kind: Kind, id: Id| {
        let label = make(Kind::Label, page, Id::Text, text);
        let c = make(kind, page, id, "");
        if kind == Kind::Number {
            texts.borrow_mut().push((c.0, text));
        }
        add(g, label, Some(c));
        (label.0, c.0)
    };

    // General
    let status = make(Kind::Status, general, Id::Text, "").0;
    let refresh = make(Kind::Button, general, Id::Refresh, "Menu.Refresh").0;
    let mut g1 = group(general, "Set.General");
    let (_, language) = labelled(&mut g1, general, "Set.Language", Kind::Combo, Id::Language);
    let startup = add(&mut g1, make(Kind::Toggle, general, Id::Startup, "Set.Startup"), None);
    let mut g2 = group(general, "Set.ReadingTitle");
    let (_, mouse) = labelled(&mut g2, general, "Set.Mouse", Kind::Combo, Id::Mouse);
    let mouse_hint = add(&mut g2, make(Kind::Hint, general, Id::Text, "Set.MouseHint"), None);
    let (_, interval) = labelled(&mut g2, general, "Set.Interval", Kind::Combo, Id::Interval);
    let adaptive = add(&mut g2, make(Kind::Toggle, general, Id::Adaptive, "Set.Adaptive"), None);
    let mut g3 = group(general, "Set.Battery");
    let alert = add(&mut g3, make(Kind::Toggle, general, Id::Alert, "Set.Alert"), None);
    let (alert_label, alert_level) = labelled(&mut g3, general, "Set.AlertLevel", Kind::Number, Id::AlertLevel);
    let icon_percent = add(&mut g3, make(Kind::Toggle, general, Id::IconPercent, "Set.IconPercent"), None);
    let (_, green) = labelled(&mut g3, general, "Set.ColorGreen", Kind::Number, Id::Green);
    let (_, yellow) = labelled(&mut g3, general, "Set.ColorYellow", Kind::Number, Id::Yellow);
    add(&mut g3, make(Kind::Hint, general, Id::Text, "Set.ColorHint"), None);
    let mut g4 = group(general, "Set.Diagnostic");
    let log = add(&mut g4, make(Kind::Toggle, general, Id::Log, "Set.Log"), None);
    let log_hint = add(&mut g4, make(Kind::Hint, general, Id::Text, ""), None);
    add(&mut g4, make(Kind::Link, general, Id::LogFolder, "Set.LogFolder"), None);

    // Styles: light/dark theme, transparency effects, one card per style
    let mut g5 = group(styles, "Set.Style");
    let (_, theme) = labelled(&mut g5, styles, "Set.Theme", Kind::Combo, Id::Theme);
    let effects = add(&mut g5, make(Kind::Toggle, styles, Id::Effects, "Set.Effects"), None);
    add(&mut g5, make(Kind::Hint, styles, Id::Text, "Set.EffectsHint"), None);
    let cards = (0..STYLES.len()).map(|i| controls::create(Kind::Card(i), styles, Id::Card as i32 + i as i32)).collect();

    // About
    let mut g6 = group(about, "Set.Updates");
    let current = add(&mut g6, make(Kind::Label, about, Id::Text, ""), None);
    let update_text = add(&mut g6, make(Kind::Hint, about, Id::Text, ""), None);
    let check = make(Kind::Button, about, Id::Check, "Upd.Check");
    let install = make(Kind::Button, about, Id::Install, "Upd.Install");
    add(&mut g6, check, Some(install));
    let notes = add(&mut g6, make(Kind::Link, about, Id::Notes, "Upd.Notes"), None);
    let mut g7 = group(about, "Set.About");
    let version = add(&mut g7, make(Kind::Hint, about, Id::Text, ""), None);
    add(&mut g7, make(Kind::Link, about, Id::GitHub, "About.GitHub"), None);
    let license = make(Kind::Hint, about, Id::Text, "About.License");
    add(&mut g7, license, Some(make(Kind::Link, about, Id::License, "About.ViewLicense")));
    add(&mut g7, make(Kind::Hint, about, Id::Text, "About.Unofficial"), None);
    let mut g8 = group(about, "About.ChargeTitle");
    add(&mut g8, make(Kind::Hint, about, Id::Text, "About.ChargeText"), None);

    let footer = make(Kind::Link, root, Id::Footer, "").0;
    let close = make(Kind::Button, root, Id::Close, "Set.Close").0;

    let win = Rc::new(Window {
        hwnd: root, tabs, view, pages, groups: [vec![g1, g2, g3, g4], vec![g5], vec![g6, g7, g8]], texts: texts.into_inner(),
        status, refresh, language, startup, mouse, mouse_hint, interval, adaptive, alert, alert_label, alert_level, icon_percent, green, yellow,
        log, log_hint, theme, effects, cards, current, update_text, check: check.0, install: install.0, notes, version, footer, close,
        mouse_keys: RefCell::new(Vec::new()), update: RefCell::new(Update::Idle), release: RefCell::new(None),
        saving_colors: Cell::new(false), scroll: Cell::new(0), ready: Cell::new(false),
    });
    WINDOW.set(Some(win.clone()));
    unsafe {
        // The keyboard focus is only shown once the keyboard is used.
        SendMessageW(root, WM_CHANGEUISTATE, (UIS_SET | (UISF_HIDEFOCUS | UISF_HIDEACCEL) << 16) as usize, 0);
        ShowWindow(styles, SW_HIDE);
        ShowWindow(about, SW_HIDE);
    }
    win.apply_fonts();
    win.apply_texts();
    win.load_values();
    win.ready.set(true);
    win.arrange();
    win.apply_theme();
    unsafe {
        let mut r = area(0, 0, 0, 0);
        GetWindowRect(root, &mut r);
        if hidden {
            SetWindowPos(root, null_mut(), -30000, -30000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            ShowWindow(root, SW_SHOWNOACTIVATE);
        } else {
            let a = win.work_area();
            SetWindowPos(root, null_mut(), a.left + (width(&a) - width(&r)).max(0) / 2, a.top + (height(&a) - height(&r)).max(0) / 2, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        SetFocus(tabs);
    }
}

pub fn close() {
    let h = hwnd();
    if !h.is_null() {
        unsafe { DestroyWindow(h) };
    }
}

// ---- Called by the app ----

// Something changed elsewhere (reading finished, tray menu...).
pub fn state_changed() {
    if let Some(w) = get() {
        w.load_values();
    }
}

pub fn language_changed() {
    if let Some(w) = get() {
        w.apply_texts();
        w.load_values();
        w.arrange();
    }
}

pub fn theme_changed() {
    if let Some(w) = get() {
        w.apply_fonts();
        w.arrange();
        w.apply_theme();
    }
}

// Tab 0 = General, 1 = Styles, 2 = About.
pub fn show_tab(i: usize) {
    if let Some(w) = get() {
        select_tab(w.tabs, i as i32);
    }
}

// Mouse wheel over a control: scrolls the page when it can. False: nothing to scroll.
pub fn wheel(wp: WPARAM) -> bool {
    let Some(win) = get() else { return false };
    if win.scroll_range() == 0 {
        return false;
    }
    let mut lines = 3u32;
    unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, &mut lines as *mut u32 as _, 0) };
    win.scroll_to(win.scroll.get() - (wp >> 16) as i16 as i32 * px(16) * lines.min(20) as i32 / 120);
    true
}

// Keyboard messages of the window, before they reach a control. True: already handled.
pub fn filter(m: &MSG) -> bool {
    let Some(win) = get() else { return false };
    unsafe {
        if m.hwnd != win.hwnd && IsChild(win.hwnd, m.hwnd) == 0 {
            return false;
        }
        if m.message == WM_KEYDOWN && m.wParam == VK_TAB as usize && GetKeyState(VK_CONTROL as i32) < 0 {
            let step = if GetKeyState(VK_SHIFT as i32) < 0 { 2 } else { 1 };
            select_tab(win.tabs, (selected_tab() as i32 + step) % 3);
            return true;
        }
        let before = GetFocus();
        let handled = IsDialogMessageW(win.hwnd, m) != 0;
        let focus = GetFocus();
        if handled && focus != before && get().is_some() {
            win.show_control(focus);
        }
        handled
    }
}

// ---- Layout ----

impl Window {
    // Size of a control in a row of this width.
    fn measure(&self, (h, kind): (HWND, Kind), max: i32) -> (i32, i32) {
        match kind {
            Kind::Label | Kind::Hint | Kind::Title => {
                let z = measure(&text_of(h), self.font(kind), max - px(6));
                (max.min(z.0 + px(4)), z.1 + 1)
            }
            Kind::Toggle => (max, toggle_height(h, max)),
            Kind::Button => button_size(h),
            Kind::Link => link_size(h),
            Kind::Number => number_size(),
            Kind::Combo => {
                let mut r = area(0, 0, 0, 0);
                unsafe { GetWindowRect(h, &mut r) };
                let w = if h == self.language { 130 } else if h == self.interval { 96 } else { 168 };
                (px(w), height(&r))
            }
            _ => (0, 0),
        }
    }

    fn font(&self, kind: Kind) -> HFONT {
        let p = theme::palette();
        if kind == Kind::Title { theme::hfont(p.header_font, p.header_size) } else { theme::hfont(p.body_font, 9.0) }
    }

    // Places a group at x, y; returns its height.
    fn arrange_group(&self, g: &Group, x: i32, top: i32, width: i32) -> i32 {
        let (pad_x, pad_y, gap) = (px(16), px(12), px(10));
        let inner = width - 2 * pad_x;
        let mut y = pad_y;
        let th = self.measure((g.title, Kind::Title), inner).1;
        place(g.title, x + pad_x, top + y, inner, th);
        y += th - 1 + px(5);
        for r in g.rows.iter().filter(|r| !r.hidden.get()) {
            let rs = r.right.map_or((0, 0), |c| self.measure(c, inner / 2));
            let ls = self.measure(r.left, if r.right.is_some() { inner - rs.0 - gap } else { inner });
            let text = r.right.is_none() && matches!(r.left.1, Kind::Label | Kind::Hint | Kind::Link);
            let mut h = ls.1.max(rs.1).max(if text { 0 } else { px(32) });
            if r.left.1 == Kind::Button {
                h += px(6);
            }
            place(r.left.0, x + pad_x, top + y + (h - ls.1) / 2, ls.0, ls.1);
            if let Some(c) = r.right {
                place(c.0, x + pad_x + inner - rs.0, top + y + (h - rs.1) / 2, rs.0, rs.1);
            }
            y += h + px(if r.left.1 == Kind::Hint { 5 } else { 3 });
        }
        let h = y + pad_y - px(3);
        g.area.set(area(x, top, width, h));
        h
    }

    // Two columns of groups, the last one of the shorter column being stretched. Returns the bottom.
    fn columns(&self, top: i32, left: &[Group], right: &[Group]) -> i32 {
        let w = (px(CONTENT_WIDTH) - px(GAP)) / 2;
        let bottoms = [left, right].iter().enumerate().map(|(c, groups)| {
            let mut y = top;
            for g in groups.iter() {
                y += self.arrange_group(g, c as i32 * (w + px(GAP)), y, w) + px(GAP);
            }
            y - px(GAP)
        }).collect::<Vec<_>>();
        let end = bottoms[0].max(bottoms[1]);
        for g in [left.last(), right.last()].into_iter().flatten() {
            let mut r = g.area.get();
            r.bottom = end;
            g.area.set(r);
        }
        end
    }

    // Places everything. All pages share one height (the largest), so the window does not jump when switching
    // tabs; it is limited to the screen, and the pages then scroll.
    fn arrange(&self) {
        if !self.ready.get() {
            return;
        }
        let (w, gap) = (px(CONTENT_WIDTH), px(GAP));
        // General
        let rb = button_size(self.refresh);
        let sh = px(92);
        place(self.status, 0, 0, w, sh);
        place(self.refresh, w - px(18) - rb.0, (sh - rb.1) / 2, rb.0, rb.1);
        let g = &self.groups[0];
        let general = self.columns(sh + gap, &g[..2], &g[2..]);
        // Styles
        let top = self.arrange_group(&self.groups[1][0], 0, 0, w);
        let (cw, ch) = ((w - 2 * gap) / 3, px(196));
        for (i, c) in self.cards.iter().enumerate() {
            let i = i as i32;
            place(*c, i % 3 * (cw + gap), top + gap + i / 3 * (ch + gap), cw, ch);
        }
        let look = top + 2 * (ch + gap);
        // About
        let g = &self.groups[2];
        let info = self.columns(0, &g[..2], &g[2..]);

        let (pad, mut y) = (px(18), px(8));
        let th = arrange_tabs(self.tabs, ["Set.TabGeneral", "Set.TabStyles", "Set.TabAbout"].map(t).to_vec());
        place(self.tabs, pad, y, w, th);
        y += th + px(14);
        let cb = button_size(self.close);
        let bottom = px(14) + cb.1 + px(14);
        let all = general.max(look).max(info);
        let style = unsafe { GetWindowLongW(self.hwnd, GWL_STYLE) } as u32;
        let mut frame = area(0, 0, 0, 0);
        unsafe { AdjustWindowRectEx(&mut frame, style, 0, WS_EX_CONTROLPARENT) };
        let max = px(200).max(height(&self.work_area()) - height(&frame) - y - bottom);
        let view_h = all.min(max);
        let bar = if all > max { px(4) + unsafe { GetSystemMetrics(SM_CXVSCROLL) } } else { 0 };
        place(self.view, pad, y, w + bar, view_h);
        unsafe {
            ShowScrollBar(self.view, SB_VERT, (all > max) as i32);
            let info = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_RANGE | SIF_PAGE, nMin: 0, nMax: all - 1, nPage: view_h as u32, nPos: 0, nTrackPos: 0 };
            SetScrollInfo(self.view, SB_VERT, &info, 1);
        }
        self.scroll_to(self.scroll.get().min(all - view_h));
        for p in self.pages {
            place(p, 0, -self.scroll.get(), w, all);
        }
        y += view_h + px(14);
        place(self.close, pad + w - cb.0, y, cb.0, cb.1);
        let fs = link_size(self.footer);
        place(self.footer, pad, y + (cb.1 - fs.1) / 2, fs.0.min(w - cb.0 - gap), fs.1);

        let size = (pad + w + if bar > 0 { bar + px(8) } else { pad } + width(&frame), y + cb.1 + px(14) + height(&frame));
        unsafe {
            let mut r = area(0, 0, 0, 0);
            GetWindowRect(self.hwnd, &mut r);
            if (width(&r), height(&r)) != size {
                // A style with larger fonts makes the window taller: move it up rather than under the taskbar.
                let wa = self.work_area();
                let mut top = r.top;
                if IsWindowVisible(self.hwnd) != 0 && top > wa.top && top + size.1 > wa.bottom {
                    top = wa.top.max(wa.bottom - size.1);
                }
                SetWindowPos(self.hwnd, null_mut(), r.left, top, size.0, size.1, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            for p in self.pages {
                InvalidateRect(p, null(), 0);
            }
        }
    }

    fn work_area(&self) -> RECT {
        #[cfg(test)]
        if live::SMALL_SCREEN.get() {
            return area(0, 0, 1000, 560);
        }
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            let m = if IsWindowVisible(self.hwnd) != 0 { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) } else { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
            let mut i: MONITORINFO = std::mem::zeroed();
            i.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(m, &mut i);
            i.rcWork
        }
    }

    // ---- Scrolling ----

    fn scroll_range(&self) -> i32 {
        (height(&client(self.pages[0])) - height(&client(self.view))).max(0)
    }

    fn scroll_to(&self, y: i32) {
        let y = y.clamp(0, self.scroll_range());
        if self.scroll.replace(y) != y {
            unsafe {
                let info = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, nMin: 0, nMax: 0, nPage: 0, nPos: y, nTrackPos: 0 };
                SetScrollInfo(self.view, SB_VERT, &info, 1);
                for p in self.pages {
                    SetWindowPos(p, null_mut(), 0, -y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
        }
    }

    // Scrolls so the control that has the keyboard is visible.
    fn show_control(&self, h: HWND) {
        let page = self.pages[selected_tab()];
        unsafe {
            if IsChild(page, h) == 0 {
                return;
            }
            let mut r = client(h);
            MapWindowPoints(h, page, &mut r as *mut RECT as *mut POINT, 2);
            let (margin, view, pos) = (px(12), height(&client(self.view)), self.scroll.get());
            if r.top - margin < pos {
                self.scroll_to(r.top - margin);
            } else if r.bottom + margin > pos + view {
                self.scroll_to(r.bottom + margin - view);
            }
        }
    }

    fn show_page(&self) {
        self.scroll_to(0);
        for (i, p) in self.pages.iter().enumerate() {
            unsafe { ShowWindow(*p, if i == selected_tab() { SW_SHOW } else { SW_HIDE }) };
        }
    }

    // Shows or hides the row that starts with this control (call arrange afterwards). True if it changed.
    fn show_row(&self, h: HWND, on: bool) -> bool {
        for r in self.groups.iter().flatten().flat_map(|g| &g.rows).filter(|r| r.left.0 == h) {
            if r.hidden.replace(!on) == on {
                unsafe { ShowWindow(h, if on { SW_SHOW } else { SW_HIDE }) };
                return true;
            }
        }
        false
    }

    // ---- Texts (called again when the language changes) ----

    fn apply_texts(&self) {
        unsafe { SetWindowTextW(self.hwnd, w(&t("Set.Title")).as_ptr()) };
        for (h, key) in &self.texts {
            if [self.alert_level, self.green, self.yellow].contains(h) {
                set_number_name(*h, &t(key));
            } else {
                set_text(*h, &t(key));
            }
        }
        set_text(self.log_hint, &f("Set.LogHint", &[&logger::FILES.to_string(), &(logger::MAX_BYTES >> 20).to_string()]));
        set_text(self.current, &f("Upd.Current", &[updater::CURRENT]));
        set_text(self.version, &format!("{} — {}", t("App.Name"), f("About.Version", &[updater::CURRENT])));
        for (i, c) in self.cards.iter().enumerate() {
            set_text(*c, &t(&format!("Style.{}", STYLES[i])));
            redraw(*c);
        }
        self.show_update_state();
    }

    // ---- Values (called again when something changes elsewhere, e.g. from the tray menu) ----

    // A number is being typed: its text differs from the saved value.
    fn typing(&self, h: HWND, saved: i32) -> bool {
        let e = number_edit(h);
        !self.saving_colors.get() && unsafe { GetFocus() } == e && text_of(e) != saved.to_string()
    }

    fn load_values(&self) {
        set_items(self.language, &[t("Lang.fr"), t("Lang.en")], !lang::is_french() as usize);
        let themes = MODES.map(|m| t(&format!("Theme.{m}")));
        set_items(self.theme, &themes, MODES.iter().position(|m| *m == theme::mode()).unwrap_or(0));
        let every = settings::INTERVALS.map(|s| if s < 60 { f("Interval.Sec", &[&s.to_string()]) } else { f("Interval.Min", &[&(s / 60).to_string()]) });
        let interval = settings::interval();
        set_items(self.interval, &every, settings::INTERVALS.iter().position(|i| *i == interval).unwrap_or(0));
        set_checked(self.startup, settings::startup_enabled());
        set_checked(self.alert, settings::alert_enabled());
        // A reading may finish while a level is being typed: the typed text must not be replaced.
        let level = settings::alert_level();
        if !self.typing(self.alert_level, level) {
            set_number(self.alert_level, settings::ALERT_MIN, settings::ALERT_MAX, level);
        }
        self.enable_alert();
        set_checked(self.icon_percent, settings::icon_percent());
        let (green, yellow) = (settings::green_level(), settings::yellow_level());
        if !self.typing(self.green, green) && !self.typing(self.yellow, yellow) {
            // Ranges keep yellow below green.
            set_number(self.green, yellow + settings::COLOR_GAP, settings::GREEN_MAX, green);
            set_number(self.yellow, settings::YELLOW_MIN, green - settings::COLOR_GAP, yellow);
        }
        set_checked(self.adaptive, settings::adaptive());
        set_checked(self.log, settings::log_enabled());
        set_checked(self.effects, theme::effects());
        for (i, c) in self.cards.iter().enumerate() {
            set_checked(*c, STYLES[i] == theme::style());
        }
        self.fill_mice();
        self.update_status();
    }

    fn enable_alert(&self) {
        let on = checked(self.alert);
        if (unsafe { IsWindowEnabled(self.alert_level) } != 0) != on {
            unsafe { EnableWindow(self.alert_level, on as i32) };
        }
        redraw(self.alert_label);
    }

    fn fill_mice(&self) {
        let v = tray::view();
        let mut keys: Vec<String> = v.tracks.iter().map(|t| t.0.clone()).collect();
        let mut names = vec![t("Menu.Automatic")];
        names.extend(v.tracks.iter().map(|t| t.1.clone()));
        // Saved choice not seen since the app started: list it too, so the box shows the real setting.
        if !v.selected.is_empty() && !keys.contains(&v.selected) {
            names.push(f("Menu.MouseAbsent", &[crate::devices::name_from_key(&v.selected)]));
            keys.push(v.selected.clone());
        }
        set_items(self.mouse, &names, keys.iter().position(|k| *k == v.selected).map_or(0, |i| i + 1));
        self.mouse_keys.replace(keys);
        let several = v.tracks.len() > 1 || !v.selected.is_empty();
        unsafe { EnableWindow(self.mouse, several as i32) };
        if self.show_row(self.mouse_hint, !several) {
            self.arrange();
        }
    }

    // Status card: displayed mouse, last and next reading.
    fn update_status(&self) {
        let v = tray::view();
        let times = if v.busy {
            t("Set.Reading")
        } else if v.last_refresh == Time::NEVER {
            t("Set.NoReading")
        } else if v.next_refresh > Time::now() {
            f("Set.LastNext", &[&v.last_refresh.clock(), &v.next_refresh.clock()])
        } else {
            f("Set.LastReading", &[&v.last_refresh.clock()])
        };
        let (current, track): (_, Option<Track>) = (v.current, v.track);
        set_status(self.status, Status { current, track, times, right: px(CONTENT_WIDTH) - px(18) - button_size(self.refresh).0 });
    }

    // ---- Theme and visual style ----

    fn apply_fonts(&self) {
        let body = self.font(Kind::Label);
        let set = |h: HWND, f: HFONT| unsafe { SendMessageW(h, WM_SETFONT, f as WPARAM, 0) };
        for g in self.groups.iter().flatten() {
            set(g.title, self.font(Kind::Title));
            for (h, _) in g.rows.iter().flat_map(|r| [Some(r.left), r.right]).flatten() {
                set(h, body);
            }
        }
        for h in self.cards.iter().copied().chain([self.status, self.refresh, self.footer, self.close]) {
            set(h, body);
        }
    }

    fn apply_theme(&self) {
        for h in [self.language, self.mouse, self.interval, self.theme] {
            theme::apply_native(h, true);
        }
        theme::apply_native(self.view, false);
        theme::apply_title_bar(self.hwnd);
        unsafe { RedrawWindow(self.hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME) };
    }

    // ---- Updates ----

    fn show_update_state(&self) {
        let state = self.update.borrow().clone();
        let release = self.release.borrow().clone().unwrap_or_default();
        let text = match &state {
            Update::Idle => String::new(),
            Update::Checking => t("Upd.Checking"),
            Update::UpToDate => t("Upd.UpToDate"),
            Update::Available => f("Upd.Available", &[&updater::format(release.version.unwrap_or_default())]),
            Update::Downloading(p) => f("Upd.Downloading", &[&lang::pct(p)]),
            Update::Error(e) => f("Upd.Error", &[e]),
        };
        set_text(self.update_text, &text);
        let available = matches!(state, Update::Available | Update::Downloading(_));
        self.show_row(self.update_text, !text.is_empty());
        self.show_row(self.notes, available && !release.page.is_empty());
        unsafe {
            ShowWindow(self.install, if available { SW_SHOW } else { SW_HIDE });
            EnableWindow(self.install, (state == Update::Available) as i32);
            EnableWindow(self.check, !matches!(state, Update::Checking | Update::Downloading(_)) as i32);
        }
        set_prefix(self.footer, &format!("{}  ·  ", f("About.Version", &[updater::CURRENT])));
        set_text(self.footer, &if matches!(state, Update::Idle | Update::Error(_)) { t("Upd.Check") } else { text });
        self.arrange();
    }

    fn set_update(&self, state: Update) {
        self.update.replace(state);
        self.show_update_state();
    }

    fn check_for_update(&self) {
        self.set_update(Update::Checking);
        let id = self.hwnd as usize;
        std::thread::spawn(move || {
            let r = updater::fetch_latest();
            tray::run(move || {
                let Some(win) = get().filter(|w| w.hwnd as usize == id) else { return };
                match r {
                    Ok(u) => {
                        let newer = updater::is_newer(&u);
                        win.release.replace(Some(u));
                        win.set_update(if newer { Update::Available } else { Update::UpToDate });
                    }
                    Err(e) => win.set_update(Update::Error(e)),
                }
            });
        });
    }

    fn install_update(&self) {
        let Some(u) = self.release.borrow().clone() else { return };
        let question = f("Upd.Confirm", &[&updater::format(u.version.unwrap_or_default())]);
        if win::message(self.hwnd, &question, &t("App.Name"), MB_YESNO | MB_ICONQUESTION) != IDYES || get().is_none() {
            return;
        }
        self.set_update(Update::Downloading(0));
        let id = self.hwnd as usize;
        let this = move || get().filter(|w| w.hwnd as usize == id);
        std::thread::spawn(move || {
            let file = updater::download(&u, |pct| {
                tray::run(move || {
                    if let Some(w) = this() {
                        w.set_update(Update::Downloading(pct));
                    }
                });
            });
            tray::run(move || {
                let Some(win) = this() else { return }; // window closed meanwhile: update given up
                // The installer closes the app anyway; quitting first avoids a "file in use" pause.
                match file.and_then(|p| updater::launch(&p)) {
                    Ok(()) => tray::exit(),
                    Err(e) => win.set_update(Update::Error(e)),
                }
            });
        });
    }

    // ---- Events of the controls ----

    fn warn(&self, text: String) {
        win::message(self.hwnd, &text, &t("App.Name"), MB_OK | MB_ICONWARNING);
    }

    fn open(&self, target: &str) {
        if let Err(e) = win::shell_open(target, "") {
            self.warn(f("Err.OpenLink", &[&e]));
        }
    }

    // Folders are opened with explorer.exe directly: opening a folder path depends on the "Folder"
    // shell association, which can be broken or hijacked.
    fn open_log_folder(&self) {
        let folder = logger::folder();
        let open = || -> std::io::Result<()> {
            use std::os::windows::process::CommandExt;
            std::fs::create_dir_all(&folder)?;
            let log = logger::file();
            let args = if log.exists() { format!("/select,\"{}\"", log.display()) } else { format!("\"{}\"", folder.display()) };
            std::process::Command::new(win::known_folder(windows_sys::Win32::UI::Shell::CSIDL_WINDOWS).join("explorer.exe")).raw_arg(args).spawn()?;
            Ok(())
        };
        if let Err(e) = open() {
            self.warn(f("Err.OpenFolder", &[&folder.to_string_lossy(), &e.to_string()]));
        }
    }

    fn command(&self, id: i32, code: u32) {
        let is = |i: Id| i as i32 == id;
        if code == TAB_CHANGED {
            return self.show_page();
        }
        if code == NUMBER_CHANGED {
            if is(Id::AlertLevel) {
                tray::set_alert(checked(self.alert), number_value(self.alert_level));
            } else {
                self.saving_colors.set(true);
                tray::set_color_levels(number_value(self.green), number_value(self.yellow));
                self.saving_colors.set(false);
            }
            return;
        }
        if code == CBN_SELCHANGE {
            if is(Id::Language) {
                tray::set_language(if selected(self.language) == 0 { "fr" } else { "en" });
            } else if is(Id::Theme) {
                tray::set_theme(MODES[selected(self.theme).min(2)]);
            } else if is(Id::Interval) {
                tray::set_interval(settings::INTERVALS[selected(self.interval).min(4)]);
            } else if is(Id::Mouse) {
                let i = selected(self.mouse);
                let key = if i == 0 { String::new() } else { self.mouse_keys.borrow().get(i - 1).cloned().unwrap_or_default() };
                tray::select_device(&key);
            }
            return;
        }
        if matches!(code, CBN_DROPDOWN | CBN_CLOSEUP) {
            for h in [self.language, self.mouse, self.interval, self.theme] {
                redraw(h);
            }
        }
        if code != BN_CLICKED {
            return;
        }
        let card = id - Id::Card as i32;
        if (0..STYLES.len() as i32).contains(&card) {
            return tray::set_style(STYLES[card as usize]);
        }
        if is(Id::Close) {
            close();
        } else if is(Id::Refresh) {
            tray::refresh("manual");
        } else if is(Id::Startup) {
            if let Err(e) = tray::set_startup(checked(self.startup)) {
                self.warn(f("Err.Startup", &[&e]));
            }
        } else if is(Id::Adaptive) {
            tray::set_adaptive(checked(self.adaptive));
        } else if is(Id::Alert) {
            tray::set_alert(checked(self.alert), number_value(self.alert_level));
        } else if is(Id::IconPercent) {
            tray::set_icon_percent(checked(self.icon_percent));
        } else if is(Id::Log) {
            tray::set_logging(checked(self.log));
        } else if is(Id::LogFolder) {
            self.open_log_folder();
        } else if is(Id::Effects) {
            tray::set_effects(checked(self.effects));
        } else if is(Id::Check) {
            self.check_for_update();
        } else if is(Id::Footer) {
            select_tab(self.tabs, 2);
            if !matches!(*self.update.borrow(), Update::Checking | Update::Available | Update::Downloading(_)) {
                tray::run(|| {
                    if let Some(w) = get() {
                        w.check_for_update();
                    }
                });
            }
        } else if is(Id::Install) {
            self.install_update();
        } else if is(Id::Notes) {
            let page = self.release.borrow().as_ref().map(|r| r.page.clone()).unwrap_or_default();
            if page.starts_with("https://") {
                self.open(&page);
            }
        } else if is(Id::GitHub) {
            self.open(GITHUB);
        } else if is(Id::License) {
            let local = settings::exe_dir().join("LICENSE.txt");
            self.open(&if local.exists() { local.to_string_lossy().into_owned() } else { format!("{GITHUB}/blob/main/LICENSE") });
        }
    }

    // Colour of a text drawn by Windows.
    fn text_color(&self, h: HWND, p: &Palette) -> Color {
        if h == self.alert_label {
            return if checked(self.alert) { p.fg } else { p.sub };
        }
        for g in self.groups.iter().flatten() {
            if g.title == h {
                return p.header_fg;
            }
            if g.rows.iter().any(|r| r.left == (h, Kind::Hint)) {
                return p.sub;
            }
        }
        p.fg
    }
}

fn place(h: HWND, x: i32, y: i32, w: i32, hh: i32) {
    unsafe {
        let mut r = area(0, 0, 0, 0);
        GetWindowRect(h, &mut r);
        MapWindowPoints(null_mut(), GetParent(h), &mut r as *mut RECT as *mut POINT, 2);
        if (r.left, r.top, width(&r), height(&r)) != (x, y, w, hh) {
            SetWindowPos(h, null_mut(), x, y, w, hh, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS);
            InvalidateRect(h, null(), 0);
        }
    }
}

// ---- Window procedures ----

unsafe extern "system" fn window_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            if let Some(w) = get() {
                w.command((wp & 0xFFFF) as i32, (wp >> 16) as u32);
            }
            return 0;
        }
        WM_ERASEBKGND => {
            FillRect(wp as HDC, &client(h), brush(theme::palette().bg));
            return 1;
        }
        // Focus kept when the window is left and comes back.
        WM_ACTIVATE => {
            thread_local!(static FOCUS: Cell<HWND> = const { Cell::new(null_mut()) });
            if wp & 0xFFFF == WA_INACTIVE as usize {
                FOCUS.set(GetFocus());
            } else if wp >> 16 == 0 && IsChild(h, FOCUS.get()) != 0 {
                SetFocus(FOCUS.get());
                return 0;
            } else if let Some(w) = get() {
                SetFocus(w.tabs);
                return 0;
            }
        }
        WM_DESTROY => {
            WINDOW.set(None);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

unsafe extern "system" fn view_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            FillRect(wp as HDC, &client(h), brush(theme::palette().bg));
            return 1;
        }
        WM_MOUSEWHEEL => {
            wheel(wp);
            return 0;
        }
        WM_VSCROLL => {
            if let Some(win) = get() {
                let mut i: SCROLLINFO = std::mem::zeroed();
                i.cbSize = size_of::<SCROLLINFO>() as u32;
                i.fMask = SIF_ALL;
                GetScrollInfo(h, SB_VERT, &mut i);
                win.scroll_to(match (wp & 0xFFFF) as i32 {
                    SB_LINEUP => i.nPos - px(32),
                    SB_LINEDOWN => i.nPos + px(32),
                    SB_PAGEUP => i.nPos - i.nPage as i32,
                    SB_PAGEDOWN => i.nPos + i.nPage as i32,
                    SB_THUMBTRACK | SB_THUMBPOSITION => i.nTrackPos,
                    SB_TOP => 0,
                    SB_BOTTOM => i.nMax,
                    _ => i.nPos,
                });
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

unsafe extern "system" fn page_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT | WM_PRINTCLIENT => {
            paint(h, msg, wp, |c, _, _| {
                let p = theme::palette();
                c.g.clear(p.bg);
                if let Some(win) = get() {
                    if let Some(i) = win.pages.iter().position(|x| *x == h) {
                        for g in &win.groups[i] {
                            card(&c.g, &g.area.get(), &p);
                        }
                    }
                }
            });
            return 0;
        }
        WM_COMMAND => {
            if let Some(w) = get() {
                w.command((wp & 0xFFFF) as i32, (wp >> 16) as u32);
            }
            return 0;
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX => {
            let p = theme::palette();
            let list = msg == WM_CTLCOLORLISTBOX;
            let back = if list { p.input() } else { p.surface };
            let color = get().filter(|_| !list).map_or(p.fg, |w| w.text_color(lp as HWND, &p));
            SetTextColor(wp as HDC, colorref(color));
            SetBkColor(wp as HDC, colorref(back));
            return brush(back) as LRESULT;
        }
        WM_DRAWITEM => {
            draw_item(lp);
            return 1;
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

#[cfg(test)]
#[path = "live_test.rs"]
mod live;
