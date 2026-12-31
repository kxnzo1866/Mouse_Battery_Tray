// Mouse detection and the Pulsar / Logitech HID++ 2.0 protocols. Only read requests are sent.
// Pulsar protocol taken from the open-source project python-pulsar-mouse-tool (andrewrabert, MIT license).

use crate::hid::{hex, is_bluetooth, parse_pid, Bus, Device, Log};
use crate::win::Time;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum State {
    #[default]
    NoDevice,
    Asleep,
    Ok,
    Error,
}

#[derive(Clone, Debug)]
pub struct Reading {
    pub state: State,
    pub key: String,        // stable identifier, e.g. "pulsar:Pulsar X2 V2 Mini"
    pub name: String,       // display name read from the device
    pub connection: String, // "USB cable", "2.4 GHz wireless receiver", "Bluetooth"
    pub percent: i32,
    pub charging: bool,
    pub full: bool, // plugged in and fully charged
    pub millivolts: i32,
    pub voltage_based: bool, // level estimated from the voltage: overestimated while charging
    pub time: Time,
}

impl Default for Reading {
    fn default() -> Reading {
        Reading {
            state: State::NoDevice,
            key: String::new(),
            name: String::new(),
            connection: String::new(),
            percent: 0,
            charging: false,
            full: false,
            millivolts: 0,
            voltage_based: false,
            time: Time::now(),
        }
    }
}

impl Reading {
    pub fn describe(&self) -> String {
        let yes = |b: bool| if b { "True" } else { "False" };
        format!(
            "{} | {:?} | {}% | charging={} | full={} | {} mV | {}{}",
            self.name, self.state, self.percent, yes(self.charging), yes(self.full), self.millivolts, self.connection,
            if self.voltage_based { " | voltage-based" } else { "" }
        )
    }
}

const CABLE: &str = "USB cable";
const RECEIVER: &str = "2.4 GHz wireless receiver";

fn starts_with_ignore_case(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

// Sends nothing: waits for a report accepted by `check`. Some(None) from check = the device refused.
fn wait_reply(dev: &mut Device, timeout_ms: u64, log: &mut Log, check: impl Fn(&[u8]) -> Option<bool>) -> Result<Option<Vec<u8>>, String> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        let left = deadline.saturating_duration_since(Instant::now()).as_millis() as u32;
        let reply = if left > 0 { dev.read(left)? } else { None };
        let Some(r) = reply else {
            log.line(|| "    <- (no reply)".into());
            return Ok(None);
        };
        log.line(|| format!("    <- {}", hex(&r)));
        match check(&r) {
            Some(true) => return Ok(Some(r)),
            Some(false) => return Ok(None),
            None => {}
        }
    }
}

// ---- Pulsar (X2 V2 Mini and mice using the same protocol) ----

const PULSAR_WIRED: u32 = 0xF507; // X2 V2 Mini plugged in over USB
const PULSAR_REPORT: u8 = 0x08;
const PULSAR_LEN: usize = 17;

fn pulsar_packet(cmd: u8) -> [u8; PULSAR_LEN] {
    let mut p = [0; PULSAR_LEN];
    p[0] = PULSAR_REPORT;
    p[1] = cmd;
    p[16] = 0x55u8.wrapping_sub(PULSAR_REPORT).wrapping_sub(cmd);
    p
}

fn pulsar_ask(dev: &mut Device, cmd: u8, log: &mut Log) -> Result<Option<Vec<u8>>, String> {
    let req = pulsar_packet(cmd);
    if !dev.write(&req, true, log) {
        return Ok(None);
    }
    log.line(|| format!("    -> {}", hex(&req)));
    wait_reply(dev, 1000, log, |r| (r[0] == PULSAR_REPORT && r[1] == cmd).then_some(true))
}

fn pulsar_name(product: &str) -> String {
    if product.is_empty() {
        "Pulsar mouse".into()
    } else if starts_with_ignore_case(product, "pulsar") {
        product.into()
    } else {
        format!("Pulsar {product}")
    }
}

// ---- Logitech (HID++ 2.0: Lightspeed, Unifying, Bolt receivers, USB cable, Bluetooth) ----

const LONG_REPORT: u8 = 0x11;
const LONG_LEN: usize = 20;
const SOFTWARE_ID: u8 = 0x0B;
const LOGITECH_TIMEOUT: u64 = 500;
const FULL_SCAN_EVERY: u32 = 10;
const DIRECT: u8 = 0xFF; // index of a device connected directly (cable, Bluetooth)

// Sends a request; None on error or timeout.
fn ask(dev: &mut Device, index: u8, feature: u8, function: u8, args: &[u8], log: &mut Log) -> Result<Option<Vec<u8>>, String> {
    let mut req = [0u8; LONG_LEN];
    req[..4].copy_from_slice(&[LONG_REPORT, index, feature, function << 4 | SOFTWARE_ID]);
    req[4..4 + args.len()].copy_from_slice(args);
    if !dev.write(&req, false, log) {
        return Ok(None);
    }
    log.line(|| format!("    -> {}", hex(&req)));
    wait_reply(dev, LOGITECH_TIMEOUT, log, |r| {
        if r[1] != index {
            return None;
        }
        let error = r[3] == feature && r[4] == req[3] && (r[2] == 0x8F || r[0] == LONG_REPORT && r[2] == 0xFF);
        if error {
            return Some(false);
        }
        (r[0] == LONG_REPORT && r[2] == feature && r[3] == req[3]).then_some(true)
    })
}

// HID++ protocol version of the device at this index (0 = no HID++ 2.0 device there).
fn ping(dev: &mut Device, index: u8, log: &mut Log) -> Result<u8, String> {
    Ok(ask(dev, index, 0, 1, &[0, 0, 0x5A], log)?.map_or(0, |r| r[4]))
}

fn feature(dev: &mut Device, index: u8, id: u16, log: &mut Log) -> Result<u8, String> {
    Ok(ask(dev, index, 0, 0, &id.to_be_bytes(), log)?.map_or(0, |r| r[4]))
}

fn level_from_flags(flags: u8) -> i32 {
    match flags {
        f if f & 8 != 0 => 100, // full
        f if f & 4 != 0 => 50,  // good
        f if f & 2 != 0 => 20,  // low
        f if f & 1 != 0 => 5,   // critical
        _ => 0,
    }
}

// Typical discharge curve of a single Li-ion cell (mV -> %), linearly interpolated.
const CURVE: [(i32, i32); 13] = [
    (4180, 100), (4070, 90), (3990, 80), (3920, 70), (3860, 60), (3810, 50), (3780, 40),
    (3750, 30), (3720, 20), (3670, 10), (3650, 5), (3580, 2), (3500, 0),
];

pub fn percent_from_voltage(mv: i32) -> i32 {
    if mv >= CURVE[0].0 {
        return 100;
    }
    for i in 1..CURVE.len() {
        let ((high_mv, high), (low_mv, low)) = (CURVE[i - 1], CURVE[i]);
        if mv >= low_mv {
            let t = (mv - low_mv) as f64 / (high_mv - low_mv) as f64;
            return (low as f64 + t * (high - low) as f64).round_ties_even() as i32;
        }
    }
    0
}

fn logitech_battery(dev: &mut Device, index: u8, log: &mut Log) -> Result<Option<Reading>, String> {
    let mut r = Reading { state: State::Ok, ..Default::default() };

    // 0x1004 Unified Battery: real state of charge.
    let f = feature(dev, index, 0x1004, log)?;
    if f != 0 {
        let cap = ask(dev, index, f, 0, &[], log)?;
        if let Some(st) = ask(dev, index, f, 1, &[], log)? {
            let soc = cap.is_none_or(|c| c[5] & 2 != 0);
            r.percent = if soc && st[4] > 0 { st[4].min(100) as i32 } else { level_from_flags(st[5]) };
            r.charging = (1..=3).contains(&st[6]);
            r.full = st[6] == 3;
            if r.full {
                r.percent = 100;
            }
            return Ok(Some(r));
        }
    }

    // 0x1000 Battery Level Status.
    let f = feature(dev, index, 0x1000, log)?;
    if f != 0 {
        if let Some(st) = ask(dev, index, f, 0, &[], log)? {
            r.percent = st[4].min(100) as i32;
            r.charging = (1..=4).contains(&st[6]);
            r.full = st[6] == 3;
            if r.full {
                r.percent = 100;
            }
            return Ok(Some(r));
        }
    }

    // 0x1001 Battery Voltage: only a voltage, the percentage is estimated from it.
    let f = feature(dev, index, 0x1001, log)?;
    if f != 0 {
        if let Some(st) = ask(dev, index, f, 0, &[], log)? {
            r.millivolts = (st[4] as i32) << 8 | st[5] as i32;
            r.charging = st[6] & 0x80 != 0;
            r.full = r.charging && st[6] & 3 == 1;
            r.percent = if r.full { 100 } else { percent_from_voltage(r.millivolts) };
            r.voltage_based = true;
            return Ok(Some(r));
        }
    }
    Ok(None)
}

// The same mouse may be seen twice (e.g. receiver + cable): keep one reading, preferably with a level.
fn add(found: &mut Vec<Reading>, r: Reading) {
    match found.iter_mut().find(|f| f.key == r.key) {
        Some(f) => {
            if f.state != State::Ok && r.state == State::Ok {
                *f = r;
            }
        }
        None => found.push(r),
    }
}

// Known mouse without a level this time: asleep, or read error.
fn add_silent(found: &mut Vec<Reading>, mouse: &Reading, state: State, log: &mut Log) {
    log.line(|| format!("    \"{}\": {}", mouse.name, if state == State::Asleep { "no answer, asleep or off" } else { "read error" }));
    add(found, Reading { state, name: mouse.name.clone(), key: mouse.key.clone(), connection: mouse.connection.clone(), ..Default::default() });
}

// Reads all the mice, and remembers what they answered since the app started.
#[derive(Default)]
pub struct Reader {
    // Pulsar mice read successfully: only those can be reported as "read error", so another device
    // of the same vendor that does not answer is not mistaken for a mouse.
    seen: HashSet<String>,
    // Logitech mice that answered: interface path (lower case) -> device index -> name and connection.
    // A sleeping mouse does not answer at all: when its receiver is still there, it is reported as asleep.
    known: HashMap<String, BTreeMap<u8, Reading>>,
    quick_scans: u32,
}

impl Reader {
    // full: also look for new mice behind the Logitech receivers (slower).
    pub fn read_all(&mut self, bus: &dyn Bus, log: &mut Log, full: bool) -> Vec<Reading> {
        let mut found = Vec::new();
        self.pulsar(bus, &mut found, log);
        self.logitech(bus, &mut found, log, full);
        let now = Time::now();
        for r in &mut found {
            r.time = now;
        }
        found
    }

    fn pulsar(&mut self, bus: &dyn Bus, found: &mut Vec<Reading>, log: &mut Log) {
        let paths = bus.paths("3554");
        log.line(|| format!("Pulsar: {} HID interface(s)", paths.len()));
        let rank = |r: &Reading| match r.state {
            State::Ok => 2,
            State::Asleep => 1,
            _ => 0,
        };
        let mut best: Option<Reading> = None;
        for path in &paths {
            let Some(r) = self.pulsar_interface(bus, path, log) else { continue };
            // If the mouse is also plugged in over USB, prefer that reading.
            let better = best.as_ref().is_none_or(|b| {
                rank(&r) > rank(b) || (r.state == State::Ok && b.state == State::Ok && parse_pid(path) == PULSAR_WIRED)
            });
            if better {
                best = Some(r);
            }
        }
        found.extend(best);
    }

    // Reading of one HID interface; None if it is not a mouse (or one that has never answered).
    fn pulsar_interface(&mut self, bus: &dyn Bus, path: &str, log: &mut Log) -> Option<Reading> {
        let mut dev = bus.open(path)?;
        if dev.caps.input as usize != PULSAR_LEN || dev.caps.output as usize != PULSAR_LEN {
            return None;
        }
        log.line(|| format!("  {path}"));
        let name = pulsar_name(&dev.product());
        let mut r = Reading {
            state: State::Error,
            key: format!("pulsar:{name}"),
            connection: if parse_pid(path) == PULSAR_WIRED { CABLE } else { RECEIVER }.into(),
            voltage_based: true,
            name,
            ..Default::default()
        };
        let failed = self.seen.contains(&r.name).then(|| r.clone());

        let result: Result<bool, String> = (|| {
            let Some(status) = pulsar_ask(&mut dev, 0x03, log)? else { return Ok(false) };
            if status[6] == 0 {
                r.state = State::Asleep; // receiver present but mouse off / asleep
                return Ok(true);
            }
            let Some(power) = pulsar_ask(&mut dev, 0x04, log)? else { return Ok(false) };
            if power[6] > 100 {
                return Ok(false);
            }
            r.state = State::Ok;
            r.percent = power[6] as i32;
            r.charging = power[7] != 0;
            r.millivolts = (power[8] as i32) << 8 | power[9] as i32;
            r.full = r.charging && r.percent >= 100;
            Ok(true)
        })();
        match result {
            Ok(true) => {
                if r.state == State::Ok {
                    self.seen.insert(r.name.clone());
                }
                Some(r)
            }
            Ok(false) => failed,
            Err(e) => {
                log.line(|| format!("    exception: {e}"));
                failed
            }
        }
    }

    // full: ask every pairing slot of the receivers. Otherwise only the slots of the known mice, as each empty
    // slot costs a timeout; a full scan is still done every FULL_SCAN_EVERY readings to find new mice.
    fn logitech(&mut self, bus: &dyn Bus, found: &mut Vec<Reading>, log: &mut Log, full: bool) {
        let paths = bus.paths("046d");
        log.line(|| format!("Logitech: {} HID interface(s)", paths.len()));
        self.quick_scans += 1;
        let full = full || self.quick_scans >= FULL_SCAN_EVERY;
        if full {
            self.quick_scans = 0;
        }
        self.known.retain(|k, _| paths.iter().any(|p| p.eq_ignore_ascii_case(k)));
        for path in &paths {
            // A failure on one interface (unplugged during the reading...) must not lose the others.
            if let Err(e) = self.logitech_interface(bus, found, path, log, full) {
                log.line(|| format!("    exception: {e}"));
                for m in self.known.get(&path.to_ascii_lowercase()).into_iter().flat_map(|m| m.values()) {
                    add_silent(found, m, State::Error, log);
                }
            }
        }
    }

    fn logitech_interface(&mut self, bus: &dyn Bus, found: &mut Vec<Reading>, path: &str, log: &mut Log, full: bool) -> Result<(), String> {
        let Some(mut dev) = bus.open(path) else { return Ok(()) };
        // HID++ long-report collection: vendor usage page (FF00 or FF43), 20-byte reports.
        let c = dev.caps;
        if c.usage_page < 0xFF00 || c.input as usize != LONG_LEN || c.output as usize != LONG_LEN {
            return Ok(());
        }
        log.line(|| format!("  {path}  usage {:04X}:{:04X}", c.usage_page, c.usage));
        let product = dev.product();
        let mice = self.known.get(&path.to_ascii_lowercase()).cloned().unwrap_or_default();
        let new = mice.is_empty();

        // Device connected directly (USB cable or Bluetooth).
        let mouse = mice.get(&DIRECT);
        if new || mouse.is_some() {
            if ping(&mut dev, DIRECT, log)? >= 2 {
                let connection = if is_bluetooth(path) { "Bluetooth" } else { CABLE };
                return self.logitech_device(found, &mut dev, path, DIRECT, mouse, connection, &product, log);
            }
            if let Some(m) = mouse {
                add_silent(found, m, State::Asleep, log);
                return Ok(());
            }
        }
        // Otherwise it is a receiver: ask the pairing slots.
        for slot in 1..=6 {
            let mouse = mice.get(&slot);
            if !new && mouse.is_none() && !full {
                continue;
            }
            if ping(&mut dev, slot, log)? >= 2 {
                self.logitech_device(found, &mut dev, path, slot, mouse, RECEIVER, "", log)?;
            } else if let Some(m) = mouse {
                add_silent(found, m, State::Asleep, log);
            }
        }
        Ok(())
    }

    // mouse: what is already known about the mouse at this index (None = first time).
    #[allow(clippy::too_many_arguments)]
    fn logitech_device(&mut self, found: &mut Vec<Reading>, dev: &mut Device, path: &str, index: u8, mouse: Option<&Reading>,
                       connection: &str, product: &str, log: &mut Log) -> Result<(), String> {
        let mut complete = false;
        let mut name = String::new();
        let mut kind = None;
        let f = feature(dev, index, 0x0005, log)?;
        if f != 0 {
            if let Some(count) = ask(dev, index, f, 0, &[], log)? {
                let len = count[4] as usize;
                let mut chars: Vec<u8> = Vec::new();
                complete = true;
                while chars.len() < len {
                    let Some(part) = ask(dev, index, f, 1, &[chars.len() as u8], log)? else {
                        complete = false;
                        break;
                    };
                    let before = chars.len();
                    chars.extend(part[4..].iter().take(len - before).take_while(|&&b| b != 0));
                    if chars.len() == before {
                        break;
                    }
                }
                name = String::from_utf8_lossy(&chars).trim().to_string();
            }
            kind = ask(dev, index, f, 2, &[], log)?.map(|t| t[4]);
        }

        let key = path.to_ascii_lowercase();
        // Device types: 3 mouse, 4 trackpad, 5 trackball. Keyboards, headsets etc. are ignored.
        if let Some(k) = kind.filter(|k| !(3..=5).contains(k)) {
            log.line(|| format!("    skipped: \"{name}\" is not a mouse (type {k})"));
            if let Some(m) = self.known.get_mut(&key) {
                m.remove(&index);
            }
            return Ok(());
        }

        let Some(mut r) = logitech_battery(dev, index, log)? else {
            match mouse {
                Some(m) => add_silent(found, m, State::Error, log),
                None => log.line(|| format!("    skipped: \"{name}\" has no readable battery")),
            }
            return Ok(());
        };
        if name.is_empty() {
            name = if product.is_empty() { "mouse".into() } else { product.into() };
        }
        r.name = if starts_with_ignore_case(&name, "Logitech") { name } else { format!("Logitech {name}") };
        // Name lost or cut by a timeout: keep the one already known, or the mouse would look like a new one.
        if let Some(m) = mouse.filter(|_| !complete) {
            r.name = m.name.clone();
        }
        r.key = format!("logitech:{}", r.name);
        r.connection = connection.into();
        self.known.entry(key).or_default().insert(index, r.clone());
        add(found, r);
        Ok(())
    }
}

// "logitech:Logitech G502" -> "Logitech G502"
pub fn name_from_key(key: &str) -> &str {
    key.split_once(':').map_or(key, |(_, n)| n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::{is_vendor, open_handle, Caps};
    use crate::win::w;
    use std::sync::{atomic::*, Arc, Mutex};
    use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*, System::Pipes::*};

    type Answer = Arc<Mutex<dyn FnMut(&[u8]) -> Option<Vec<u8>> + Send>>;

    // Fake HID device: a named pipe that answers like a mouse or a receiver, so the real reading code is used.
    struct Fake {
        path: String,
        vendor: &'static str,
        product: &'static str,
        len: usize,
        present: AtomicBool,
        broken: Arc<AtomicBool>,
    }

    fn fake(vendor: &'static str, pid: &str, id: &str, product: &'static str, len: usize, answer: Answer) -> Arc<Fake> {
        let path = format!(r"\\.\pipe\mbt{}vid_{vendor}&pid_{pid}&{id}", std::process::id());
        let broken = Arc::new(AtomicBool::new(false));
        for _ in 0..3 {
            let (path, broken, answer) = (w(&path), broken.clone(), answer.clone());
            std::thread::spawn(move || unsafe {
                loop {
                    let p = CreateNamedPipeW(path.as_ptr(), PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE, 3, 256, 256, 0, std::ptr::null());
                    assert!(p != INVALID_HANDLE_VALUE);
                    if ConnectNamedPipe(p, std::ptr::null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED {
                        let mut req = vec![0u8; len];
                        loop {
                            let (mut n, mut k) = (0, 0);
                            while n < len && ReadFile(p, req.as_mut_ptr().add(n), (len - n) as u32, &mut k, std::ptr::null_mut()) != 0 && k > 0 {
                                n += k as usize;
                            }
                            if n < len || broken.load(Ordering::SeqCst) {
                                break;
                            }
                            let reply = (answer.lock().unwrap())(&req);
                            if let Some(a) = reply {
                                WriteFile(p, a.as_ptr(), a.len() as u32, &mut k, std::ptr::null_mut());
                            }
                        }
                    }
                    CloseHandle(p);
                }
            });
        }
        Arc::new(Fake { path, vendor, product, len, present: AtomicBool::new(true), broken })
    }

    #[derive(Default)]
    struct FakeBus(Vec<Arc<Fake>>);
    impl Bus for FakeBus {
        fn paths(&self, vendor: &str) -> Vec<String> {
            self.0.iter().filter(|d| d.present.load(Ordering::SeqCst) && is_vendor(&d.path, vendor)).map(|d| d.path.clone()).collect()
        }
        fn open(&self, path: &str) -> Option<Device> {
            let d = self.0.iter().find(|d| d.path == path)?;
            assert!(is_vendor(path, d.vendor));
            // A pipe is briefly busy between two connections.
            let h = (0..200).find_map(|_| open_handle(path).or_else(|| { std::thread::sleep(Duration::from_millis(5)); None }))?;
            Some(Device::new(h, Caps { usage: 2, usage_page: 0xFF00, input: d.len as u16, output: d.len as u16 }, Some(d.product.into())))
        }
    }

    #[derive(Clone)]
    struct Logi {
        name: &'static str,
        level: u8,
        awake: bool,
        no_battery: bool,
        cut_name: bool,
        kind: u8,
    }
    fn logi(name: &'static str, level: u8, awake: bool) -> Arc<Mutex<Logi>> {
        Arc::new(Mutex::new(Logi { name, level, awake, no_battery: false, cut_name: false, kind: 3 }))
    }
    impl Logi {
        fn answer(&self, q: &[u8]) -> Option<Vec<u8>> {
            if !self.awake {
                return None;
            }
            let mut a = vec![0u8; 20];
            a[..4].copy_from_slice(&q[..4]);
            match (q[2], q[3] >> 4) {
                (0, 1) => { a[4] = 4; a[5] = 5; a[6] = q[6]; }
                (0, _) => a[4] = match (q[4] as u16) << 8 | q[5] as u16 { 5 => 3, 0x1004 => 6, _ => 0 },
                (3, 0) => a[4] = self.name.len() as u8,
                (3, 1) => {
                    if self.cut_name && q[4] > 0 {
                        return None;
                    }
                    for (i, b) in self.name.bytes().skip(q[4] as usize).take(16).enumerate() {
                        a[4 + i] = b;
                    }
                }
                (3, _) => a[4] = self.kind,
                (6, _) if self.no_battery => return None,
                (6, 0) => { a[4] = 15; a[5] = 3; }
                (6, _) => { a[4] = self.level; a[5] = 8; }
                _ => {}
            }
            Some(a)
        }
    }

    fn read(r: &mut Reader, bus: &FakeBus, full: bool) -> String {
        let list = r.read_all(bus, &mut Log::new(false), full);
        list.iter().map(|r| if r.state == State::Ok { format!("{}=Ok {}", r.name, r.percent) } else { format!("{}={:?}", r.name, r.state) })
            .collect::<Vec<_>>().join("; ")
    }

    const N: &str = "Logitech G502 LIGHTSPEED Wireless";

    #[test]
    fn logitech_mice() {
        let (m, m4) = (logi("G502 LIGHTSPEED Wireless", 72, false), logi("G PRO", 40, false));
        let (a, b) = (m.clone(), m4.clone());
        let rx = fake("046d", "c539", "rx", "USB Receiver", 20, Arc::new(Mutex::new(move |q: &[u8]| match q[1] {
            2 => a.lock().unwrap().answer(q),
            4 => b.lock().unwrap().answer(q),
            _ => None,
        })));
        let mut bus = FakeBus(vec![rx.clone()]);
        let mut r = Reader::default();
        assert_eq!(read(&mut r, &bus, true), "", "never seen, asleep: nothing invented");
        m.lock().unwrap().awake = true;
        assert_eq!(read(&mut r, &bus, true), format!("{N}=Ok 72"), "first full scan");
        let t = Instant::now();
        assert_eq!(read(&mut r, &bus, false), format!("{N}=Ok 72"), "regular reading");
        assert!(t.elapsed() < Duration::from_millis(400), "a regular reading must not wait for the empty slots");
        m.lock().unwrap().awake = false;
        assert_eq!(read(&mut r, &bus, false), format!("{N}=Asleep"));
        m.lock().unwrap().awake = true;
        assert_eq!(read(&mut r, &bus, false), format!("{N}=Ok 72"), "awake again");
        m.lock().unwrap().no_battery = true;
        assert_eq!(read(&mut r, &bus, false), format!("{N}=Error"), "battery unreadable");
        m.lock().unwrap().no_battery = false;
        m.lock().unwrap().cut_name = true;
        assert_eq!(read(&mut r, &bus, false), format!("{N}=Ok 72"), "name cut by a timeout");
        m.lock().unwrap().cut_name = false;
        m4.lock().unwrap().awake = true;
        let n = (1..=12).find(|_| read(&mut r, &bus, false) == format!("{N}=Ok 72; Logitech G PRO=Ok 40"));
        assert!(n.is_some_and(|n| n <= 10), "new mouse found by the regular readings");
        m4.lock().unwrap().awake = false;

        let cable = logi("G502 LIGHTSPEED Wireless", 90, true);
        let usb = fake("046d", "c08d", "usb", "G502", 20, Arc::new(Mutex::new(move |q: &[u8]| if q[1] == 0xFF { cable.lock().unwrap().answer(q) } else { None })));
        bus.0.push(usb.clone());
        m.lock().unwrap().awake = false;
        assert_eq!(read(&mut r, &bus, false), format!("{N}=Ok 90; Logitech G PRO=Asleep"), "asleep on receiver, live on cable");
        usb.present.store(false, Ordering::SeqCst);
        m.lock().unwrap().awake = true;
        rx.broken.store(true, Ordering::SeqCst);
        assert_eq!(read(&mut r, &bus, false), format!("{N}=Error; Logitech G PRO=Error"), "receiver fails during the reading");
        rx.broken.store(false, Ordering::SeqCst);
        rx.present.store(false, Ordering::SeqCst);
        assert_eq!(read(&mut r, &bus, false), "", "receiver unplugged");
    }

    #[test]
    fn logitech_keyboard_is_ignored() {
        let k = logi("MX Keys", 60, true);
        k.lock().unwrap().kind = 0;
        let d = fake("046d", "c08e", "kb", "Keyboard", 20, Arc::new(Mutex::new(move |q: &[u8]| if q[1] == 0xFF { k.lock().unwrap().answer(q) } else { None })));
        assert_eq!(read(&mut Reader::default(), &FakeBus(vec![d]), true), "");
    }

    #[test]
    fn pulsar_mice() {
        // 0 = answers, 1 = silent, 2 = no level, 3 = asleep
        let mode = Arc::new(AtomicU8::new(1));
        let m = mode.clone();
        let p = fake("3554", "f508", "p1", "X2 V2 Mini", 17, Arc::new(Mutex::new(move |q: &[u8]| {
            let mode = m.load(Ordering::SeqCst);
            if mode == 1 || (mode == 2 && q[1] == 4) {
                return None;
            }
            let sum: u8 = q[..16].iter().fold(0, |a, b| a.wrapping_add(*b));
            assert_eq!(q[16], 0x55u8.wrapping_sub(sum), "checksum");
            let mut a = vec![0u8; 17];
            a[0] = 8;
            a[1] = q[1];
            if q[1] == 3 { a[6] = (mode != 3) as u8 } else { a[6] = 55; a[8] = 0x0F }
            Some(a)
        })));
        let other = fake("3554", "f509", "p2", "Other", 17, Arc::new(Mutex::new(|_: &[u8]| None)));
        other.broken.store(true, Ordering::SeqCst);
        other.present.store(false, Ordering::SeqCst);
        let bus = FakeBus(vec![p, other.clone()]);
        let mut r = Reader::default();
        assert_eq!(read(&mut r, &bus, false), "", "silent device never seen: ignored");
        for (value, want) in [(0, "Ok 55"), (2, "Error"), (1, "Error"), (3, "Asleep"), (0, "Ok 55")] {
            mode.store(value, Ordering::SeqCst);
            assert_eq!(read(&mut r, &bus, false), format!("Pulsar X2 V2 Mini={want}"));
        }
        other.present.store(true, Ordering::SeqCst);
        assert_eq!(read(&mut r, &bus, false), "Pulsar X2 V2 Mini=Ok 55", "failing 2nd interface does not lose the mouse");
    }

    #[test]
    fn paths_and_voltage() {
        assert!(is_vendor(r"\\?\hid#vid_3554&pid_f508&mi_01#x", "3554"));
        assert!(is_vendor(r"\\?\HID#{00001812}_Dev_VID&02046D_PID&b023", "046d"));
        assert!(is_vendor("vid&0002046d_pid&b023", "046d"));
        assert!(!is_vendor("vid_046d1&pid_1", "046d"));
        assert!(!is_vendor("vid_1234&pid_046d", "046d"));
        assert_eq!(parse_pid("vid&02046d_pid&b023_rev"), 0xB023);
        assert_eq!(parse_pid("nothing"), 0);
        assert_eq!([4300, 4180, 4125, 3920, 3500, 3000].map(percent_from_voltage), [100, 100, 95, 70, 0, 0]);
        assert_eq!(name_from_key("logitech:Logitech G502"), "Logitech G502");
    }
}
