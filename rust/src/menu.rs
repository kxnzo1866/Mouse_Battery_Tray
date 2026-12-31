// Right-click menu: a real Windows menu (keyboard, screen readers), drawn in the current visual style.

use crate::draw::*;
use crate::gp::*;
use crate::theme::{self, *};
use crate::win::w;
use std::{cell::RefCell, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Controls::*, WindowsAndMessaging::*},
};

#[derive(Default, Clone)]
pub struct Item {
    pub id: u32, // 0 = cannot be chosen
    pub text: String,
    pub checked: bool,
    pub battery: Option<(i32, IconMode)>, // first line: name of the mouse, with its battery
    pub sub: Vec<Item>,
}

impl Item {
    pub fn new(id: u32, text: String, checked: bool) -> Item {
        Item { id, text, checked, ..Default::default() }
    }
    pub fn separator() -> Item {
        Item::default()
    }
    fn is_separator(&self) -> bool {
        self.text.is_empty()
    }
}

thread_local!(static ITEMS: RefCell<Vec<Item>> = const { RefCell::new(Vec::new()) });

fn icon_size() -> i32 {
    unsafe { GetSystemMetrics(SM_CXSMICON) }
}

fn text_left() -> i32 {
    icon_size() + px(17)
}

fn font(p: &Palette, i: &Item) -> HFONT {
    if i.battery.is_some() {
        theme::hfont(p.title_font, 9.5)
    } else if p.style == "metro" {
        theme::hfont("Segoe UI Semilight", 10.0)
    } else {
        theme::hfont(p.body_font, 9.0)
    }
}

fn size(i: &Item) -> (i32, i32) {
    let p = theme::palette();
    if i.is_separator() {
        return (0, px(7));
    }
    let z = measure(&i.text, font(&p, i), 0);
    (text_left() + z.0 + px(28), z.1.max(icon_size()) + icon_size() / 6 * 2 + px(4))
}

unsafe fn build(items: &[Item]) -> HMENU {
    let p = theme::palette();
    let m = CreatePopupMenu();
    let mut info: MENUINFO = std::mem::zeroed();
    info.cbSize = size_of::<MENUINFO>() as u32;
    info.fMask = MIM_BACKGROUND | MIM_STYLE;
    info.dwStyle = MNS_NOCHECK;
    info.hbrBack = brush(p.menu_bg);
    SetMenuInfo(m, &info);
    for (n, i) in items.iter().enumerate() {
        // The text is not displayed by Windows, but it is read by screen readers.
        let mut text = w(&i.text.replace('&', "&&"));
        let index = ITEMS.with_borrow_mut(|l| {
            l.push(i.clone());
            l.len() - 1
        });
        let mut x: MENUITEMINFOW = std::mem::zeroed();
        x.cbSize = size_of::<MENUITEMINFOW>() as u32;
        x.fMask = MIIM_FTYPE | MIIM_ID | MIIM_STATE | MIIM_DATA;
        x.fType = MFT_OWNERDRAW | if i.is_separator() { MFT_SEPARATOR } else { 0 };
        x.wID = i.id;
        x.dwItemData = index;
        x.fState = if i.checked { MFS_CHECKED } else { 0 } | if i.id == 0 && i.sub.is_empty() { MFS_DISABLED } else { 0 };
        if !i.is_separator() {
            x.fMask |= MIIM_STRING;
            x.dwTypeData = text.as_mut_ptr();
        }
        if !i.sub.is_empty() {
            x.fMask |= MIIM_SUBMENU;
            x.hSubMenu = build(&i.sub);
        }
        InsertMenuItemW(m, n as u32, 1, &x);
    }
    m
}

// Shows the menu and returns the chosen item (0 = none). `measure` and `draw` must be called by the owner window.
pub fn popup(owner: HWND, x: i32, y: i32, items: &[Item]) -> u32 {
    unsafe {
        theme::apply_menu_mode();
        ITEMS.with_borrow_mut(Vec::clear);
        let m = build(items);
        // Without the focus, the menu would stay open after a click elsewhere.
        SetForegroundWindow(owner);
        let id = TrackPopupMenuEx(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, x, y, owner, null());
        PostMessageW(owner, WM_NULL, 0, 0);
        DestroyMenu(m);
        id as u32
    }
}

fn item(index: usize) -> Item {
    ITEMS.with_borrow(|l| l.get(index).cloned()).unwrap_or_default()
}

// WM_MEASUREITEM
pub unsafe fn measure_item(lp: LPARAM) {
    let m = &mut *(lp as *mut MEASUREITEMSTRUCT);
    if m.CtlType == ODT_MENU {
        let (cw, ch) = size(&item(m.itemData));
        (m.itemWidth, m.itemHeight) = (cw as u32, ch as u32);
    }
}

// WM_DRAWITEM
pub unsafe fn draw_item(lp: LPARAM) {
    let d = &*(lp as *const DRAWITEMSTRUCT);
    if d.CtlType != ODT_MENU {
        return;
    }
    let (r, i) = (d.rcItem, item(d.itemData));
    theme::apply_menu_window(WindowFromDC(d.hDC));
    let mut origin = POINT { x: 0, y: 0 };
    SetViewportOrgEx(d.hDC, r.left, r.top, &mut origin);
    buffered(d.hDC, width(&r), height(&r), |c| draw(c, width(&r), height(&r), &i, d.itemState & ODS_SELECTED != 0));
    SetViewportOrgEx(d.hDC, origin.x, origin.y, null_mut());
    // Windows would add its own black arrow after this message.
    ExcludeClipRect(d.hDC, r.left, r.top, r.right, r.bottom);
}

pub fn draw(c: &Canvas, cw: i32, ch: i32, i: &Item, selected: bool) {
    let (p, g, s) = (theme::palette(), &c.g, scale());
    let (fw, fh) = (cw as f32, ch as f32);
    g.clear(p.menu_bg);
    if i.is_separator() {
        let y = (ch / 2) as f32;
        let left = if p.style == "classic" { text_left() as f32 } else { 8.0 * s };
        return g.fill_rect(&Brush::solid(p.border), rect(left, y, fw - left - if p.style == "classic" { 0.0 } else { 8.0 * s }, hairline()));
    }
    g.smooth(OFFSET_HIGH_QUALITY);
    let active = selected && (i.id != 0 || !i.sub.is_empty());
    if active {
        let hover = Brush::solid(p.menu_hover);
        match p.style {
            "classic" | "metro" => g.fill_rect(&hover, rect(0.0, 0.0, fw, fh)),
            "aero" => {
                let r = rect(2.5, 0.5, fw - 5.0, fh - 1.0);
                let path = Path::rounded(r, 3.0 * s);
                g.fill(&Brush::linear(r, mix(p.menu_hover, WHITE, if p.dark { 0.12 } else { 0.55 }), p.menu_hover, 90.0), &path);
                g.stroke(&Pen::new(alpha(150, p.accent), 1.0), &path);
            }
            _ => {
                let r = rect(4.0, 1.0, fw - 8.0, fh - 2.0);
                g.fill(&hover, &Path::rounded(r, if p.radius >= 99.0 { r.h / 2.0 } else { (p.radius.max(4.0) * s).min(r.h / 2.0) }));
            }
        }
    }
    let color = if i.battery.is_none() && i.id == 0 && i.sub.is_empty() { p.sub } else if active && p.menu_hover_text != NONE { p.menu_hover_text } else { p.fg };
    let (z, x) = (icon_size(), px(5));
    let icon = rect(x as f32, ((ch - z) / 2) as f32, z as f32, z as f32);
    if let Some((level, mode)) = i.battery {
        // For a light or dark menu (the tray icon follows the taskbar).
        g.smooth(0);
        g.image(&battery_bitmap(level, mode, z, p.dark, false), icon, rect(0.0, 0.0, z as f32, z as f32));
        g.smooth(OFFSET_HIGH_QUALITY);
    } else if i.checked {
        let pen = Pen::new(color, (icon.h / 9.0).max(1.5)).round();
        g.lines(&pen, &[(icon.x + icon.w * 0.18, icon.y + icon.h * 0.52), (icon.x + icon.w * 0.42, icon.y + icon.h * 0.76), (icon.x + icon.w * 0.84, icon.y + icon.h * 0.26)]);
    }
    if !i.sub.is_empty() {
        let (cx, cy, k) = (fw - 13.0 * s, fh / 2.0, 3.5 * s);
        g.lines(&Pen::new(color, (1.4 * s).max(1.2)).round(), &[(cx - k / 2.0, cy - k), (cx + k / 2.0, cy), (cx - k / 2.0, cy + k)]);
    }
    c.text(&i.text, font(&p, i), area(text_left(), 0, cw - text_left(), ch), color, ONE | DT_VCENTER);
}
