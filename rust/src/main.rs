// Mouse Battery Tray - battery level of a wireless mouse (Pulsar, Logitech) in the Windows notification area.
#![windows_subsystem = "windows"]
#![allow(clippy::missing_safety_doc)]

mod controls;
mod details;
mod devices;
mod draw;
mod gp;
mod hid;
mod lang;
mod logger;
mod menu;
mod preview;
mod settings;
mod settings_window;
mod theme;
mod track;
mod tray;
mod updater;
mod win;

use std::{io::Write, process::exit};
use windows_sys::Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*};

const MUTEX: &str = "MouseBatteryTray_SingleInstance"; // also used by installer\setup.iss

// Diagnostic mode: MouseBatteryTray.exe --once [file] writes a detailed reading, then exits.
fn once(file: Option<&String>) -> i32 {
    let mut log = hid::Log::new(true);
    let list = devices::Reader::default().read_all(&hid::WindowsBus, &mut log, true);
    log.line(String::new);
    log.line(|| format!("{} mouse/mice found", list.len()));
    for r in &list {
        log.line(|| format!("Result: {}", r.describe()));
    }
    let text = logger::clean(&log.take().unwrap_or_default());
    let written = match file {
        Some(f) => std::fs::write(f, format!("\u{feff}{text}")),
        None => std::io::stdout().write_all(text.as_bytes()),
    };
    if written.is_err() {
        return 2;
    }
    list.is_empty() as i32
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--once") => exit(once(args.get(1))),
        // Preview mode: --preview file.png [1.5] draws the icons and the windows into images (at another display scale).
        Some("--preview") if args.len() > 1 => {
            gp::start();
            if let Some(s) = args.get(2).and_then(|s| s.parse().ok()) {
                theme::force_scale(s);
            }
            exit(preview::run(&args[1]));
        }
        _ => {}
    }
    unsafe {
        // Single instance. The installer also looks for this mutex to know whether the app is still running.
        CreateMutexW(std::ptr::null(), 1, win::w(MUTEX).as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Already running: ask the running copy to show its settings window, then quit.
            AllowSetForegroundWindow(u32::MAX); // let the running copy bring its window to the front
            let e = OpenEventW(EVENT_MODIFY_STATE, 0, win::w(tray::SHOW_EVENT).as_ptr());
            if !e.is_null() {
                SetEvent(e);
            }
            return;
        }
    }
    gp::start();
    exit(tray::start());
}
