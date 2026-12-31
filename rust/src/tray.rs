// Notification area icon: state of the app, regular readings, Windows events, right-click menu.

use crate::devices::{Reader, Reading, State};
use crate::draw::{battery_icon, IconMode};
use crate::hid::{is_vendor, Log, WindowsBus};
use crate::lang::{self, f, t};
use crate::menu::{self, Item};
use crate::track::{is_settling, Mice, Track};
use crate::win::{self, from_ptr, w, Time};
use crate::{controls, details, logger, settings, settings_window, theme, updater};
use std::{cell::RefCell, ptr::{null, null_mut}, sync::{atomic::{AtomicUsize, Ordering}, Mutex}};
use windows_sys::Win32::{
    Devices::HumanInterfaceDevice::HidD_GetHidGuid,
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, RemoteDesktop::*, Threading::*},
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub const SHOW_EVENT: &str = if cfg!(test) { "MouseBatteryTray_ShowSettingsTest" } else { "MouseBatteryTray_ShowSettings" };
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
const WM_TRAY: u32 = WM_APP + 1;
const WM_RUN: u32 = WM_APP + 2;
const TIMER_READ: usize = 1; // regular readings
const TIMER_SOON: usize = 2; // reading soon after an event

struct App {
    hwnd: HWND,
    mice: Mice,
    current: Reading,
    track: Option<Track>,
    busy: bool,
    pending: bool,
    soon_reason: &'static str,
    last_refresh: Time,
    next_refresh: Time,
    icon: HICON,
    icon_look: String, // what the current icon shows: redrawn only when it changes
    battery: (i32, IconMode),
    tip: String,
    shown: bool, // the icon is in the notification area
    taskbar_created: u32,
    key_time: Time,
}

thread_local!(static APP: RefCell<App> = RefCell::new(App {
    hwnd: null_mut(), mice: Mice::default(), current: Reading::default(), track: None, busy: false, pending: false, soon_reason: "",
    last_refresh: Time::NEVER, next_refresh: Time::NEVER, icon: null_mut(), icon_look: String::new(), battery: (0, IconMode::Empty),
    tip: String::new(), shown: false, taskbar_created: 0, key_time: Time::NEVER,
}));

// What the settings window shows.
pub struct View {
    pub current: Reading,
    pub track: Option<Track>,
    pub tracks: Vec<(String, String)>, // key, name
    pub selected: String,
    pub busy: bool,
    pub last_refresh: Time,
    pub next_refresh: Time,
}

pub fn view() -> View {
    APP.with_borrow(|a| View {
        current: a.current.clone(),
        track: a.track.clone(),
        tracks: a.mice.tracks.iter().map(|t| (t.key.clone(), t.name.clone())).collect(),
        selected: a.mice.selected.clone(),
        busy: a.busy,
        last_refresh: a.last_refresh,
        next_refresh: a.next_refresh,
    })
}

// Shows these readings without any icon or mouse (preview images, tests).
pub fn set_sample(list: Vec<Reading>) {
    APP.with_borrow_mut(|a| {
        a.mice.apply(list, false, 0);
        (a.current, a.track) = a.mice.pick();
        a.last_refresh = Time::now();
    });
}

// ---- Work handed over to the interface thread ----

static MAIN: AtomicUsize = AtomicUsize::new(0);

pub fn run(job: impl FnOnce() + Send + 'static) {
    let job: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(job));
    let p = Box::into_raw(job);
    let h = MAIN.load(Ordering::SeqCst) as HWND;
    unsafe {
        if h.is_null() || PostMessageW(h, WM_RUN, 0, p as LPARAM) == 0 {
            drop(Box::from_raw(p)); // the app is closing
        }
    }
}

// ---- Start and stop ----

pub fn start() -> i32 {
    logger::enable(settings::log_enabled());
    logger::write(&format!("Mouse Battery Tray {} started ({}, {})", updater::CURRENT, if settings::is_portable() { "portable" } else { "standard" }, settings::exe().display()));
    lang::set(&settings::language());
    theme::set(&settings::theme(), &settings::style(), settings::effects());
    unsafe {
        controls::register("MouseBatteryTrayMain", Some(main_proc), null_mut());
        // Never shown. Not a "message-only" window: those do not receive the messages sent by Windows to everyone.
        let h = CreateWindowExW(0, w("MouseBatteryTrayMain").as_ptr(), w("Mouse Battery Tray").as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        MAIN.store(h as usize, Ordering::SeqCst);
        APP.with_borrow_mut(|a| {
            a.hwnd = h;
            a.mice.selected = settings::selected_device();
            a.taskbar_created = RegisterWindowMessageW(w("TaskbarCreated").as_ptr());
        });
        details::create(|| settings_window::show());
        watch_devices(h);
        WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        listen_for_second_launch();
        render();
        refresh("start");

        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if !settings_window::filter(&m) {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
    0
}

pub fn exit() {
    logger::write("Mouse Battery Tray stopped");
    settings_window::close();
    details::destroy();
    let h = MAIN.swap(0, Ordering::SeqCst) as HWND;
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &icon_data(h));
        WTSUnRegisterSessionNotification(h);
        DestroyWindow(h);
        PostQuitMessage(0);
    }
}

// Tells the app when a HID interface appears or disappears (receiver, cable, Bluetooth connection).
unsafe fn watch_devices(h: HWND) {
    let mut d: DEV_BROADCAST_DEVICEINTERFACE_W = std::mem::zeroed();
    d.dbcc_size = size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
    d.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
    HidD_GetHidGuid(&mut d.dbcc_classguid);
    RegisterDeviceNotificationW(h, &d as *const _ as _, DEVICE_NOTIFY_WINDOW_HANDLE);
}

// A second launch of the exe does not start another copy: it asks this one to show its settings.
fn listen_for_second_launch() {
    let e = unsafe { CreateEventW(null(), 0, 0, w(SHOW_EVENT).as_ptr()) } as usize;
    if e == 0 {
        return logger::write(&format!("Second-launch signal unavailable: {}", win::error_text(win::last_error())));
    }
    std::thread::spawn(move || {
        while unsafe { WaitForSingleObject(e as HANDLE, INFINITE) } == WAIT_OBJECT_0 {
            run(|| {
                logger::write("Second launch: showing the settings");
                settings_window::show();
            });
        }
    });
}

// ---- Readings ----

// Several events often come in a row (a receiver exposes several interfaces): they are merged into one reading.
fn read_soon(delay_ms: u32, reason: &'static str) {
    let h = APP.with_borrow_mut(|a| {
        a.mice.stable = 0;
        a.soon_reason = reason;
        a.hwnd
    });
    unsafe { SetTimer(h, TIMER_SOON, delay_ms, None) };
}

pub fn refresh(reason: &'static str) {
    static READER: Mutex<Option<Reader>> = Mutex::new(None);
    let start = APP.with_borrow_mut(|a| {
        // A reading is already running: do another one right after, so the event is not missed.
        if a.busy {
            a.pending = true;
        }
        !std::mem::replace(&mut a.busy, true)
    });
    if !start {
        return;
    }
    unsafe { KillTimer(APP.with_borrow(|a| a.hwnd), TIMER_READ) };
    let log_on = logger::enabled();
    let full = reason != "timer" && reason != "details opened"; // look for new mice after an event or on request
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(|| {
            let mut log = Log::new(log_on);
            let mut reader = READER.lock().unwrap_or_else(|e| e.into_inner());
            let list = reader.get_or_insert_with(Reader::default).read_all(&WindowsBus, &mut log, full);
            (list, log.take().unwrap_or_default())
        });
        run(move || read_finished(reason, r.unwrap_or_else(|_| (Vec::new(), "Exception during the reading\r\n".into()))));
    });
    settings_window::state_changed();
}

fn read_finished(reason: &str, (list, mut log): (Vec<Reading>, String)) {
    for r in &list {
        log.push_str(&format!("Result: {}\r\n", r.describe()));
    }
    if list.is_empty() {
        log.push_str("Result: no mouse found\r\n");
    }
    let (alert, level) = (settings::alert_enabled(), settings::alert_level());
    let (low, pending) = APP.with_borrow_mut(|a| {
        a.busy = false;
        a.last_refresh = Time::now();
        let low = a.mice.apply(list, alert, level);
        a.mice.count_stable();
        (low, std::mem::take(&mut a.pending))
    });
    render();
    let delay = schedule();
    logger::write(&format!("Reading ({reason})\n{log}Next reading in {delay} s (stable readings: {})", APP.with_borrow(|a| a.mice.stable)));
    for r in low {
        balloon(&t("Alert.Title"), &f("Alert.Text", &[&r.name, &lang::pct(r.percent)]));
    }
    if pending {
        read_soon(500, "queued event");
    }
    settings_window::state_changed();
}

// Plans the next regular reading.
fn schedule() -> i32 {
    let (base, adaptive, level) = (settings::interval(), settings::adaptive(), settings::alert_level());
    APP.with_borrow_mut(|a| {
        let delay = a.mice.next_delay(base, adaptive, level);
        unsafe { SetTimer(a.hwnd, TIMER_READ, delay as u32 * 1000, None) };
        a.next_refresh = Time::now().plus_seconds(delay as i64);
        delay
    })
}

// ---- Icon ----

fn icon_data(h: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = h;
    d.uID = 1;
    d
}

// Copies a text into a fixed-size field, cut if needed.
fn copy(to: &mut [u16], s: &str) {
    let mut n = 0;
    for c in s.chars() {
        let mut b = [0; 2];
        let u = c.encode_utf16(&mut b);
        if n + u.len() >= to.len() {
            break;
        }
        to[n..n + u.len()].copy_from_slice(u);
        n += u.len();
    }
    to[n] = 0;
}

// Other messages may arrive while Windows handles these calls: APP must not be borrowed during them.
fn update_tray() {
    let (mut d, shown) = APP.with_borrow(|a| {
        let mut d = icon_data(a.hwnd);
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = a.icon;
        copy(&mut d.szTip, &a.tip);
        (d, a.shown)
    });
    unsafe {
        if shown && Shell_NotifyIconW(NIM_MODIFY, &d) != 0 {
            return;
        }
        let added = Shell_NotifyIconW(NIM_ADD, &d) != 0;
        d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &d);
        APP.with_borrow_mut(|a| a.shown = added);
    }
}

fn balloon(title: &str, text: &str) {
    let mut d = icon_data(APP.with_borrow(|a| a.hwnd));
    d.uFlags = NIF_INFO;
    d.dwInfoFlags = NIIF_WARNING;
    copy(&mut d.szInfoTitle, title);
    copy(&mut d.szInfo, text);
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
}

// Text of the icon, with the level and look of the battery.
pub fn describe(r: &Reading, track: Option<&Track>) -> (String, i32, IconMode) {
    let name = if r.name.is_empty() { t("NoMouse") } else { r.name.clone() };
    let pct = lang::pct(r.percent);
    if r.state == State::Ok {
        return if r.charging && r.full {
            (f("Tip.Charged", &[&name, &lang::pct(100)]), 100, IconMode::Normal)
        } else if r.charging {
            (if r.voltage_based { f("Tip.Charging", &[&name]) } else { f("Tip.ChargingPct", &[&name, &pct]) }, 0, IconMode::Charging)
        } else if is_settling(r, track) {
            (f("Tip.Settling", &[&name]), r.percent, IconMode::Dim)
        } else {
            (f("Tip.Level", &[&name, &pct]), r.percent, IconMode::Normal)
        };
    }
    if let Some(last) = track.and_then(|t| t.last_trusted.as_ref()) {
        let key = match r.state { State::Asleep => "Tip.AsleepLast", State::Error => "Tip.ErrorLast", _ => "Tip.NotDetectedLast" };
        return (f(key, &[&name, &lang::pct(last.percent)]), last.percent, IconMode::Dim);
    }
    let text = match r.state {
        State::Asleep => f("Tip.Asleep", &[&name]),
        State::Error => f("Tip.Error", &[&name]),
        _ if track.is_some() => f("Tip.NotDetected", &[&name]),
        _ => t("NoMouse"),
    };
    (text, 0, IconMode::Empty)
}

// Redraws the icon, tooltip and details window from the last readings (also after a language change).
fn render() {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    let (dark, digits) = (theme::taskbar_dark(), settings::icon_percent());
    let (r, track) = APP.with_borrow_mut(|a| {
        let (r, track) = a.mice.pick();
        let (tip, level, mode) = describe(&r, track.as_ref());
        let look = format!("{level}/{mode:?}/{size}/{dark}/{digits}/{}/{}", settings::green_level(), settings::yellow_level());
        if look != a.icon_look {
            a.icon_look = look;
            a.battery = (level, mode);
            let old = std::mem::replace(&mut a.icon, battery_icon(level, mode, size, dark, digits));
            if !old.is_null() {
                unsafe { DestroyIcon(old) };
            }
        }
        a.tip = tip;
        (a.current, a.track) = (r.clone(), track.clone());
        (r, track)
    });
    update_tray();
    details::set_content(r, track);
}

// ---- Actions (menu, settings window) ----

pub fn select_device(key: &str) {
    settings::set_selected_device(key);
    APP.with_borrow_mut(|a| a.mice.selected = key.into());
    render();
    settings_window::state_changed();
}

pub fn set_language(code: &str) {
    settings::set_language(code);
    lang::set(code);
    render();
    settings_window::language_changed();
}

fn apply_look(mode: &str, style: &str, effects: bool) {
    theme::set(mode, style, effects);
    details::theme_changed();
    settings_window::theme_changed();
    settings_window::state_changed();
}

pub fn set_theme(mode: &str) {
    settings::set_theme(mode);
    apply_look(mode, theme::style(), theme::effects());
}

pub fn set_style(style: &str) {
    settings::set_style(style);
    apply_look(theme::mode(), style, theme::effects());
}

pub fn set_effects(on: bool) {
    settings::set_effects(on);
    apply_look(theme::mode(), theme::style(), on);
}

pub fn set_startup(on: bool) -> Result<(), String> {
    let r = settings::set_startup(on);
    settings_window::state_changed();
    r
}

pub fn set_alert(on: bool, level: i32) {
    settings::set_alert(on, level);
    settings_window::state_changed();
}

pub fn set_interval(seconds: i32) {
    settings::set_interval(seconds);
    reschedule();
}

pub fn set_adaptive(on: bool) {
    settings::set_adaptive(on);
    reschedule();
}

// During a reading, the next one is planned when it ends.
fn reschedule() {
    if !APP.with_borrow(|a| a.busy) {
        schedule();
    }
    settings_window::state_changed();
}

pub fn set_icon_percent(on: bool) {
    settings::set_icon_percent(on);
    render();
    settings_window::state_changed();
}

pub fn set_color_levels(green: i32, yellow: i32) {
    settings::set_color_levels(green, yellow);
    render();
    settings_window::state_changed();
}

pub fn set_logging(on: bool) {
    if !on {
        logger::write("Diagnostic log disabled");
    }
    settings::set_log_enabled(on);
    logger::enable(on);
    logger::write(&format!("Diagnostic log enabled (Mouse Battery Tray {})", updater::CURRENT));
    settings_window::state_changed();
}

// ---- Clicks and menu ----

fn toggle_details() {
    if details::visible() {
        details::hide();
    } else if !details::just_hidden() {
        // Clicking the icon first closes the window (focus loss): it is not reopened right away.
        details::show();
        refresh("details opened");
    }
}

const DETAILS: u32 = 1;
const REFRESH: u32 = 2;
const SETTINGS: u32 = 3;
const STARTUP: u32 = 4;
const ALERT: u32 = 5;
const PERCENT: u32 = 6;
const EXIT: u32 = 7;
const AUTOMATIC: u32 = 100; // then one number per mouse

pub fn menu_items() -> Vec<Item> {
    let v = view();
    let (tip, battery) = APP.with_borrow(|a| (a.tip.clone(), a.battery));
    let mut items = vec![
        Item { text: tip, battery: Some(battery), ..Default::default() },
        Item::separator(),
        Item::new(DETAILS, t("Menu.ShowDetails"), false),
        Item::new(REFRESH, t("Menu.Refresh"), false),
    ];
    // "Mouse to display": automatic, or one of the mice seen since the app started.
    if v.tracks.len() > 1 || !v.selected.is_empty() {
        let mut sub = vec![Item::new(AUTOMATIC, t("Menu.Automatic"), v.selected.is_empty())];
        if !v.tracks.is_empty() {
            sub.push(Item::separator());
        }
        for (i, (key, name)) in v.tracks.iter().enumerate() {
            sub.push(Item::new(AUTOMATIC + 1 + i as u32, name.clone(), *key == v.selected));
        }
        // Saved choice not seen since the app started.
        if !v.selected.is_empty() && !v.tracks.iter().any(|t| t.0 == v.selected) {
            sub.push(Item::new(0, f("Menu.MouseAbsent", &[crate::devices::name_from_key(&v.selected)]), true));
        }
        items.push(Item { text: t("Menu.Mouse"), sub, ..Default::default() });
    }
    items.extend([
        Item::new(SETTINGS, t("Menu.Settings"), false),
        Item::separator(),
        Item::new(STARTUP, t("Menu.Startup"), settings::startup_enabled()),
        Item::new(ALERT, f("Menu.Alert", &[&lang::pct(settings::alert_level())]), settings::alert_enabled()),
        Item::new(PERCENT, t("Menu.IconPercent"), settings::icon_percent()),
        Item::separator(),
        Item::new(EXIT, t("Menu.Exit"), false),
    ]);
    items
}

fn show_menu(h: HWND, x: i32, y: i32) {
    let keys: Vec<String> = view().tracks.into_iter().map(|t| t.0).collect();
    match menu::popup(h, x, y, &menu_items()) {
        DETAILS => {
            details::show();
            refresh("details opened");
        }
        REFRESH => refresh("manual"),
        SETTINGS => settings_window::show(),
        STARTUP => {
            if let Err(e) = set_startup(!settings::startup_enabled()) {
                win::message(null_mut(), &f("Err.Startup", &[&e]), &t("App.Name"), MB_OK | MB_ICONWARNING);
            }
        }
        ALERT => set_alert(!settings::alert_enabled(), settings::alert_level()),
        PERCENT => set_icon_percent(!settings::icon_percent()),
        EXIT => exit(),
        AUTOMATIC => select_device(""),
        id => {
            if let Some(k) = id.checked_sub(AUTOMATIC + 1).and_then(|i| keys.get(i as usize)) {
                select_device(k);
            }
        }
    }
}

// ---- Messages ----

unsafe extern "system" fn main_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_RUN => {
            let job = *Box::from_raw(lp as *mut Box<dyn FnOnce() + Send>);
            job();
            return 0;
        }
        WM_TRAY => {
            // Position of the click, on every screen.
            let (x, y) = (wp as i16 as i32, (wp >> 16) as i16 as i32);
            match lp as u32 & 0xFFFF {
                NIN_SELECT => toggle_details(),
                // Windows sends this twice for the Enter key.
                NIN_KEYSELECT => {
                    let last = APP.with_borrow_mut(|a| std::mem::replace(&mut a.key_time, Time::now()));
                    if !(0.0..0.3).contains(&last.seconds_until(Time::now())) {
                        toggle_details();
                    }
                }
                WM_CONTEXTMENU => show_menu(h, x, y),
                _ => {}
            }
            return 0;
        }
        WM_TIMER => {
            KillTimer(h, wp);
            refresh(if wp == TIMER_SOON { APP.with_borrow(|a| a.soon_reason) } else { "timer" });
            return 0;
        }
        WM_MEASUREITEM => {
            menu::measure_item(lp);
            return 1;
        }
        WM_DRAWITEM => {
            menu::draw_item(lp);
            return 1;
        }
        // Windows switched between light and dark (or changed its accent colour / transparency):
        // follow it, and redraw the tray icon.
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED if theme::windows_look_changed() => {
            apply_look(theme::mode(), theme::style(), theme::effects());
            render();
        }
        WM_POWERBROADCAST if matches!(wp as u32, PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC) => {
            logger::write("PC resumed from sleep");
            read_soon(5000, "resume from sleep");
        }
        // Laptops with modern standby do not always report a resume: unlocking the session also triggers a reading.
        WM_WTSSESSION_CHANGE if wp as u32 == WTS_SESSION_UNLOCK => {
            logger::write("Session unlocked");
            read_soon(2000, "session unlocked");
        }
        WM_DEVICECHANGE if lp != 0 && matches!(wp as u32, DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE) => {
            let d = lp as *const DEV_BROADCAST_DEVICEINTERFACE_W;
            if (*d).dbcc_devicetype == DBT_DEVTYP_DEVICEINTERFACE {
                let path = from_ptr(std::ptr::addr_of!((*d).dbcc_name) as *const u16);
                if is_vendor(&path, "3554") || is_vendor(&path, "046d") {
                    // A new device needs a moment before it answers.
                    let arrived = wp as u32 == DBT_DEVICEARRIVAL;
                    logger::write(&format!("Device {}: {path}", if arrived { "connected" } else { "removed" }));
                    read_soon(if arrived { 2500 } else { 1000 }, if arrived { "device connected" } else { "device removed" });
                }
            }
        }
        WM_CLOSE => {
            exit();
            return 0;
        }
        WM_ENDSESSION if wp != 0 => {
            exit();
            return 0;
        }
        // Explorer restarted: the icon has to be added again.
        _ if msg != 0 && APP.try_with(|a| a.try_borrow().is_ok_and(|a| a.taskbar_created == msg)).unwrap_or(false) => {
            APP.with_borrow_mut(|a| a.shown = false);
            update_tray();
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_texts() {
        let _l = settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        lang::set("fr");
        let r = |state, percent, charging, full, voltage_based| Reading { state, percent, charging, full, voltage_based, name: "M".into(), key: "x:M".into(), ..Default::default() };
        let known = |p| {
            let mut t = Track::new("x:M", "M");
            t.last_trusted = Some(r(State::Ok, p, false, false, false));
            t
        };
        let d = |r: &Reading, t: Option<&Track>| describe(r, t);
        assert_eq!(d(&r(State::Ok, 72, false, false, true), None), ("M\u{a0}: 72\u{a0}%".into(), 72, IconMode::Normal));
        assert_eq!(d(&r(State::Ok, 95, true, false, true), None), ("M\u{a0}: en charge".into(), 0, IconMode::Charging));
        assert_eq!(d(&r(State::Ok, 80, true, false, false), None), ("M\u{a0}: en charge (80\u{a0}%)".into(), 0, IconMode::Charging));
        assert_eq!(d(&r(State::Ok, 100, true, true, false), None), ("M\u{a0}: chargée (100\u{a0}%)".into(), 100, IconMode::Normal));
        assert_eq!(d(&r(State::Asleep, 0, false, false, false), Some(&known(40))), ("M\u{a0}: en veille (40\u{a0}%)".into(), 40, IconMode::Dim));
        assert_eq!(d(&r(State::Asleep, 0, false, false, false), None), ("M\u{a0}: en veille ou éteinte".into(), 0, IconMode::Empty));
        assert_eq!(d(&Reading::default(), None), ("Aucune souris détectée".into(), 0, IconMode::Empty));
        let mut b = [1u16; 5];
        copy(&mut b, "abc😀");
        assert_eq!(b, [97, 98, 99, 0, 1], "never cut in the middle of a character");
        lang::set("en");
    }
}
