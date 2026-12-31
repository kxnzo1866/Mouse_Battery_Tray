// Settings: HKCU\Software\MouseBatteryTray in standard mode, portable.ini next to the exe in portable mode
// (nothing in the registry then). Same names and values as the previous versions of the app.

use crate::{theme, win};
use std::{collections::HashMap, fs, path::PathBuf, sync::{Mutex, OnceLock}};
use windows_sys::Win32::{System::Registry::HKEY_CURRENT_USER, UI::Shell::CSIDL_STARTUP};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "MouseBatteryTray";
const KEY: &str = r"Software\MouseBatteryTray";

pub const INTERVALS: [i32; 5] = [30, 60, 120, 300, 600]; // seconds
pub const ALERT_MIN: i32 = 5;
pub const ALERT_MAX: i32 = 50;
pub const COLOR_GAP: i32 = 5;
pub const YELLOW_MIN: i32 = 5;
pub const GREEN_MAX: i32 = 100;

pub fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

// The tests always run in portable mode, in a temporary folder: the real settings are never touched.
#[cfg(test)]
pub fn exe_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("mbt-test-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("portable.ini"), "; comment\r\nLanguage=en\r\nLowBatteryAlert=1\r\n").unwrap();
        d
    })
    .clone()
}

#[cfg(not(test))]
pub fn exe_dir() -> PathBuf {
    exe().parent().map(PathBuf::from).unwrap_or_default()
}

fn portable_file() -> PathBuf {
    exe_dir().join("portable.ini")
}

pub fn is_portable() -> bool {
    static P: OnceLock<bool> = OnceLock::new();
    *P.get_or_init(|| portable_file().exists())
}

// Values already read or written (None = not saved): the app is the only one to change them while it runs.
static CACHE: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

fn ini_lines() -> std::io::Result<Vec<String>> {
    let b = fs::read(portable_file())?;
    Ok(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').lines().map(String::from).collect())
}

fn ini_value<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let (k, v) = line.split_once('=')?;
    k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
}

fn load(name: &str) -> Option<String> {
    if is_portable() {
        return ini_lines().ok()?.iter().find_map(|l| ini_value(l, name).map(String::from));
    }
    match win::reg_get(HKEY_CURRENT_USER, KEY, name)? {
        win::Value::Text(t) => Some(t),
        win::Value::Number(n) => Some((n as i32).to_string()),
    }
}

fn get(name: &str) -> Option<String> {
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    c.get_or_insert_with(HashMap::new).entry(name.into()).or_insert_with(|| load(name)).clone()
}

// A setting that cannot be saved still applies until the app is closed.
fn set(name: &str, value: &str) {
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    c.get_or_insert_with(HashMap::new).insert(name.into(), Some(value.into()));
    if is_portable() {
        if let Ok(mut lines) = ini_lines() {
            let line = format!("{name}={value}");
            let mut found = false;
            for l in lines.iter_mut().filter(|l| ini_value(l, name).is_some()) {
                *l = line.clone();
                found = true;
            }
            if !found {
                lines.push(line);
            }
            let _ = fs::write(portable_file(), lines.join("\r\n") + "\r\n");
        }
    } else {
        let _ = win::reg_set(KEY, name, value);
    }
}

fn number(name: &str, default: i32, min: i32, max: i32) -> i32 {
    get(name).and_then(|v| v.trim().parse().ok()).map_or(default, |v: i32| v.clamp(min, max))
}

fn flag(name: &str, default: bool) -> bool {
    match get(name) {
        Some(v) if default => v != "0",
        Some(v) => v == "1",
        None => default,
    }
}

fn set_flag(name: &str, on: bool) {
    set(name, if on { "1" } else { "0" });
}

// "fr", "en", or "" when nothing is saved (the installer writes it; otherwise the Windows language is used).
pub fn language() -> String {
    get("Language").filter(|l| l == "fr" || l == "en").unwrap_or_default()
}
pub fn set_language(code: &str) {
    set("Language", code);
}

pub fn theme() -> String {
    theme::normalize_mode(&get("Theme").unwrap_or_default()).into()
}
pub fn set_theme(mode: &str) {
    set("Theme", theme::normalize_mode(mode));
}

pub fn style() -> String {
    theme::normalize_style(&get("VisualStyle").unwrap_or_default()).into()
}
pub fn set_style(style: &str) {
    set("VisualStyle", theme::normalize_style(style));
}

// Transparency effects of the styles (Mica, Acrylic).
pub fn effects() -> bool {
    flag("TransparencyEffects", true)
}
pub fn set_effects(on: bool) {
    set_flag("TransparencyEffects", on);
}

pub fn selected_device() -> String {
    get("SelectedDevice").unwrap_or_default()
}
pub fn set_selected_device(key: &str) {
    set("SelectedDevice", key);
}

pub fn alert_enabled() -> bool {
    flag("LowBatteryAlert", true)
}
pub fn alert_level() -> i32 {
    number("AlertLevel", 15, ALERT_MIN, ALERT_MAX)
}
pub fn set_alert(on: bool, level: i32) {
    set_flag("LowBatteryAlert", on);
    set("AlertLevel", &level.clamp(ALERT_MIN, ALERT_MAX).to_string());
}

// Icon colours: green from green_level %, yellow from yellow_level %, red below.
// Yellow always stays at least COLOR_GAP under green.
pub fn green_level() -> i32 {
    number("ColorGreenLevel", 50, YELLOW_MIN + COLOR_GAP, GREEN_MAX)
}
pub fn yellow_level() -> i32 {
    number("ColorYellowLevel", 20, YELLOW_MIN, GREEN_MAX - COLOR_GAP).min(green_level() - COLOR_GAP)
}
pub fn set_color_levels(green: i32, yellow: i32) {
    let green = green.clamp(YELLOW_MIN + COLOR_GAP, GREEN_MAX);
    set("ColorGreenLevel", &green.to_string());
    set("ColorYellowLevel", &yellow.clamp(YELLOW_MIN, green - COLOR_GAP).to_string());
}

pub fn interval() -> i32 {
    let v = number("RefreshInterval", 60, INTERVALS[0], INTERVALS[4]);
    INTERVALS.into_iter().find(|&i| i >= v).unwrap_or(60)
}
pub fn set_interval(seconds: i32) {
    set("RefreshInterval", &seconds.to_string());
}

// Read less often while the level does not change.
pub fn adaptive() -> bool {
    flag("AdaptiveReading", true)
}
pub fn set_adaptive(on: bool) {
    set_flag("AdaptiveReading", on);
}

// Percentage drawn as digits in the tray icon instead of the battery.
pub fn icon_percent() -> bool {
    flag("IconPercent", false)
}
pub fn set_icon_percent(on: bool) {
    set_flag("IconPercent", on);
}

pub fn log_enabled() -> bool {
    flag("DiagnosticLog", false)
}
pub fn set_log_enabled(on: bool) {
    set_flag("DiagnosticLog", on);
}

// ---- Start with Windows ----
// Standard mode: a value under HKCU\...\Run (also written by the installer).
// Portable mode: a shortcut in the user's Startup folder, so the registry is never touched.

#[cfg(test)]
fn startup_folder() -> PathBuf {
    let _ = CSIDL_STARTUP;
    exe_dir()
}
#[cfg(not(test))]
fn startup_folder() -> PathBuf {
    win::known_folder(CSIDL_STARTUP)
}

fn shortcut() -> PathBuf {
    startup_folder().join("Mouse Battery Tray.lnk")
}

pub fn startup_enabled() -> bool {
    if is_portable() { shortcut().exists() } else { win::reg_get(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME).is_some() }
}

pub fn set_startup(on: bool) -> Result<(), String> {
    let exe = exe();
    match (is_portable(), on) {
        (true, true) => win::create_shortcut(&shortcut().to_string_lossy(), &exe.to_string_lossy(), &exe_dir().to_string_lossy()),
        (true, false) if shortcut().exists() => fs::remove_file(shortcut()).map_err(|e| e.to_string()),
        (true, false) => Ok(()),
        (false, true) => win::reg_set(RUN_KEY, RUN_NAME, &format!("\"{}\"", exe.display())),
        (false, false) => win::reg_delete(RUN_KEY, RUN_NAME),
    }
}

#[cfg(test)]
pub static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_settings() {
        let _l = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(is_portable());
        assert_eq!(language(), "en");
        assert!(alert_enabled() && !icon_percent());
        set_alert(false, 200);
        assert_eq!((alert_enabled(), alert_level()), (false, ALERT_MAX));
        set_color_levels(30, 90);
        assert_eq!((green_level(), yellow_level()), (30, 25));
        set_interval(100);
        assert_eq!(interval(), 120);
        set_selected_device("logitech:Souris é");
        let text = fs::read_to_string(portable_file()).unwrap();
        assert!(text.starts_with("; comment\r\nLanguage=en\r\nLowBatteryAlert=0\r\n"), "{text}");
        assert!(text.contains("SelectedDevice=logitech:Souris é\r\n") && text.matches("AlertLevel").count() == 1, "{text}");
        // What was written is read back from the file, not only from memory.
        *CACHE.lock().unwrap() = None;
        assert_eq!((green_level(), yellow_level(), selected_device().as_str()), (30, 25, "logitech:Souris é"));
        set("AlertLevel", "abc");
        assert_eq!(alert_level(), 15);
        set_color_levels(50, 20);
        set_selected_device("");
        set_alert(true, 15);

        assert!(!startup_enabled());
        set_startup(true).unwrap();
        assert!(startup_enabled() && fs::metadata(shortcut()).unwrap().len() > 100);
        set_startup(false).unwrap();
        assert!(!startup_enabled());
        set_startup(false).unwrap();
    }
}
