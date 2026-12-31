// Updates: reads the latest release published on GitHub, downloads its installer, checks its SHA-256
// and starts it so it updates the current copy (standard or portable) in place.

use crate::{lang::{self, t}, settings, win};
use serde_json::Value;
use std::{ffi::c_void, fs, io::Write, path::{Path, PathBuf}, ptr::{null, null_mut}};
use windows_sys::Win32::{Networking::WinHttp::*, Security::Cryptography::*, System::Registry::HKEY_CURRENT_USER};

pub const REPO: &str = "kxnzo1866/Mouse_Battery_Tray";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const APP_ID: &str = "{F3477553-85CB-47BC-8BBF-E7B255F3805A}"; // same AppId as installer\setup.iss
const MAX_SIZE: u64 = 50 * 1024 * 1024;

pub type Version = (u32, u32, u32);

#[derive(Clone, Default, Debug)]
pub struct Info {
    pub version: Option<Version>, // None if the release tag is not a version number
    pub page: String,
    asset: String,
    url: String,
    sha256: String,
    size: u64,
}

pub fn format(v: Version) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

// "v1.3.0", "1.3", "v1.3.0-beta" -> 1.3.0 ; None if it is not a version.
fn parse_tag(tag: &str) -> Option<Version> {
    let t = tag.trim().trim_start_matches(['v', 'V']);
    let t = t.split(['-', '+', ' ']).next()?;
    let parts = t.split('.').map(|p| p.parse::<u32>()).collect::<Result<Vec<_>, _>>().ok()?;
    if !(2..=4).contains(&parts.len()) {
        return None;
    }
    Some((parts[0], parts[1], parts.get(2).copied().unwrap_or(0)))
}

pub fn is_newer(u: &Info) -> bool {
    u.version > parse_tag(CURRENT)
}

// ---- HTTP ----

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn check(ok: bool) -> Result<(), String> {
    if ok { Ok(()) } else { Err(win::error_text(win::last_error())) }
}

struct Response {
    request: Handle,
    _connection: Handle,
    _session: Handle,
    status: u32,
    length: u64,
}

// GET request over HTTPS (certificates and proxy handled by Windows; never redirected to plain HTTP).
fn request(url: &str, accept: &str) -> Result<Response, String> {
    let rest = url.strip_prefix("https://").ok_or_else(|| t("Upd.BadAddress"))?;
    let (host, path) = rest.split_once('/').ok_or_else(|| t("Upd.BadAddress"))?;
    unsafe {
        let session = Handle(WinHttpOpen(win::w(&format!("MouseBatteryTray/{CURRENT}")).as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0));
        check(!session.0.is_null())?;
        WinHttpSetTimeouts(session.0, 15000, 15000, 15000, 30000);
        let connection = Handle(WinHttpConnect(session.0, win::w(host).as_ptr(), 443, 0));
        check(!connection.0.is_null())?;
        let request = Handle(WinHttpOpenRequest(connection.0, win::w("GET").as_ptr(), win::w(&format!("/{path}")).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE));
        check(!request.0.is_null())?;
        let headers = win::w(&format!("Accept: {accept}"));
        check(WinHttpSendRequest(request.0, headers.as_ptr(), u32::MAX, null(), 0, 0, 0) != 0)?;
        check(WinHttpReceiveResponse(request.0, null_mut()) != 0)?;
        let mut status = 0u32;
        let mut len = 4;
        check(WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut status as *mut u32 as _, &mut len, null_mut()) != 0)?;
        let mut buf = [0u16; 32];
        len = 62;
        let known = WinHttpQueryHeaders(request.0, WINHTTP_QUERY_CONTENT_LENGTH, null(), buf.as_mut_ptr() as _, &mut len, null_mut()) != 0;
        let length = if known { win::from_w(&buf).trim().parse().unwrap_or(0) } else { 0 };
        Ok(Response { request, _connection: connection, _session: session, status, length })
    }
}

impl Response {
    // Next bytes; 0 = end.
    fn read(&self, buf: &mut [u8]) -> Result<usize, String> {
        let mut n = 0;
        check(unsafe { WinHttpReadData(self.request.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n) } != 0)?;
        Ok(n as usize)
    }
}

// Latest published release (drafts and pre-releases are ignored by GitHub).
pub fn fetch_latest() -> Result<Info, String> {
    let r = request(&format!("https://api.github.com/repos/{REPO}/releases/latest"), "application/vnd.github+json")?;
    match r.status {
        200 => {}
        404 => return Err(t("Upd.NoRelease")),
        s => return Err(format!("HTTP {s}")),
    }
    let (mut json, mut buf) = (Vec::new(), vec![0u8; 65536]);
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        json.extend_from_slice(&buf[..n]);
        if json.len() > 8 << 20 {
            return Err(t("Upd.BadAnswer"));
        }
    }
    parse_release(&json).ok_or_else(|| t("Upd.BadAnswer"))
}

fn parse_release(json: &[u8]) -> Option<Info> {
    let rel: Value = serde_json::from_slice(json).ok()?;
    rel.as_object()?;
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut u = Info { version: parse_tag(&text(&rel, "tag_name")), page: text(&rel, "html_url"), ..Default::default() };
    for a in rel["assets"].as_array().into_iter().flatten() {
        let name = text(a, "name");
        let lower = name.to_lowercase();
        if lower.ends_with(".exe") && lower.contains("setup") {
            u.asset = name;
            u.url = text(a, "browser_download_url");
            u.size = a["size"].as_u64().unwrap_or(0);
            u.sha256 = text(a, "digest").to_lowercase().strip_prefix("sha256:").unwrap_or("").to_string();
            break;
        }
    }
    Some(u)
}

fn sha256(data: &[u8]) -> Result<String, String> {
    let mut out = [0u8; 32];
    let r = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32) };
    if r < 0 {
        return Err(win::error_text(r as u32));
    }
    Ok(out.iter().map(|b| format!("{b:02x}")).collect())
}

// What must be true before anything is downloaded. Without a fingerprint from GitHub the update is refused.
fn check_asset(u: &Info) -> Result<PathBuf, String> {
    if u.url.is_empty() {
        return Err(t("Upd.NoInstaller"));
    }
    if !u.url.to_ascii_lowercase().starts_with("https://github.com/") {
        return Err(t("Upd.BadAddress"));
    }
    if u.sha256.is_empty() {
        return Err(t("Upd.NoChecksum"));
    }
    let name = Path::new(&u.asset).file_name().ok_or_else(|| t("Upd.BadAnswer"))?;
    Ok(std::env::temp_dir().join("MouseBatteryTray-update").join(name))
}

// Downloads the installer into %TEMP%\MouseBatteryTray-update. The file is only written once it is verified.
pub fn download(u: &Info, progress: impl Fn(u32)) -> Result<PathBuf, String> {
    let path = check_asset(u)?;
    let r = request(&u.url, "application/octet-stream")?;
    if r.status != 200 {
        return Err(format!("HTTP {}", r.status));
    }
    let total = if r.length > 0 { r.length } else { u.size };
    let (mut data, mut buf, mut last) = (Vec::new(), vec![0u8; 81920], u32::MAX);
    if total > MAX_SIZE {
        return Err(t("Upd.TooLarge"));
    }
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        if data.len() as u64 > MAX_SIZE {
            return Err(t("Upd.TooLarge"));
        }
        if total > 0 {
            let pct = (data.len() as u64 * 100 / total).min(100) as u32;
            if pct != last {
                last = pct;
                progress(pct);
            }
        }
    }
    save_verified(&path, &data, &u.sha256)?;
    Ok(path)
}

fn save_verified(path: &Path, data: &[u8], expected: &str) -> Result<(), String> {
    if sha256(data)? != expected {
        return Err(t("Upd.BadChecksum"));
    }
    let save = || -> std::io::Result<()> {
        fs::create_dir_all(path.parent().unwrap_or(Path::new("")))?;
        let mut f = fs::File::create(path)?;
        f.write_all(data)?;
        f.sync_all()
    };
    save().map_err(|e| e.to_string())
}

// Command line given to the installer: same language as the app, and the folder of the current copy.
fn installer_arguments() -> String {
    // /UPDATE=1: the installer waits for the app to close by itself (see InitializeSetup in setup.iss).
    let args = format!("/UPDATE=1 /LANG={}", if lang::is_french() { "french" } else { "english" });
    if settings::is_portable() {
        return format!("{args} /PORTABLE=1 /DIR=\"{}\"", settings::exe_dir().display());
    }
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{APP_ID}_is1");
    match win::reg_get(HKEY_CURRENT_USER, &key, "InstallLocation") {
        Some(win::Value::Text(d)) if !d.is_empty() => format!("{args} /DIR=\"{}\"", d.trim_end_matches('\\')),
        _ => args,
    }
}

pub fn launch(installer: &Path) -> Result<(), String> {
    win::shell_open(&installer.to_string_lossy(), &installer_arguments())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        for (tag, want) in [("v1.3.0", Some((1, 3, 0))), ("1.3", Some((1, 3, 0))), ("V2.0.1-beta", Some((2, 0, 1))), ("1.2.3.4", Some((1, 2, 3))), ("latest", None), ("", None), ("7", None)] {
            assert_eq!(parse_tag(tag), want, "{tag}");
        }
        let info = |v| Info { version: v, ..Default::default() };
        assert!(is_newer(&info(Some((99, 0, 0)))));
        assert!(!is_newer(&info(None)) && !is_newer(&info(parse_tag(CURRENT))) && !is_newer(&info(Some((1, 6, 0)))));
    }

    #[test]
    fn release() {
        let json = br#"{"tag_name":"v9.8.7","html_url":"https://github.com/x","assets":[{"name":"notes.txt"},
            {"name":"MouseBatteryTray-Setup-9.8.7.exe","size":123,"browser_download_url":"https://github.com/a.exe","digest":"SHA256:ABcd"}]}"#;
        let u = parse_release(json).unwrap();
        assert_eq!((u.version, u.size, u.sha256.as_str()), (Some((9, 8, 7)), 123, "abcd"));
        assert!(check_asset(&u).unwrap().ends_with(r"MouseBatteryTray-update\MouseBatteryTray-Setup-9.8.7.exe"));
        assert!(check_asset(&Info { sha256: String::new(), ..u.clone() }).is_err());
        assert!(check_asset(&Info { url: "https://github.com.evil.example/a.exe".into(), ..u.clone() }).is_err());
        assert!(check_asset(&Info { url: "http://github.com/a.exe".into(), ..u.clone() }).is_err());
        assert_eq!(check_asset(&Info { asset: r"..\..\evil-setup.exe".into(), ..u }).unwrap().parent().unwrap().file_name().unwrap(), "MouseBatteryTray-update");
        assert!(parse_release(b"[]").is_none() && parse_release(b"<html>").is_none());
        assert!(parse_release(b"{}").unwrap().version.is_none());
    }

    #[test]
    fn checksum() {
        let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"; // SHA-256 of "abc"
        assert_eq!(sha256(b"abc").unwrap(), good);
        let path = settings::exe_dir().join("update").join("x.exe");
        assert!(save_verified(&path, b"abd", good).is_err() && !path.exists(), "a damaged file is never written");
        save_verified(&path, b"abc", good).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"abc");
    }

    #[test]
    #[ignore = "asks GitHub"]
    fn github() {
        let u = fetch_latest().unwrap();
        println!("latest release: {:?}", u.version);
        assert!(u.version.is_some() && check_asset(&u).is_ok() && u.sha256.len() == 64 && u.size > 0);
        assert!(request("https://wrong.host.invalid/x", "*/*").is_err());
    }

    #[test]
    fn arguments() {
        let a = installer_arguments();
        assert!(a.starts_with("/UPDATE=1 /LANG=") && a.contains(" /PORTABLE=1 /DIR=\""), "{a}");
    }
}
