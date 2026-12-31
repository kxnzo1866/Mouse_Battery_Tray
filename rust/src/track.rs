// What the app remembers about the mice, which one it shows, and the pace of the readings. No Windows calls here.

use crate::devices::{Reading, State};
use crate::win::Time;
use std::collections::HashMap;

const SETTLE_SECONDS: i64 = 5 * 60;
const CHARGING_SECONDS: i32 = 30;
const MAX_STRETCHED_SECONDS: i32 = 900;

#[derive(Clone, Debug)]
pub struct Track {
    pub key: String,
    pub name: String,
    pub last_ok: Option<Reading>,      // last successful reading (time, voltage)
    pub last_trusted: Option<Reading>, // last trustworthy percentage (not charging, not settling)
    pub settle_until: Time,
    was_charging: bool,
    low_alerted: bool,
}

impl Track {
    pub fn new(key: &str, name: &str) -> Track {
        Track { key: key.into(), name: name.into(), last_ok: None, last_trusted: None, settle_until: Time::NEVER, was_charging: false, low_alerted: false }
    }
}

// Just unplugged: the level of a voltage-based mouse is still overestimated.
pub fn is_settling(r: &Reading, t: Option<&Track>) -> bool {
    r.state == State::Ok && !r.charging && t.is_some_and(|t| r.time < t.settle_until)
}

#[derive(Default)]
pub struct Mice {
    pub tracks: Vec<Track>,
    pub last: Vec<Reading>,
    pub selected: String, // "" = automatic
    auto_key: String,     // mouse shown last in automatic mode
    baseline: HashMap<String, Reading>, // last readings that counted as a change
    pub stable: u32,      // consecutive readings without change
}

impl Mice {
    pub fn find(&self, key: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.key == key)
    }

    // Stores new readings. Returns the mice whose battery just became low.
    pub fn apply(&mut self, readings: Vec<Reading>, alert_on: bool, alert_level: i32) -> Vec<Reading> {
        let low = readings.iter().filter(|r| self.update(r, alert_on, alert_level)).cloned().collect();
        self.last = readings;
        low
    }

    fn update(&mut self, r: &Reading, alert_on: bool, alert_level: i32) -> bool {
        let i = self.tracks.iter().position(|t| t.key == r.key).unwrap_or_else(|| {
            self.tracks.push(Track::new(&r.key, &r.name));
            self.tracks.len() - 1
        });
        let t = &mut self.tracks[i];
        t.name = r.name.clone();
        if r.state != State::Ok {
            return false;
        }
        // While charging, voltage-based mice overestimate their level; after unplugging the value takes
        // a few minutes to settle. The percentage is not shown during these two phases.
        t.last_ok = Some(r.clone());
        if r.charging {
            t.was_charging = true;
        } else {
            if std::mem::take(&mut t.was_charging) && r.voltage_based {
                t.settle_until = r.time.plus_seconds(SETTLE_SECONDS);
            }
            if !is_settling(r, Some(t)) {
                t.last_trusted = Some(r.clone());
            }
        }
        if is_settling(r, Some(t)) {
            return false;
        }
        if r.charging || r.percent > alert_level + 5 {
            t.low_alerted = false;
        } else if r.percent <= alert_level && !t.low_alerted && alert_on {
            t.low_alerted = true;
            return true;
        }
        false
    }

    // Mouse shown by the icon: the selected one, or in automatic mode the one shown before if it is still there,
    // otherwise the first mouse that answers. A selected mouse that has not been seen since the app started does
    // not hide the others: automatic mode applies until it shows up.
    pub fn pick(&mut self) -> (Reading, Option<Track>) {
        let auto = self.selected.is_empty() || self.find(&self.selected).is_none();
        let key = if auto { self.auto_key.clone() } else { self.selected.clone() };
        let ok = |r: &&Reading| r.state == State::Ok;
        let mut pick = self.last.iter().find(|r| r.key == key && (!auto || r.state == State::Ok));
        if pick.is_none() && auto {
            pick = self.last.iter().find(ok).or(self.last.first());
        }
        if let Some(r) = pick.cloned() {
            if auto {
                self.auto_key = r.key.clone();
            }
            let t = self.find(&r.key).cloned();
            return (r, t);
        }
        // The mouse is gone: keep showing it as not detected, with its last known level.
        let t = self.find(&key).cloned();
        let mut none = Reading::default();
        if let Some(t) = &t {
            none.key = t.key.clone();
            none.name = t.name.clone();
        }
        (none, t)
    }

    // Nothing that matters changed since the baseline: same mice, same state, level within 1%.
    fn same_as_baseline(&self) -> bool {
        self.last.len() == self.baseline.len()
            && self.last.iter().all(|r| {
                self.baseline.get(&r.key).is_some_and(|b| {
                    b.state == r.state && b.charging == r.charging && b.full == r.full && (b.percent - r.percent).abs() < 2
                })
            })
    }

    pub fn count_stable(&mut self) {
        if self.same_as_baseline() {
            self.stable += 1;
        } else {
            self.stable = 0;
            self.baseline = self.last.iter().map(|r| (r.key.clone(), r.clone())).collect();
        }
    }

    // Seconds until the next regular reading.
    pub fn next_delay(&self, base: i32, adaptive: bool, alert_level: i32) -> i32 {
        let ok: Vec<&Reading> = self.last.iter().filter(|r| r.state == State::Ok).collect();
        if ok.iter().any(|r| r.charging) {
            return base.min(CHARGING_SECONDS); // follow the charge closely
        }
        let steady = !self.last.is_empty() && ok.len() == self.last.len()
            && !ok.iter().any(|r| is_settling(r, self.find(&r.key)) || r.percent <= alert_level + 5);
        if !adaptive || !steady {
            return base; // asleep, unplugged, settling, low: no stretching
        }
        let factor = match self.stable { 0..=2 => 1, 3..=5 => 2, _ => 4 };
        (base * factor).min(base.max(MAX_STRETCHED_SECONDS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(key: &str, state: State, percent: i32, charging: bool) -> Reading {
        Reading { state, key: key.into(), name: key.to_uppercase(), percent, charging, voltage_based: true, ..Default::default() }
    }

    #[test]
    fn alert_once_until_recharged() {
        let mut m = Mice::default();
        let mut low = |p, c| !m.apply(vec![r("a", State::Ok, p, c)], true, 15).is_empty();
        assert!(!low(16, false));
        assert!(low(15, false) && !low(14, false) && !low(18, false) && !low(15, false), "one alert only");
        assert!(!low(21, false) && low(15, false), "again after going above the level");
        let mut off = Mice::default();
        assert!(off.apply(vec![r("a", State::Ok, 5, false)], false, 15).is_empty());
        assert_eq!(off.apply(vec![r("a", State::Ok, 5, false)], true, 15).len(), 1);
    }

    #[test]
    fn settling_after_charge() {
        let mut m = Mice::default();
        m.apply(vec![r("a", State::Ok, 60, false)], true, 15);
        m.apply(vec![r("a", State::Ok, 95, true)], true, 15);
        m.apply(vec![r("a", State::Ok, 94, false)], true, 15);
        let (cur, t) = m.pick();
        assert!(is_settling(&cur, t.as_ref()));
        assert_eq!(t.unwrap().last_trusted.unwrap().percent, 60, "the overestimated level is not kept");
        let mut later = r("a", State::Ok, 80, false);
        later.time = Time::now().plus_seconds(301);
        m.apply(vec![later], true, 15);
        let (cur, t) = m.pick();
        assert!(!is_settling(&cur, t.as_ref()));
        assert_eq!(t.unwrap().last_trusted.unwrap().percent, 80);
        // A mouse with a real state of charge does not settle.
        let mut m = Mice::default();
        for charging in [true, false] {
            m.apply(vec![Reading { voltage_based: false, ..r("b", State::Ok, 70, charging) }], true, 15);
        }
        let (cur, t) = m.pick();
        assert!(!is_settling(&cur, t.as_ref()));
    }

    #[test]
    fn choice_of_the_mouse() {
        let mut m = Mice::default();
        assert_eq!(m.pick().0.state, State::NoDevice);
        m.apply(vec![r("a", State::Asleep, 0, false), r("b", State::Ok, 50, false)], true, 15);
        assert_eq!(m.pick().0.key, "b", "first one that answers");
        m.apply(vec![r("a", State::Ok, 40, false), r("b", State::Ok, 50, false)], true, 15);
        assert_eq!(m.pick().0.key, "b", "stays on the same mouse");
        m.selected = "a".into();
        assert_eq!(m.pick().0.key, "a");
        m.selected = "gone".into();
        assert_eq!(m.pick().0.key, "b", "chosen mouse never seen: automatic");
        m.selected = "a".into();
        m.apply(vec![r("b", State::Ok, 50, false)], true, 15);
        let (cur, t) = m.pick();
        assert_eq!((cur.state, cur.name.as_str(), t.unwrap().last_trusted.unwrap().percent), (State::NoDevice, "A", 40));
    }

    #[test]
    fn pace() {
        let mut m = Mice::default();
        let mut go = |list: Vec<Reading>| {
            m.apply(list, true, 15);
            m.count_stable();
            m.next_delay(60, true, 15)
        };
        let steady: Vec<i32> = (0..8).map(|_| go(vec![r("a", State::Ok, 70, false)])).collect();
        assert_eq!(steady, [60, 60, 60, 120, 120, 120, 240, 240]);
        assert_eq!(go(vec![r("a", State::Ok, 69, false)]), 240, "1% is not a change");
        assert_eq!(go(vec![r("a", State::Ok, 68, false)]), 60);
        assert_eq!(go(vec![r("a", State::Ok, 68, true)]), 30);
        assert_eq!(go(vec![r("a", State::Asleep, 0, false)]), 60);
        assert_eq!(go(vec![]), 60);
        for _ in 0..8 {
            assert_eq!(go(vec![r("a", State::Ok, 20, false)]), 60, "close to the alert: no stretching");
        }
        for _ in 0..8 {
            go(vec![r("b", State::Ok, 70, false)]);
        }
        assert_eq!([m.next_delay(600, true, 15), m.next_delay(600, false, 15)], [900, 600]);
    }
}
