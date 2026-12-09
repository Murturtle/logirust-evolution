//! Port of `gui.main.TickCounter`: the measured clock rate shown in the canvas corner.

use logisim_core::i18n::Strings;

const S: Strings = Strings::new("gui/gui");

/// `HistoryData`
#[derive(Clone, Debug)]
struct History {
    auto_ticking: bool,
    requested: f64,
    start_time: i64,
    processed_tick_count: i64,
}

/// `PropagateData`
#[derive(Clone, Debug)]
struct PropagateData {
    full_tick_count: i64,
    tick_time: i64,
    start_time: i64,
}

impl PropagateData {
    fn new() -> Self {
        PropagateData {
            full_tick_count: -1,
            tick_time: 0,
            start_time: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TickCounter {
    history: History,
    prop: PropagateData,
}

impl Default for TickCounter {
    fn default() -> Self {
        TickCounter {
            history: History {
                auto_ticking: false,
                requested: 1.0,
                start_time: 0,
                processed_tick_count: 0,
            },
            prop: PropagateData::new(),
        }
    }
}

/// `DecimalFormat(".000")` with HALF_UP: no leading zero for values below 1 (QUIRK kept).
fn format_digits(v: f64, digits: usize) -> String {
    let p = 10f64.powi(digits as i32);
    let r = (v * p + 0.5).floor() / p;
    let mut s = format!("{r:.digits$}");
    if digits == 0 {
        return s;
    }
    if let Some(rest) = s.strip_prefix("0.") {
        s = format!(".{rest}");
    }
    s
}

impl TickCounter {
    /// `clear(simulator)`: `ticking` is `isAutoTicking`, `freq` the tick frequency.
    pub fn clear(&mut self, ticking: bool, freq: f64) {
        self.prop = PropagateData::new();
        self.history = History {
            auto_ticking: ticking,
            requested: freq / 2.0,
            start_time: 0,
            processed_tick_count: 0,
        };
    }

    #[cfg(test)]
    /// `propagationCompleted` for a tick while auto-ticking; `nanos` is a monotonic time.
    pub fn propagate_completed(&mut self, nanos: i64) {
        let this_tick = self.prop.full_tick_count + 1;
        self.prop.tick_time = nanos;
        self.prop.full_tick_count = this_tick;
        if this_tick == 0 {
            self.prop.start_time = nanos;
        }
    }

    /// `n` ticks completed, the last one at `nanos` (the worker reports in batches).
    pub fn add_ticks(&mut self, n: i64, nanos: i64) {
        if n <= 0 {
            return;
        }
        let this_tick = self.prop.full_tick_count + n;
        if self.prop.full_tick_count < 0 {
            self.prop.start_time = nanos;
        }
        self.prop.tick_time = nanos;
        self.prop.full_tick_count = this_tick;
    }

    fn full_cycles_per_second(&mut self) -> f64 {
        let (full, tick_time, prop_start) = (
            self.prop.full_tick_count,
            self.prop.tick_time,
            self.prop.start_time,
        );
        let h = &mut self.history;
        if !h.auto_ticking || full < 1 {
            return h.requested;
        }
        if h.start_time == 0 {
            h.start_time = prop_start;
        }
        let elapsed = tick_time - h.start_time;
        if elapsed == 0 {
            return h.requested;
        }
        let tick_count = full - h.processed_tick_count;
        if tick_count < 1 {
            return h.requested;
        }
        let ticks_per_ns = tick_count as f64 / elapsed as f64;
        let ticks_per_sec = ticks_per_ns * 1_000_000_000.0;
        let cycles = ticks_per_sec / 2.0;
        let threshold = if cycles > 50.0 { cycles } else { 50.0 };
        if tick_count as f64 > threshold {
            let weight = tick_count / 2;
            h.processed_tick_count += weight;
            let ns = weight as f64 / ticks_per_ns;
            h.start_time += ns as i64;
        }
        cycles
    }

    /// `getTickRate`: "" when not auto-ticking.
    pub fn tick_rate(&mut self) -> String {
        if !self.history.auto_ticking {
            return String::new();
        }
        let c = self.full_cycles_per_second();
        let (key, div) = if 999_500.0 <= c {
            ("tickRateMHz", 1_000_000.0)
        } else if 999.5 <= c {
            ("tickRateKHz", 1000.0)
        } else {
            ("tickRateHz", 1.0)
        };
        let n = c / div;
        let digits = if n < 0.9995 {
            3
        } else if n < 9.995 {
            2
        } else if n < 99.95 {
            1
        } else {
            0
        };
        S.get(key).replace("%s", &format_digits(n, digits))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting() {
        assert_eq!(format_digits(0.5, 3), ".500");
        assert_eq!(format_digits(2.0, 2), "2.00");
        assert_eq!(format_digits(123.4, 0), "123");
    }

    #[test]
    fn measures_rate() {
        let mut t = TickCounter::default();
        t.clear(true, 2.0);
        assert_eq!(t.tick_rate(), "1.00 Hz"); // requested: 2 ticks/s = 1 cycle/s
        for i in 0..11 {
            t.propagate_completed(1_000_000_000 + i * 500_000_000); // a tick every 0.5 s
        }
        assert_eq!(t.tick_rate(), "1.00 Hz");
    }
}

#[cfg(test)]
mod stress {
    use super::*;
    #[test]
    fn many_rates() {
        for f in [1.0e3, 1.024e3, 2.0e3, 1.0e6, 2.048e6, 5.0e8] {
            let mut t = TickCounter::default();
            t.clear(true, f);
            let mut now = 1_000_000_000i64;
            for i in 0..5000 {
                now += (1.0e9 / f) as i64;
                t.propagate_completed(now);
                if i % 7 == 0 {
                    let _ = t.tick_rate();
                }
            }
        }
    }
}
