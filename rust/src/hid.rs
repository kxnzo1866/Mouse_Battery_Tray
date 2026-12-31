// Low-level HID access shared by all brands: list of the interfaces, and one opened interface (Device).

use crate::win::{error_text, from_ptr, from_w, last_error, w};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
    Foundation::*,
    Storage::FileSystem::*,
    System::{Threading::*, IO::*},
};

// Text of the exchanges with the mouse (diagnostic modes only).
pub struct Log(Option<String>);

impl Log {
    pub fn new(on: bool) -> Log {
        Log(on.then(String::new))
    }
    pub fn line(&mut self, text: impl FnOnce() -> String) {
        if let Some(s) = &mut self.0 {
            s.push_str(&text());
            s.push_str("\r\n");
        }
    }
    pub fn take(self) -> Option<String> {
        self.0
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Copy, Default)]
pub struct Caps {
    pub usage: u16,
    pub usage_page: u16,
    pub input: u16,
    pub output: u16,
}

// Where the interfaces come from: Windows, or simulated mice in the tests.
pub trait Bus {
    fn paths(&self, vendor: &str) -> Vec<String>;
    fn open(&self, path: &str) -> Option<Device>;
}

pub struct WindowsBus;

// USB paths contain "vid_xxxx", Bluetooth paths "vid&0002xxxx" or "vid&02xxxx".
pub fn is_vendor(path: &str, vendor: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.match_indices("vid").any(|(i, _)| {
        let rest = &p.as_bytes()[i + 3..];
        if !matches!(rest.first(), Some(b'_' | b'&')) {
            return false;
        }
        ["", "0002", "02"].iter().any(|prefix| {
            rest[1..].strip_prefix(prefix.as_bytes())
                .and_then(|r| r.strip_prefix(vendor.as_bytes()))
                .is_some_and(|r| !r.first().is_some_and(u8::is_ascii_hexdigit))
        })
    })
}

pub fn parse_pid(path: &str) -> u32 {
    let p = path.to_ascii_lowercase();
    p.match_indices("pid")
        .find_map(|(i, _)| {
            let r = p.get(i + 3..i + 8)?;
            if !r.starts_with(['_', '&']) || !r[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            u32::from_str_radix(&r[1..], 16).ok()
        })
        .unwrap_or(0)
}

pub fn is_bluetooth(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.contains("{00001124-0000-1000-8000-00805f9b34fb}") || p.contains("{00001812-0000-1000-8000-00805f9b34fb}")
}

impl Bus for WindowsBus {
    fn paths(&self, vendor: &str) -> Vec<String> {
        let mut list = Vec::new();
        unsafe {
            let mut guid = std::mem::zeroed();
            HidD_GetHidGuid(&mut guid);
            let set = SetupDiGetClassDevsW(&guid, null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
            if set == INVALID_HANDLE_VALUE as HDEVINFO {
                return list;
            }
            for i in 0.. {
                let mut d: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
                d.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
                if SetupDiEnumDeviceInterfaces(set, null(), &guid, i, &mut d) == 0 {
                    break;
                }
                let mut size = 0;
                SetupDiGetDeviceInterfaceDetailW(set, &d, null_mut(), 0, &mut size, null_mut());
                if size == 0 {
                    continue;
                }
                // Buffer of u64: aligned for the structure, and zero-terminated in any case.
                let mut buf = vec![0u64; size as usize / 8 + 2];
                let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                if SetupDiGetDeviceInterfaceDetailW(set, &d, detail, size, &mut size, null_mut()) != 0 {
                    let path = from_ptr(std::ptr::addr_of!((*detail).DevicePath) as *const u16);
                    if is_vendor(&path, vendor) {
                        list.push(path);
                    }
                }
            }
            SetupDiDestroyDeviceInfoList(set);
        }
        list
    }

    fn open(&self, path: &str) -> Option<Device> {
        let h = open_handle(path)?;
        let mut caps = Caps::default();
        unsafe {
            let mut data = std::mem::zeroed();
            if HidD_GetPreparsedData(h, &mut data) == 0 {
                CloseHandle(h);
                return None;
            }
            let mut c: HIDP_CAPS = std::mem::zeroed();
            HidP_GetCaps(data, &mut c);
            HidD_FreePreparsedData(data);
            caps.usage = c.Usage;
            caps.usage_page = c.UsagePage;
            caps.input = c.InputReportByteLength;
            caps.output = c.OutputReportByteLength;
        }
        Some(Device::new(h, caps, None))
    }
}

pub fn open_handle(path: &str) -> Option<HANDLE> {
    let h = unsafe {
        CreateFileW(w(path).as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, null_mut())
    };
    (h != INVALID_HANDLE_VALUE).then_some(h)
}

// One opened HID interface. A read that timed out stays pending and is reused by the next read,
// so a late reply is never lost and never mixed up with a later request.
pub struct Device {
    handle: HANDLE,
    pub caps: Caps,
    name: Option<String>,
    // Both must stay at the same address while a read is pending.
    overlapped: Box<OVERLAPPED>,
    buf: Box<[u8]>,
    pending: bool,
}

const WRITE_TIMEOUT: u32 = 5000;

impl Device {
    // name: known product name (tests), otherwise it is read from the device.
    pub fn new(handle: HANDLE, caps: Caps, name: Option<String>) -> Device {
        let mut overlapped: Box<OVERLAPPED> = Box::new(unsafe { std::mem::zeroed() });
        overlapped.hEvent = unsafe { CreateEventW(null(), 1, 0, null()) };
        Device { handle, caps, name, overlapped, buf: vec![0; caps.input.max(1) as usize].into_boxed_slice(), pending: false }
    }

    pub fn product(&self) -> String {
        if let Some(n) = &self.name {
            return n.clone();
        }
        let mut b = [0u16; 128];
        if unsafe { HidD_GetProductString(self.handle, b.as_mut_ptr() as _, 254) } != 0 {
            return from_w(&b).trim().to_string();
        }
        String::new()
    }

    fn control(&self, data: &[u8]) -> bool {
        unsafe { HidD_SetOutputReport(self.handle, data.as_ptr() as _, data.len() as u32) != 0 }
    }

    fn output(&self, data: &[u8]) -> Result<(), String> {
        unsafe {
            let mut o: OVERLAPPED = std::mem::zeroed();
            o.hEvent = CreateEventW(null(), 1, 0, null());
            let mut n = 0;
            let mut ok = WriteFile(self.handle, data.as_ptr(), data.len() as u32, null_mut(), &mut o) != 0;
            let mut error = if ok { 0 } else { last_error() };
            if ok || error == ERROR_IO_PENDING {
                if WaitForSingleObject(o.hEvent, WRITE_TIMEOUT) != WAIT_OBJECT_0 {
                    CancelIoEx(self.handle, &o);
                }
                // Always waits for the end of the operation: Windows uses `o` and `data` until then.
                ok = GetOverlappedResult(self.handle, &o, &mut n, 1) != 0;
                error = if ok { 0 } else { last_error() };
            }
            CloseHandle(o.hEvent);
            if ok { Ok(()) } else { Err(error_text(error)) }
        }
    }

    // control_first: send through a SET_REPORT control transfer first (Pulsar), otherwise a normal write first (Logitech).
    pub fn write(&self, data: &[u8], control_first: bool, log: &mut Log) -> bool {
        if control_first && self.control(data) {
            return true;
        }
        match self.output(data) {
            Ok(()) => true,
            Err(e) => {
                if !control_first && self.control(data) {
                    return true;
                }
                log.line(|| format!("    send failed ({e})"));
                false
            }
        }
    }

    // None = no answer in time. Err = the device is gone, which is not the same.
    pub fn read(&mut self, timeout_ms: u32) -> Result<Option<Vec<u8>>, String> {
        unsafe {
            let event = self.overlapped.hEvent;
            if !self.pending {
                self.buf.fill(0);
                *self.overlapped = std::mem::zeroed();
                self.overlapped.hEvent = event;
                if ReadFile(self.handle, self.buf.as_mut_ptr(), self.buf.len() as u32, null_mut(), &mut *self.overlapped) == 0 {
                    let e = last_error();
                    if e != ERROR_IO_PENDING {
                        return Err(error_text(e));
                    }
                }
                self.pending = true;
            }
            if WaitForSingleObject(event, timeout_ms) != WAIT_OBJECT_0 {
                return Ok(None);
            }
            self.pending = false;
            let mut n = 0;
            if GetOverlappedResult(self.handle, &*self.overlapped, &mut n, 0) == 0 {
                return Err(error_text(last_error()));
            }
            if n == 0 {
                return Err("the device closed the connection".into());
            }
            Ok(Some(self.buf.to_vec()))
        }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            if self.pending {
                let mut n = 0;
                CancelIoEx(self.handle, &*self.overlapped);
                GetOverlappedResult(self.handle, &*self.overlapped, &mut n, 1);
            }
            CloseHandle(self.handle);
            CloseHandle(self.overlapped.hEvent);
        }
    }
}
