// Runs the whole app (icon, windows, menu, real mouse if there is one) and uses it like a person would.
// Settings go to a temporary portable folder. It shows windows on the desktop, so it only runs on request:
//   cargo test live -- --ignored --nocapture
// With MBT_SHOTS=folder, pictures of the windows and menus are saved there.

use super::*;
use crate::{details, devices::{Reading, State}, gp, menu};
use std::{sync::mpsc, time::{Duration, Instant}};
use windows_sys::Win32::{
    Storage::Xps::PrintWindow,
    System::Threading::{GetCurrentProcess, GetProcessHandleCount, OpenEventW, SetEvent, EVENT_MODIFY_STATE},
};

windows_targets::link!("user32.dll" "system" fn GetGuiResources(process: HANDLE, kind: u32) -> u32);

thread_local!(pub static SMALL_SCREEN: Cell<bool> = const { Cell::new(false) });

// Runs `f` on the interface thread and returns its result.
fn ui<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    tray::run(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(20)).expect("the interface no longer answers")
}

fn wait(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(15), "never happened: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn objects() -> (u32, u32) {
    unsafe { (GetGuiResources(GetCurrentProcess(), 0), GetGuiResources(GetCurrentProcess(), 1)) }
}

fn shot(h: HWND, name: &str) {
    let Ok(dir) = std::env::var("MBT_SHOTS") else { return };
    unsafe {
        let mut r = area(0, 0, 0, 0);
        GetWindowRect(h, &mut r);
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, width(&r), height(&r));
        let old = SelectObject(dc, bmp);
        PrintWindow(h, dc, 2);
        SelectObject(dc, old);
        gp::Bitmap::from_hbitmap(bmp).save_png(&format!("{dir}\\{name}.png"));
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
    }
}

fn click(h: HWND) {
    unsafe { SendMessageW(h, BM_CLICK, 0, 0) };
}

fn choose(h: HWND, i: usize) {
    unsafe {
        SendMessageW(h, CB_SETCURSEL, i, 0);
        SendMessageW(GetParent(h), WM_COMMAND, (GetDlgCtrlID(h) as u32 | CBN_SELCHANGE << 16) as usize, h as LPARAM);
    }
}

fn key(k: u16) {
    ui(move || unsafe {
        PostMessageW(GetFocus(), WM_KEYDOWN, k as usize, 1);
        PostMessageW(GetFocus(), WM_KEYUP, k as usize, 1 << 30);
    });
    ui(|| ());
    ui(|| ());
}

// Every text fits in its control, nothing overlaps or leaves its page.
fn check_layout(w: &Window, what: &str) {
    for (page, groups) in w.pages.iter().zip(&w.groups) {
        let bounds = client(*page);
        let mut boxes: Vec<(RECT, String)> = Vec::new();
        for g in groups {
            let a = g.area.get();
            assert!(a.left >= 0 && a.right <= bounds.right && a.bottom <= bounds.bottom, "{what}: card outside the page");
            let rows = g.rows.iter().filter(|r| !r.hidden.get()).flat_map(|r| [Some(r.left), r.right]).flatten();
            for (h, kind) in rows.chain([(g.title, Kind::Title)]) {
                if h == w.install && matches!(*w.update.borrow(), Update::Idle) {
                    continue;
                }
                let mut r = client(h);
                unsafe { MapWindowPoints(h, *page, &mut r as *mut RECT as *mut POINT, 2) };
                let text = text_of(h);
                assert!(r.left >= a.left && r.right <= a.right && r.top >= a.top && r.bottom <= a.bottom, "{what}: \"{text}\" leaves its card");
                let z = match kind {
                    Kind::Label | Kind::Hint | Kind::Title => measure(&text, w.font(kind), width(&r)),
                    Kind::Toggle => (0, toggle_height(h, width(&r))),
                    Kind::Button => button_size(h),
                    Kind::Link => link_size(h),
                    _ => (0, 0),
                };
                assert!(z.0 <= width(&r) && z.1 <= height(&r), "{what}: \"{text}\" is cut: {z:?} in {}x{}", width(&r), height(&r));
                boxes.push((r, text));
            }
        }
        for (i, (a, ta)) in boxes.iter().enumerate() {
            for (b, tb) in &boxes[..i] {
                let apart = a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
                assert!(apart, "{what}: \"{ta}\" over \"{tb}\"");
            }
        }
    }
    let r = client(w.hwnd);
    let mut c = client(w.close);
    unsafe { MapWindowPoints(w.close, w.hwnd, &mut c as *mut RECT as *mut POINT, 2) };
    assert!(c.right <= r.right && c.bottom <= r.bottom, "{what}: Close button outside the window");
}

#[test]
#[ignore = "shows windows on the desktop"]
fn live() {
    let _l = settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    gp::start();
    let app = std::thread::spawn(tray::start);
    std::thread::sleep(Duration::from_millis(300));
    wait("first reading", || ui(|| !tray::view().busy && tray::view().last_refresh != Time::NEVER));
    println!("mouse: {}", ui(|| tray::view().current.describe()));

    // Many readings in a row: no handle left open.
    let handles = || {
        let mut n = 0;
        unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut n) };
        n
    };
    let once = || {
        ui(|| tray::refresh("manual"));
        wait("reading", || ui(|| !tray::view().busy));
    };
    once();
    let before = handles();
    (0..40).for_each(|_| once());
    println!("handles after 40 readings: {before} -> {}", handles());
    assert!(handles() <= before + 5, "handles left open");

    // A second launch opens the settings.
    unsafe {
        let e = OpenEventW(EVENT_MODIFY_STATE, 0, w(tray::SHOW_EVENT).as_ptr());
        assert!(!e.is_null() && SetEvent(e) != 0);
        CloseHandle(e);
    }
    wait("settings opened by the second launch", || ui(|| !hwnd().is_null() && unsafe { IsWindowVisible(hwnd()) } != 0));
    let first = ui(|| hwnd() as usize);
    assert_eq!(ui(|| { show(); hwnd() as usize }), first, "only one settings window");

    // Every switch, with a click then with the space bar, is saved and shown.
    type Flag = (fn(&Window) -> HWND, fn() -> bool);
    let flags: [Flag; 6] = [
        (|w| w.startup, settings::startup_enabled),
        (|w| w.alert, settings::alert_enabled),
        (|w| w.icon_percent, settings::icon_percent),
        (|w| w.adaptive, settings::adaptive),
        (|w| w.log, settings::log_enabled),
        (|w| w.effects, settings::effects),
    ];
    for (i, (control, value)) in flags.into_iter().enumerate() {
        ui(move || {
            let h = control(&get().unwrap());
            let before = value();
            assert_eq!(checked(h), before, "switch {i}");
            click(h);
            assert!(value() != before && checked(h) != before, "switch {i} not saved");
            unsafe {
                SendMessageW(h, WM_KEYDOWN, VK_SPACE as usize, 1);
                SendMessageW(h, WM_KEYUP, VK_SPACE as usize, 1 << 30);
            }
            assert!(value() == before && checked(h) == before, "switch {i} with the keyboard");
        });
    }
    ui(|| {
        let w = get().unwrap();
        for i in (0..5).rev() {
            choose(w.interval, i);
            assert_eq!(settings::interval(), settings::INTERVALS[i]);
        }
        choose(w.interval, 1);
        // Low battery level and colours, typed then with the arrows.
        let type_in = |h: HWND, text: &str, end: u16| unsafe {
            SetFocus(number_edit(h));
            set_text(number_edit(h), text);
            tray::set_icon_percent(settings::icon_percent()); // a refresh must not erase what is being typed
            assert_eq!(text_of(number_edit(h)), text, "typed text replaced");
            SendMessageW(number_edit(h), WM_KEYDOWN, end as usize, 1);
        };
        type_in(w.alert_level, "27", VK_RETURN);
        assert_eq!(settings::alert_level(), 27);
        type_in(w.alert_level, "999", VK_RETURN);
        assert_eq!((settings::alert_level(), text_of(number_edit(w.alert_level)).as_str()), (50, "50"));
        type_in(w.alert_level, "", VK_RETURN);
        assert_eq!((settings::alert_level(), text_of(number_edit(w.alert_level)).as_str()), (50, "50"));
        type_in(w.alert_level, "15", VK_RETURN);
        type_in(w.green, "40", VK_UP);
        assert_eq!(settings::green_level(), 45);
        type_in(w.yellow, "90", VK_RETURN);
        assert_eq!((settings::green_level(), settings::yellow_level()), (45, 40), "yellow stays under green");
        type_in(w.green, "10", VK_RETURN);
        assert_eq!((settings::green_level(), settings::yellow_level()), (45, 40));
        type_in(w.yellow, "20", VK_RETURN);
        type_in(w.green, "50", VK_RETURN);
        assert_eq!((settings::green_level(), settings::yellow_level()), (50, 20));
        // Alert off: its level cannot be changed.
        click(w.alert);
        assert_eq!(unsafe { IsWindowEnabled(number_edit(w.alert_level)) }, 0);
        click(w.alert);
        assert!(unsafe { IsWindowEnabled(number_edit(w.alert_level)) } != 0);
        unsafe { SetFocus(w.tabs) };
    });

    // Keyboard: Tab goes through every control and comes back, and never gets stuck.
    let start = ui(|| unsafe { GetFocus() } as usize);
    if start != 0 {
        let mut seen = vec![start];
        for _ in 0..40 {
            key(VK_TAB);
            let f = ui(|| unsafe { GetFocus() } as usize);
            if f == start {
                break;
            }
            assert!(!seen.contains(&f), "Tab goes back to a control already visited");
            seen.push(f);
        }
        println!("Tab: {} controls", seen.len());
        assert!((13..=17).contains(&seen.len()), "controls reached with Tab: {}", seen.len());
        key(VK_RIGHT);
        assert_eq!(ui(selected_tab), 1);
        key(VK_LEFT);
    }

    // Language, theme and style: the texts always fit, and nothing leaks.
    for scale in [1.0f32, 1.25, 1.5, 2.0] {
        ui(move || {
            close();
            theme::force_scale(scale);
            show();
            let w = get().unwrap();
            for (l, code) in ["fr", "en"].iter().enumerate() {
                choose(w.language, l);
                assert_eq!((settings::language().as_str(), lang::code()), (*code, *code));
                for (i, style) in STYLES.iter().enumerate() {
                    click(w.cards[i]);
                    assert!(settings::style() == *style && checked(w.cards[i]) && w.cards.iter().filter(|c| checked(**c)).count() == 1);
                    check_layout(&w, &format!("{code} {style} {scale}"));
                }
            }
        });
    }
    // Small screen: the window stays inside, the page scrolls, and follows the keyboard.
    ui(|| {
        close();
        theme::force_scale(1.0);
        SMALL_SCREEN.set(true);
        show();
        let w = get().unwrap();
        let mut r = area(0, 0, 0, 0);
        unsafe { GetWindowRect(w.hwnd, &mut r) };
        assert!(height(&r) <= 560 && w.scroll_range() > 50, "{} px high", height(&r));
        check_layout(&w, "small screen");
        w.show_control(w.log);
        assert!(w.scroll.get() > 0);
        w.show_control(w.language);
        let up = w.scroll.get();
        let value = settings::interval();
        unsafe { SendMessageW(w.interval, WM_MOUSEWHEEL, (-120i32 << 16) as u32 as usize, 0) };
        assert!(w.scroll.get() > up && settings::interval() == value, "the wheel scrolls and changes nothing");
        shot(w.hwnd, "window-small");
        select_tab(w.tabs, 1);
        assert_eq!(w.scroll.get(), 0);
        close();
        SMALL_SCREEN.set(false);
    });
    ui(|| {
        theme::force_scale(1.0);
        show();
        choose(get().unwrap().language, 0);
    });
    for (m, mode) in ["light", "dark"].into_iter().enumerate() {
        for (i, style) in STYLES.into_iter().enumerate() {
            ui(move || {
                let w = get().unwrap();
                choose(w.theme, m + 1);
                click(w.cards[i]);
                assert_eq!(settings::theme(), mode);
                show_tab(i % 3);
            });
            std::thread::sleep(Duration::from_millis(60));
            ui(move || shot(hwnd(), &format!("window-{style}-{mode}")));
        }
    }
    let before = objects();
    for i in 0..36 {
        ui(move || {
            let w = get().unwrap();
            click(w.cards[i % 6]);
            show_tab(i % 3);
            if i % 4 == 0 {
                close();
                show();
            }
        });
    }
    let after = objects();
    println!("GDI/USER objects: {before:?} -> {after:?}");
    assert!(after.0 <= before.0 + 12 && after.1 <= before.1 + 6, "leak");

    // Update panel, every state.
    ui(|| {
        let w = get().unwrap();
        show_tab(2);
        let mut u = updater::Info::default();
        (u.version, u.page) = (Some((9, 9, 9)), "https://github.com/x".into());
        w.release.replace(Some(u));
        for s in [Update::Checking, Update::Available, Update::Downloading(42), Update::Error("message ".repeat(20)), Update::UpToDate] {
            let on = s == Update::Available;
            w.set_update(s);
            assert_eq!(unsafe { IsWindowEnabled(w.install) } != 0, on);
            check_layout(&w, "update");
        }
        w.set_update(Update::Available);
        shot(w.hwnd, "window-update");
    });

    // Details window: open, content, close with Esc, not reopened right away.
    ui(|| {
        close();
        assert!(hwnd().is_null());
        details::show();
        assert!(details::visible());
    });
    for (n, r) in [
        Reading { state: State::Ok, percent: 72, millivolts: 3920, name: "Pulsar X2 V2 Mini".into(), key: "p".into(), ..Default::default() },
        Reading { state: State::Ok, percent: 95, charging: true, voltage_based: true, name: "Pulsar X2 V2 Mini".into(), key: "p".into(), ..Default::default() },
    ].into_iter().enumerate() {
        ui(move || {
            details::set_content(r, None);
            if !details::visible() {
                details::show();
            }
        });
        std::thread::sleep(Duration::from_millis(80));
        let h = unsafe { FindWindowW(w("MouseBatteryTrayDetails").as_ptr(), null()) } as usize;
        ui(move || shot(h as HWND, &format!("details-{n}")));
    }
    ui(|| {
        details::hide();
        assert!(!details::visible() && details::just_hidden());
    });

    // Menu: opens, shows the right lines, closes. The owner window is looked up by its class.
    for (i, style) in STYLES.into_iter().enumerate() {
        ui(move || {
            tray::set_sample(vec![
                Reading { state: State::Ok, percent: 72, name: "Pulsar X2 V2 Mini".into(), key: "p".into(), ..Default::default() },
                Reading { state: State::Ok, percent: 40, name: "Logitech G PRO".into(), key: "l".into(), ..Default::default() },
            ]);
            tray::set_style(style);
            tray::set_theme(if i % 2 == 0 { "light" } else { "dark" });
        });
        tray::run(|| {
            let owner = unsafe { FindWindowW(w("MouseBatteryTrayMain").as_ptr(), w("Mouse Battery Tray").as_ptr()) };
            assert_eq!(menu::popup(owner, 500, 700, &tray::menu_items()), 0);
        });
        let find = || unsafe { FindWindowW(w("#32768").as_ptr(), null()) };
        wait("menu", || !find().is_null() && unsafe { IsWindowVisible(find()) } != 0);
        std::thread::sleep(Duration::from_millis(250));
        let owner = unsafe { FindWindowW(w("MouseBatteryTrayMain").as_ptr(), w("Mouse Battery Tray").as_ptr()) };
        for _ in 0..3 {
            unsafe { PostMessageW(owner, WM_KEYDOWN, VK_DOWN as usize, 0) };
        }
        std::thread::sleep(Duration::from_millis(150));
        shot(find(), &format!("menu-{style}"));
        unsafe { PostMessageW(owner, WM_CANCELMODE, 0, 0) };
        ui(|| ());
    }

    ui(|| {
        tray::set_style("classic");
        tray::set_theme("system");
        tray::set_language("en");
    });
    tray::run(tray::exit);
    let t = Instant::now();
    while !app.is_finished() {
        assert!(t.elapsed() < Duration::from_secs(5), "the app does not stop");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(app.join().unwrap(), 0);
}
