// Small helpers around the Windows API: strings, registry, dates, errors, shell.

use std::{ffi::c_void, path::PathBuf, ptr::null_mut};
use windows_sys::{
    core::GUID,
    Win32::{
        Foundation::*,
        Globalization::GetDateFormatEx,
        System::{
            Com::*, Diagnostics::Debug::*, LibraryLoader::GetModuleHandleW, Registry::*,
            SystemInformation::GetSystemTimeAsFileTime, Time::*,
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

// Text of a buffer, up to its first zero.
pub fn from_w(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
}

/// # Safety
/// `p` must be null or point to a zero-terminated string.
pub unsafe fn from_ptr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

pub fn last_error() -> u32 {
    unsafe { GetLastError() }
}

// Message of a Windows (or WinHTTP) error, in the language of Windows.
pub fn error_text(code: u32) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe {
        let module = GetModuleHandleW(w("winhttp.dll").as_ptr());
        let from = if module.is_null() { 0 } else { FORMAT_MESSAGE_FROM_HMODULE };
        FormatMessageW(FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS | from, module, code, 0, buf.as_mut_ptr(), 512, std::ptr::null())
    };
    let t = String::from_utf16_lossy(&buf[..n as usize]).trim().to_string();
    if t.is_empty() { format!("error {code}") } else { t }
}

// Shows a window for sure: Windows ignores the first request of an app that was itself started hidden or minimized.
pub fn show_window(h: HWND, how: i32) {
    unsafe {
        ShowWindow(h, how);
        if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
    }
}

// ---- Registry ----

pub enum Value {
    Text(String),
    Number(u32),
}

pub fn reg_get(root: HKEY, path: &str, name: &str) -> Option<Value> {
    let (path, name) = (w(path), w(name));
    let mut buf = vec![0u16; 512];
    loop {
        let (mut kind, mut len) = (0u32, (buf.len() * 2) as u32);
        let r = unsafe {
            RegGetValueW(root, path.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_DWORD, &mut kind, buf.as_mut_ptr() as *mut c_void, &mut len)
        };
        match r {
            ERROR_SUCCESS if kind == REG_DWORD => return Some(Value::Number(buf[0] as u32 | (buf[1] as u32) << 16)),
            ERROR_SUCCESS => return Some(Value::Text(from_w(&buf))),
            ERROR_MORE_DATA if buf.len() < 1 << 20 => buf = vec![0; (len as usize / 2 + 1).max(buf.len() * 2)],
            _ => return None,
        }
    }
}

pub fn reg_number(root: HKEY, path: &str, name: &str) -> Option<u32> {
    match reg_get(root, path, name) {
        Some(Value::Number(n)) => Some(n),
        _ => None,
    }
}

pub fn reg_set(path: &str, name: &str, value: &str) -> Result<(), String> {
    let v = w(value);
    let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, w(path).as_ptr(), w(name).as_ptr(), REG_SZ, v.as_ptr() as *const c_void, (v.len() * 2) as u32) };
    if r == ERROR_SUCCESS { Ok(()) } else { Err(error_text(r)) }
}

pub fn reg_delete(path: &str, name: &str) -> Result<(), String> {
    let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, w(path).as_ptr(), w(name).as_ptr()) };
    if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(error_text(r)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry() {
        let key = r"Software\MouseBatteryTrayTest";
        let long = "é".repeat(1500);
        for v in ["fr", "", "logitech:Souris é", long.as_str()] {
            reg_set(key, "Value", v).unwrap();
            assert!(matches!(reg_get(HKEY_CURRENT_USER, key, "Value"), Some(Value::Text(t)) if t == v));
        }
        reg_delete(key, "Value").unwrap();
        reg_delete(key, "Value").unwrap();
        assert!(reg_get(HKEY_CURRENT_USER, key, "Value").is_none());
        unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, w(key).as_ptr()) };
    }

    #[test]
    fn dates() {
        let t = Time::now();
        assert_eq!(t.seconds_until(t.plus_seconds(90)), 90.0);
        assert_eq!(t.when("fr-FR"), t.clock());
        let old = t.plus_seconds(-3 * 86400).when("fr-FR");
        assert!(old.contains(", ") && old.len() > 12, "{old}");
        assert!(!error_text(5).is_empty() && !error_text(12007).starts_with("error"));
    }
}

// ---- Dates ----

// Moment in time (UTC, units of 100 ns); NEVER = not set.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub struct Time(pub i64);

impl Time {
    pub const NEVER: Time = Time(0);

    pub fn now() -> Time {
        let mut f = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        unsafe { GetSystemTimeAsFileTime(&mut f) };
        Time((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64)
    }

    pub fn plus_seconds(self, s: i64) -> Time {
        Time(self.0 + s * 10_000_000)
    }

    pub fn seconds_until(self, later: Time) -> f64 {
        (later.0 - self.0) as f64 / 10_000_000.0
    }

    pub fn local(self) -> SYSTEMTIME {
        unsafe {
            let f = FILETIME { dwLowDateTime: self.0 as u32, dwHighDateTime: (self.0 >> 32) as u32 };
            let (mut utc, mut local) = (std::mem::zeroed(), std::mem::zeroed());
            FileTimeToSystemTime(&f, &mut utc);
            SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local);
            local
        }
    }

    pub fn clock(self) -> String {
        let t = self.local();
        format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
    }

    pub fn stamp(self) -> String {
        let t = self.local();
        format!("{:04}-{:02}-{:02} {}", t.wYear, t.wMonth, t.wDay, self.clock())
    }

    // Time only, with the day when it is not today.
    pub fn when(self, locale: &str) -> String {
        let (t, n) = (self.local(), Time::now().local());
        if (t.wYear, t.wMonth, t.wDay) == (n.wYear, n.wMonth, n.wDay) {
            return self.clock();
        }
        let mut buf = [0u16; 64];
        unsafe { GetDateFormatEx(w(locale).as_ptr(), 0, &t, w("ddd d MMM").as_ptr(), buf.as_mut_ptr(), 64, std::ptr::null()) };
        format!("{}, {:02}:{:02}", from_w(&buf), t.wHour, t.wMinute)
    }
}

// ---- Shell ----

pub fn known_folder(csidl: u32) -> PathBuf {
    let mut buf = [0u16; 260];
    unsafe { SHGetFolderPathW(null_mut(), csidl as i32, null_mut(), 0, buf.as_mut_ptr()) };
    PathBuf::from(from_w(&buf))
}

// Opens a file, link or program the way Explorer does.
pub fn shell_open(target: &str, args: &str) -> Result<(), String> {
    let r = unsafe { ShellExecuteW(null_mut(), std::ptr::null(), w(target).as_ptr(), w(args).as_ptr(), std::ptr::null(), SW_SHOWNORMAL) };
    if r as usize > 32 { Ok(()) } else { Err(error_text(last_error())) }
}

pub fn message(owner: HWND, text: &str, title: &str, flags: u32) -> i32 {
    unsafe { MessageBoxW(owner, w(text).as_ptr(), w(title).as_ptr(), flags) }
}

const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
const IID_SHELL_LINK: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const IID_PERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

// Function number `i` of a COM object.
unsafe fn method(obj: *mut c_void, i: usize) -> *const c_void {
    *(*(obj as *const *const *const c_void)).add(i)
}

unsafe fn release(obj: *mut c_void) {
    let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(method(obj, 2));
    f(obj);
}

// Creates a .lnk shortcut (portable mode: start with Windows without touching the registry).
pub fn create_shortcut(link: &str, target: &str, folder: &str) -> Result<(), String> {
    type SetText = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
    type Query = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
    type Save = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;
    unsafe {
        let init = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut obj = null_mut();
        let mut hr = CoCreateInstance(&CLSID_SHELL_LINK, null_mut(), CLSCTX_INPROC_SERVER, &IID_SHELL_LINK, &mut obj);
        if hr >= 0 {
            let set_folder: SetText = std::mem::transmute(method(obj, 9));
            let set_path: SetText = std::mem::transmute(method(obj, 20));
            hr = set_path(obj, w(target).as_ptr());
            if hr >= 0 {
                hr = set_folder(obj, w(folder).as_ptr());
            }
            let mut file = null_mut();
            if hr >= 0 {
                let query: Query = std::mem::transmute(method(obj, 0));
                hr = query(obj, &IID_PERSIST_FILE, &mut file);
            }
            if hr >= 0 {
                let save: Save = std::mem::transmute(method(file, 6));
                hr = save(file, w(link).as_ptr(), 1);
                release(file);
            }
            release(obj);
        }
        if init >= 0 {
            CoUninitialize();
        }
        if hr >= 0 { Ok(()) } else { Err(error_text(hr as u32)) }
    }
}
