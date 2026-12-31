# Mouse Battery Tray

*Formerly "Pulsar Battery Tray". Installing this version automatically removes the old one.*

Shows the battery level of a wireless **Pulsar** or **Logitech** mouse in the Windows notification area (next to the clock), with a details window on click.

> **Unofficial** project, not affiliated with Pulsar Gaming Gears or Logitech. "Pulsar" and "Logitech" are trademarks of their owners.

![Tray icons and details window](docs/screenshot.png)

## Features

- **Battery-shaped icon** that fills according to the level: green, then orange, then red (thresholds adjustable in the settings, 50% and 20% by default). It turns blue with a lightning bolt while charging.
- **Percentage on the icon** (optional): the level is drawn as digits in the icon, with a thin colored bar below, so there is no need to hover it. Digits turn red below the yellow threshold.
- **Left click**: details window (mouse name, percentage, status, voltage, connection type, time of the last reading). The gear in its top-right corner opens the settings.
- **Right click**: battery and name of the displayed mouse, show details, refresh, mouse to display, settings, start with Windows, low battery alert, percentage on the icon, exit.
- **Several mice**: the icon shows the first mouse that answers; when more than one is detected, pick the one to display from the right-click menu or the settings. The low battery alert works for every detected mouse.
- **English and French**, **light, dark or system theme** (see [Settings](#settings)).
- **Six visual styles**: Classic, Fluent Design (Windows 11), Liquid Glass, Material You, Metro (Windows 8) and Aero (Windows 7), with real Acrylic blur and Mica on Windows 11 (see [Visual styles](#visual-styles)).
- A single light `.exe` (under 1 MB), nothing else to install on 64-bit Windows 10 and 11.

## Settings

Open them with the gear of the details window, or with **Settings…** in the right-click menu. It is a normal window with its own taskbar button and three tabs, **General**, **Styles** and **About** (Ctrl+Tab switches between them; the pages scroll when the screen is too small). The options are grouped in cards, and the bottom of the window always shows the version with a link to check for updates. Closing it does not stop the app. Every change applies at once:

| Setting | Tab | Choices |
| --- | --- | --- |
| Language | General | Français / English. On first launch the app uses the language chosen in the installer, otherwise the Windows language (English by default). |
| Theme | Styles | System (follows Windows), Light, Dark. Applies to the details window, the settings window (title bar included) and the right-click menu. |
| Visual style | Styles | Classic (default), Fluent Design, Liquid Glass, Material You, Metro, Aero. Each card shows a live preview. |
| Transparency effects (Mica, Acrylic) | Styles | On by default. Off: the glass styles use an opaque background. |
| Start with Windows | General | On / off |
| Low battery alert | General | On / off, and the threshold (5% to 50%, 15% by default) |
| Show the percentage on the tray icon | General | Off by default. The battery drawing is kept while charging and when no level is known. |
| Green icon from / Yellow icon from | General | Levels where the icon turns green (50% by default) and yellow (20% by default); red below. Yellow always stays at least 5 points under green. |
| Mouse to display | General | Automatic, or one of the detected mice (when several are detected). If the chosen mouse has not been seen since the app started, another detected mouse is shown until it appears. |
| Read the mouse every | General | 30 s, 1, 2, 5 or 10 min (1 min by default) |
| Read less often while the level does not change | General | On by default (see [When the mouse is read](#when-the-mouse-is-read)) |
| Write a diagnostic log | General | Off by default (see [Reporting a problem](#reporting-a-problem)) |

The **General** tab starts with the displayed mouse: level, status, last and next reading, and a **Refresh** button. The window also has an **About** tab (updates, version, GitHub page, license, and why the level is off while charging).

### Visual styles

The style applies to the details window, the settings window (cards, switches, lists, buttons, tabs, title bar) and the right-click menu, in light and dark mode.

| Style | Look |
| --- | --- |
| Classic | The original look. |
| Fluent Design | Windows 11: Segoe UI Variable, rounded corners and controls, Acrylic details window, Mica title bar on the settings window (Windows 11 22H2+). Accent from the Windows accent colour. |
| Liquid Glass | Very clear Acrylic glass with a top highlight, a bright rim and capsule buttons. Real refraction is not possible here, so this is an approximation. |
| Material You | Every colour is a tone of the Windows accent colour; pill-shaped filled buttons, rows on a raised card with a soft shadow. |
| Metro | Flat, square corners, a coloured tile band and title bar, large thin type. |
| Aero | Bluish Acrylic glass with a diagonal reflection, glossy buttons and level bar, blue title bar. |

Acrylic needs Windows 10 1803 or later and the Windows transparency effects turned on; otherwise (or with **Transparency effects** off) the glass styles fall back to an opaque background. Title bar colours and corners need Windows 11.

### When the mouse is read

- At the interval chosen in the settings.
- **Every 30 s while charging**, to follow the charge.
- **Less often while nothing changes** (option on by default): after 3 identical readings the interval doubles, after 6 it is multiplied by 4, up to 15 min. It goes back to normal as soon as the level moves by 2% or more, the mouse is plugged in or out, falls asleep, or gets close to the low battery threshold.
- **Asleep, not lost**: a mouse that stops answering while its receiver is still plugged in is shown as asleep (Logitech mice: once they have answered since the app started). If it answers but its level cannot be read, "Read error" is shown.
- **Logitech receivers**: regular readings only ask the mice already found; the other pairing slots are checked every 10 readings, after an event and with **Refresh**.
- **Right away after an event**, without waiting: the PC wakes up from sleep, the session is unlocked, or a Pulsar / Logitech receiver, cable or Bluetooth mouse is connected or disconnected.

The settings window shows the time of the last reading and of the next one.

Only one copy of the app runs at a time: launching it again opens the settings window of the running copy.

### Updates

The **Updates** section of the **About** tab shows the current version. **Check for updates** reads the latest release published on this GitHub page (pre-releases are ignored). When a newer version exists, **Install** downloads its installer, checks its SHA-256 fingerprint published by GitHub, closes the app and opens the installer in the app's language. A portable copy is updated in its own folder, a standard installation in its installation folder. If GitHub gives no fingerprint for the file, the update is refused. Nothing is downloaded or installed without a click and a confirmation. "Start with Windows" keeps its current setting.

For this to work, each release must have the installer (`MouseBatteryTray-Setup-x.y.z.exe`) attached and a tag like `v1.3.0`.

The right-click menu and the settings window stay in sync. Settings are stored in `HKCU\Software\MouseBatteryTray` (standard installation) or in `portable.ini` next to the exe (portable version). In portable mode nothing is written to the registry: "Start with Windows" then uses a shortcut in your Startup folder.

## Installation

1. Download `MouseBatteryTray-Setup-x.y.z.exe` from the [Releases](../../releases/latest) page.
2. Run it and choose the installation type:
   - **Standard**: Start menu shortcut, uninstaller, and a "Start with Windows" option.
   - **Portable**: plain copy to the folder of your choice. Settings are kept in a `portable.ini` file next to the exe and nothing is written to the registry.
3. The icon appears next to the clock. If it is hidden behind the `^` arrow, drag it onto the taskbar.

The installer does not require administrator rights. It is available in English and French, and the app starts in the language you picked in the installer.

### "Windows protected your PC" warning

The installer is not code-signed (certificates cost money), so Windows SmartScreen may show this warning. Click **More info**, then **Run anyway**. The full source code is in this repository if you prefer to review it or build it yourself.

## Compatibility

| Hardware | Status |
| --- | --- |
| Pulsar X2 V2 Mini, plugged in over USB | Tested |
| Pulsar X2 V2 Mini, 2.4 GHz wireless receiver | Tested |
| Other Pulsar mice | Not tested |
| Logitech G502 Wireless | Tested (reported working by a user) |
| Other Logitech wireless mice (HID++ 2.0: Lightspeed, Unifying, Bolt, USB cable) | Experimental, not tested |
| Logitech mice over Bluetooth | Experimental, not tested |
| Older Logitech mice (HID++ 1.0) | Not supported |

- **Pulsar**: the app looks for Pulsar devices (USB vendor ID `3554`). Other models using the same protocol may work.
- **Logitech**: the app uses Logitech's HID++ 2.0 protocol and reads the mouse name and battery from the device itself (battery features `0x1004`, `0x1000` or `0x1001`). Keyboards, headsets and other non-mouse devices are ignored. It has been confirmed working on a Logitech G502 Wireless; other HID++ 2.0 mice should work the same way but have not been tested.

Feedback is welcome in the *Issues*, ideally with the output of the diagnostic mode (see below).

The app is independent from Pulsar Fusion, Logitech G HUB and Logi Options+: it talks to the mouse directly and only sends read requests. It never changes the mouse settings, and it can run alongside those apps.

## Why does the level jump to ~95% as soon as the mouse is plugged in?

This comes from the mouse, not from this app. Some mice (all Pulsar mice supported here, and Logitech mice that only report a voltage) estimate their battery from the voltage: when plugged in, the voltage rises and the reported level is overestimated. Once unplugged, it settles back to the real value within a few minutes. Logitech mice that report a real state of charge are not affected, and their percentage stays visible while charging.

To avoid showing a misleading number, the app:

- hides the percentage while charging (the reported level stays visible, prefixed with "≈");
- waits 5 minutes after unplugging before showing it again;
- shows "Charged" when the plugged-in mouse reports 100%.

## Reporting a problem

Attach the output of the diagnostic mode to your report. In PowerShell, from the app folder:

```powershell
.\MouseBatteryTray.exe --once diag.txt
```

The `diag.txt` file lists the detected interfaces and the exchanges with the mouse. It contains no personal information (your Windows user folder and Bluetooth addresses are masked).

For a problem that comes and goes, turn on **Write a diagnostic log** in the settings instead: every reading is then recorded with the same details, along with the app events (wake from sleep, device plugged in or out, time of the next reading). **Open the folder** shows the log files:

- standard installation: `%LOCALAPPDATA%\MouseBatteryTray\logs`
- portable version: `logs` folder next to the exe

The log is limited to 3 files of 1 MB (`MouseBatteryTray.log`, `.1.log`, `.2.log`); the oldest is deleted automatically. Your Windows user folder and Bluetooth addresses are masked in it. Uninstalling the app deletes the logs.

## Building from source

Since version 1.7.0 the published app is written in Rust (`rust/` folder). Install [Rust](https://rustup.rs) and run (result in `dist\rust\`):

```powershell
.\build.ps1 -Rust
```

To also build the installer (into `dist\`), install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run:

```powershell
.\build.ps1 -Rust -Setup
```

To sign the exe and the installer (Authenticode, so Windows SmartScreen shows a verified publisher instead of "Unknown publisher"), install a code-signing certificate in `Cert:\CurrentUser\My`, install the Windows SDK (for `signtool.exe`), then set its thumbprint before building:

```powershell
$env:MBT_SIGN_CERT = "<certificate SHA-1 thumbprint>"
.\build.ps1 -Rust -Setup
```

The tests run with `cargo test` in `rust/`. `cargo test live -- --ignored` also uses the whole app like a person would, and shows its windows for a few seconds.

The original C# version, with the same features and settings, is kept in `src/`. `.\build.ps1` builds it with the compiler that ships with Windows, nothing to install.

| File | Purpose |
| --- | --- |
| `src/MouseBatteryTray.cs` | Mouse detection, Pulsar and Logitech HID++ protocols |
| `src/TrayContext.cs` | Notification area icon, right-click menu, readings |
| `src/DetailsForm.cs` | Details window |
| `src/SettingsForm.cs` | Settings window |
| `src/Settings.cs` | Settings storage (registry or `portable.ini`) |
| `src/Updater.cs` | Update check and download from GitHub Releases |
| `src/DeviceWatcher.cs` | Device plugged in / out notifications, reading pace |
| `src/Logger.cs` | Optional diagnostic log with size rotation |
| `src/Lang.cs` | All the texts, in English and French |
| `src/Theme.cs` | Light / dark theme, title bar, right-click menu drawing |
| `src/Styles.cs` | Visual styles (colours, fonts, shapes), Acrylic / DWM calls, styled buttons, tabs and style cards |
| `src/Controls.cs` | Controls drawn in the current style: switches, lists, number boxes, cards |
| `src/Ui.cs` | Tray icon, gear and sample wallpaper drawing |
| `src/Program.cs` | Entry point, diagnostic and preview modes |
| `rust/` | The published app, written in Rust |
| `build.ps1` | Builds the exe and the installer |
| `installer/setup.iss` | Installer script |
| `tools/make-icon.ps1` | Generates `app.ico` |

## Credits

The Pulsar communication protocol comes from Andrew Rabert's reverse-engineering work in [python-pulsar-mouse-tool](https://github.com/andrewrabert/python-pulsar-mouse-tool) (MIT license). Logitech support follows the public documentation of the HID++ 2.0 protocol.

## License

[MIT](LICENSE)
