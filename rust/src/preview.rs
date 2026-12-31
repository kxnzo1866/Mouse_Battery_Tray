// --preview file.png: draws the icons, the details window and the settings window into images, without a mouse.

use crate::details::{self, Backdrop};
use crate::devices::{Reading, State};
use crate::draw::*;
use crate::gp::*;
use crate::theme::{self, *};
use crate::track::Track;
use crate::{settings_window, tray};
use std::{path::Path as FilePath, ptr::null_mut};
use windows_sys::Win32::{Foundation::HWND, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

fn sample(name: &str, percent: i32, connection: &str) -> Reading {
    Reading { state: State::Ok, percent, name: name.into(), key: format!("x:{name}"), connection: connection.into(), ..Default::default() }
}

fn track_of(r: &Reading) -> Track {
    let mut t = Track::new(&r.key, &r.name);
    t.last_ok = Some(r.clone());
    t.last_trusted = Some(r.clone());
    t
}

pub fn run(file: &str) -> i32 {
    let stem = FilePath::new(file).with_extension("").to_string_lossy().into_owned();
    let ok = icons(file) && styles(&format!("{stem}-styles.png")) && windows(&format!("{stem}-settings.png"));
    !ok as i32
}

fn icons(file: &str) -> bool {
    let sheet = Bitmap::new(760, 820);
    let g = sheet.gfx();
    g.pixelated();
    // Rows 0-1: battery icon (dark / light taskbar); rows 2-3: "percentage on the icon" option.
    let modes = [(100, IconMode::Normal), (60, IconMode::Normal), (30, IconMode::Normal), (8, IconMode::Normal), (0, IconMode::Charging), (70, IconMode::Dim), (0, IconMode::Empty)];
    for row in 0..4 {
        let (dark, y) = (row % 2 == 0, row as f32 * 130.0);
        g.fill_rect(&Brush::solid(if dark { rgb(28, 28, 28) } else { rgb(238, 238, 238) }), rect(0.0, y, 760.0, 130.0));
        for (i, (level, mode)) in modes.into_iter().enumerate() {
            let x = 10.0 + i as f32 * 105.0;
            let small = battery_bitmap(level, mode, 16, dark, row >= 2);
            let all = rect(0.0, 0.0, 16.0, 16.0);
            g.image(&small, rect(x, y + 10.0, 64.0, 64.0), all);
            g.image(&small, rect(x + 70.0, y + 80.0, 16.0, 16.0), all);
            g.image(&battery_bitmap(level, mode, 24, dark, row >= 2), rect(x + 10.0, y + 80.0, 24.0, 24.0), rect(0.0, 0.0, 24.0, 24.0));
        }
    }
    let mut charging = sample("Pulsar X2 V2 Mini", 95, "USB cable");
    (charging.charging, charging.voltage_based, charging.millivolts) = (true, true, 4059);
    for (i, r) in [charging, sample("Logitech PRO X SUPERLIGHT", 72, "2.4 GHz wireless receiver")].iter().enumerate() {
        let bm = Bitmap::new(310, 262);
        details::paint_content(&bm.gfx(), 310.0, 262.0, &theme::palette(), Backdrop::Opaque, r, Some(&track_of(r)), false);
        let size = rect(0.0, 0.0, 310.0, 262.0);
        g.image(&bm, rect(10.0 + i as f32 * 330.0, 540.0, 310.0, 262.0), size);
    }
    sheet.save_png(file)
}

// Every visual style (light and dark): opaque, then with the simulated Acrylic.
fn styles(file: &str) -> bool {
    let mut r = sample("Logitech PRO X SUPERLIGHT", 72, "2.4 GHz wireless receiver");
    r.millivolts = 3920;
    let track = track_of(&r);
    let (cw, ch) = (330, 257);
    let (w, h) = (STYLES.len() as i32 * cw + 10, 4 * ch + 10);
    let (sheet, wall) = (Bitmap::new(w, h), Wallpaper::new(w, h, 10));
    let g = sheet.gfx();
    g.image(&wall.sharp, wall.all(), wall.all());
    for row in 0..4 {
        for (i, style) in STYLES.into_iter().enumerate() {
            let p = theme::palette_of(style, row % 2 == 0);
            let dest = rect((10 + i as i32 * cw) as f32, (10 + row * ch) as f32, 310.0, 237.0);
            details::paint_preview(&g, dest, &p, row >= 2 && p.translucent, &r, Some(&track), &wall);
        }
    }
    sheet.save_png(file)
}

fn pump() {
    unsafe {
        let mut m: MSG = std::mem::zeroed();
        while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

// Picture of a window, frame included.
fn shot(h: HWND) -> (Bitmap, i32, i32) {
    unsafe {
        let mut r = area(0, 0, 0, 0);
        GetWindowRect(h, &mut r);
        let (w, hh) = (width(&r), height(&r));
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, hh);
        let old = SelectObject(dc, bmp);
        SendMessageW(h, WM_PRINT, dc as usize, (PRF_CLIENT | PRF_NONCLIENT | PRF_CHILDREN | PRF_ERASEBKGND) as isize);
        SelectObject(dc, old);
        let b = Bitmap::from_hbitmap(bmp);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        (b, w, hh)
    }
}

// Settings window, every tab, in every style (light on the first line, dark on the second).
fn windows(file: &str) -> bool {
    tray::set_sample(vec![sample("Logitech PRO X SUPERLIGHT", 72, "2.4 GHz wireless receiver")]);
    let mut shots = Vec::new();
    for mode in ["light", "dark"] {
        for style in STYLES {
            theme::set(mode, style, true);
            settings_window::create(true);
            for tab in 0..3 {
                settings_window::show_tab(tab);
                pump();
                shots.push(shot(settings_window::hwnd()));
            }
            settings_window::close();
        }
    }
    let line = STYLES.len() * 3;
    let h = shots.iter().map(|s| s.2).max().unwrap_or(1);
    let w = shots[..line].iter().map(|s| s.1 + 10).sum();
    let sheet = Bitmap::new(w, 2 * h + 10);
    let g = sheet.gfx();
    g.clear(rgb(128, 128, 128));
    for (n, row) in shots.chunks(line).enumerate() {
        let mut x = 0;
        for (b, bw, bh) in row {
            let size = rect(0.0, 0.0, *bw as f32, *bh as f32);
            g.image(b, rect(x as f32, (n as i32 * (h + 10)) as f32, size.w, size.h), size);
            x += bw + 10;
        }
    }
    sheet.save_png(file)
}
