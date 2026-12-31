// Optional diagnostic log (off by default). Same content as the --once mode, written at every reading,
// plus the app events. Size-limited: MouseBatteryTray.log rotates into .1.log and .2.log (3 x 1 MB at most).
// Standard mode: %LOCALAPPDATA%\MouseBatteryTray\logs. Portable mode: "logs" folder next to the exe.

use crate::{settings, win};
use std::{fs, io::Write, path::PathBuf, sync::{atomic::{AtomicBool, Ordering}, Mutex}};
use windows_sys::Win32::UI::Shell::{CSIDL_LOCAL_APPDATA, CSIDL_PROFILE};

pub const MAX_BYTES: u64 = 1024 * 1024;
pub const FILES: usize = 3;
static ENABLED: AtomicBool = AtomicBool::new(false);
static SYNC: Mutex<()> = Mutex::new(());

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn enable(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn folder() -> PathBuf {
    if settings::is_portable() {
        settings::exe_dir().join("logs")
    } else {
        win::known_folder(CSIDL_LOCAL_APPDATA).join("MouseBatteryTray").join("logs")
    }
}

pub fn file() -> PathBuf {
    folder().join("MouseBatteryTray.log")
}

fn rotated(i: usize) -> PathBuf {
    folder().join(format!("MouseBatteryTray.{i}.log"))
}

// Logs are meant to be shared in a bug report: hide the Windows user folder (user name) and the
// Bluetooth address that Windows puts in device paths ("..._d4a2c6f0b1c3&col01#...").
pub fn clean(text: &str) -> String {
    clean_with(text, &win::known_folder(CSIDL_PROFILE).to_string_lossy())
}

fn clean_with(text: &str, home: &str) -> String {
    let t: Vec<char> = text.chars().collect();
    let h: Vec<char> = home.chars().collect();
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < t.len() {
        let end = i + h.len();
        if h.len() > 3 && end <= t.len() && t[i..end].iter().zip(&h).all(|(a, b)| same(*a, *b))
            && t.get(end).is_none_or(|c| c.is_whitespace() || "\\/\",;)".contains(*c))
        {
            out.push_str("%USERPROFILE%");
            i = end;
        } else if t[i] == '_' && i + 13 < t.len() && t[i + 1..i + 13].iter().all(char::is_ascii_hexdigit) && matches!(t[i + 13], '&' | '#') {
            out.push_str("_(address)");
            i += 13;
        } else {
            out.push(t[i]);
            i += 1;
        }
    }
    out
}

pub fn write(text: &str) {
    if !enabled() || text.is_empty() {
        return;
    }
    let stamp = win::Time::now().stamp();
    let mut s = String::new();
    for (i, line) in clean(text).trim_end().lines().enumerate() {
        s.push_str(&if i == 0 { format!("{stamp}  ") } else { " ".repeat(stamp.len() + 2) });
        s.push_str(line);
        s.push_str("\r\n");
    }
    let _guard = SYNC.lock().unwrap_or_else(|e| e.into_inner());
    let _ = append(&s); // logging must never break the app
}

fn append(s: &str) -> std::io::Result<()> {
    fs::create_dir_all(folder())?;
    // MouseBatteryTray.log -> .1.log -> .2.log -> deleted.
    if fs::metadata(file()).is_ok_and(|m| m.len() >= MAX_BYTES) {
        for i in (1..FILES - 1).rev() {
            if rotated(i).exists() {
                fs::rename(rotated(i), rotated(i + 1))?;
            }
        }
        fs::rename(file(), rotated(1))?;
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(file())?;
    if f.metadata()?.len() == 0 {
        f.write_all("\u{feff}".as_bytes())?;
    }
    f.write_all(s.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy() {
        let c = |t| clean_with(t, r"C:\Users\Zoé");
        assert_eq!(c(r"started (standard, c:\users\ZOÉ\AppData\x.exe)"), r"started (standard, %USERPROFILE%\AppData\x.exe)");
        assert_eq!(c(r"C:\Users\Zoé2\x"), r"C:\Users\Zoé2\x");
        assert_eq!(c(r"C:\Users\Zoé"), "%USERPROFILE%");
        assert_eq!(c("hid#{00805f9b34fb}_dev_vid&02046d_d4a2c6f0b1c3&col01#9"), "hid#{00805f9b34fb}_dev_vid&02046d_(address)&col01#9");
        let usb = r"\\?\hid#vid_3554&pid_f508&mi_01&col05#b&103f0725&0&0004#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(c(usb), usb);
    }

    #[test]
    fn rotation() {
        enable(true);
        for i in 0..5 {
            write(&format!("first {i}\nsecond"));
            assert!(fs::read_to_string(file()).unwrap().contains(&format!("  first {i}\r\n                     second\r\n")));
            fs::OpenOptions::new().append(true).open(file()).unwrap().write_all(&vec![b'x'; MAX_BYTES as usize]).unwrap();
        }
        enable(false);
        assert_eq!(fs::read_dir(folder()).unwrap().count(), FILES);
        assert!(fs::read_to_string(rotated(2)).unwrap().contains("first 2"));
    }
}
