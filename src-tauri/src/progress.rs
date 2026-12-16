use std::time::{Duration, Instant};

/// One parsed progress snapshot from `ffmpeg -progress pipe:1`.
#[derive(Debug, Clone, Copy)]
pub struct ProgressTick {
    pub percent: Option<f32>,
    pub eta_secs: Option<u64>,
    pub fps: Option<f32>,
    pub kbps: Option<u64>,
    pub finished: bool,
}

/// Incrementally parses ffmpeg's key=value progress stream.
/// Emits a tick at most every 250ms (and always on `progress=end`).
pub struct ProgressParser {
    total_secs: Option<f64>,
    out_secs: Option<f64>,
    fps: Option<f32>,
    kbps: Option<u64>,
    speed: Option<f32>,
    last_emit: Instant,
}

impl ProgressParser {
    pub fn new(total_secs: Option<f64>) -> Self {
        Self {
            total_secs,
            out_secs: None,
            fps: None,
            kbps: None,
            speed: None,
            // Emit the very first tick immediately.
            last_emit: Instant::now() - Duration::from_millis(500),
        }
    }

    fn should_emit(&self) -> bool {
        self.last_emit.elapsed() >= Duration::from_millis(250)
    }

    /// Feed one line; returns `Some(tick)` when it is time to update the UI.
    pub fn feed(&mut self, line: &str) -> Option<ProgressTick> {
        let (key, value) = line.split_once('=')?;
        let value = value.trim();
        match key.trim() {
            // Despite the name, `out_time_ms` is reported in microseconds.
            "out_time_us" | "out_time_ms" => {
                if let Ok(micros) = value.parse::<f64>() {
                    self.out_secs = Some(micros / 1_000_000.0);
                }
            }
            "out_time" => {
                self.out_secs = parse_clock(value);
            }
            "fps" => {
                if let Ok(v) = value.parse::<f32>() {
                    if v.is_finite() && v > 0.0 {
                        self.fps = Some(v);
                    }
                }
            }
            "bitrate" => {
                self.kbps = parse_bitrate_kbps(value);
            }
            "speed" => {
                if let Ok(v) = value.trim_end_matches('x').parse::<f32>() {
                    if v.is_finite() && v > 0.0 {
                        self.speed = Some(v);
                    }
                }
            }
            "progress" => {
                let tick = self.build_tick(value == "end");
                self.last_emit = Instant::now();
                return Some(tick);
            }
            _ => {}
        }

        if self.should_emit() {
            self.last_emit = Instant::now();
            Some(self.build_tick(false))
        } else {
            None
        }
    }

    fn build_tick(&self, finished: bool) -> ProgressTick {
        let (percent, eta_secs) = match (self.total_secs, self.out_secs) {
            (Some(total), Some(done)) if total > 0.0 => {
                // Cap at 99 until the process really exits with code 0.
                let pct = ((done / total) * 100.0).clamp(0.0, 99.0) as f32;
                let eta = if finished {
                    Some(0)
                } else {
                    self.speed
                        .filter(|s| *s > 0.05)
                        .map(|s| ((total - done).max(0.0) / s as f64) as u64)
                };
                (Some(pct), eta)
            }
            _ => (None, None),
        };
        ProgressTick {
            percent,
            eta_secs,
            fps: self.fps,
            kbps: self.kbps,
            finished,
        }
    }
}

fn parse_clock(value: &str) -> Option<f64> {
    if value == "N/A" {
        return None;
    }
    let mut parts = value.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let s: f64 = parts.next().unwrap_or("0").parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

fn parse_bitrate_kbps(value: &str) -> Option<u64> {
    if value == "N/A" {
        return None;
    }
    let num = value.split("kbits").next()?;
    num.trim().parse::<f64>().ok().map(|v| v as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Backdate the throttle window so the next data line emits immediately.
    fn unthrottle(parser: &mut ProgressParser) {
        parser.last_emit = Instant::now() - Duration::from_millis(500);
    }

    #[test]
    fn percent_and_eta_from_out_time_us() {
        // ffmpeg reports microseconds in out_time_ms/out_time_us.
        let mut parser = ProgressParser::new(Some(100.0));
        // A fresh parser emits once immediately; consume that initial tick so
        // data lines inside the throttle window stay silent.
        assert!(parser.feed("warmup=1").is_some());
        assert!(parser.feed("out_time_us=50000000").is_none());
        let tick = parser.feed("progress=continue").unwrap();
        assert!((tick.percent.unwrap() - 50.0).abs() < 0.01);
        assert!(tick.eta_secs.is_none(), "no speed yet → no eta");
        assert!(!tick.finished);
    }

    #[test]
    fn eta_uses_speed() {
        let mut parser = ProgressParser::new(Some(100.0));
        assert!(parser.feed("warmup=1").is_some());
        assert!(parser.feed("out_time_us=25000000").is_none());
        assert!(parser.feed("speed=2.0x").is_none());
        let tick = parser.feed("progress=continue").unwrap();
        assert_eq!(tick.eta_secs, Some(37)); // (100-25)/2 = 37.5 → 37
    }

    #[test]
    fn clock_string_and_fps_and_bitrate_parse() {
        let mut parser = ProgressParser::new(Some(60.0));
        assert!(parser.feed("warmup=1").is_some());
        assert!(parser.feed("out_time=00:00:30.000000").is_none());
        assert!(parser.feed("fps=24.5").is_none());
        assert!(parser.feed("bitrate=1234.5kbits/s").is_none());
        let tick = parser.feed("progress=continue").unwrap();
        assert!((tick.percent.unwrap() - 50.0).abs() < 0.01);
        assert_eq!(tick.fps, Some(24.5));
        assert_eq!(tick.kbps, Some(1234));
    }

    #[test]
    fn progress_end_reports_finished_and_eta_zero() {
        let mut parser = ProgressParser::new(Some(60.0));
        parser.feed("warmup=1");
        parser.feed("out_time_us=60000000");
        let tick = parser.feed("progress=end").unwrap();
        assert!(tick.finished);
        assert_eq!(tick.eta_secs, Some(0));
    }

    #[test]
    fn percent_is_capped_at_99_until_exit() {
        let mut parser = ProgressParser::new(Some(10.0));
        parser.feed("warmup=1");
        parser.feed("out_time_us=99999999");
        let tick = parser.feed("progress=continue").unwrap();
        assert_eq!(tick.percent, Some(99.0));
    }

    #[test]
    fn na_values_and_garbage_are_tolerated() {
        let mut parser = ProgressParser::new(None);
        // Consume the constructor's initial emit, then check the garbage lines.
        assert!(parser.feed("warmup=1").is_some());
        assert!(parser.feed("out_time=N/A").is_none());
        assert!(parser.feed("bitrate=N/A").is_none());
        assert!(parser.feed("speed=NA").is_none());
        assert!(parser.feed("fps=0").is_none()); // non-positive fps ignored
        assert!(parser.feed("not-a-pair").is_none());
        // No total duration → percent/eta stay None, no panic.
        let tick = parser.feed("progress=continue").unwrap();
        assert!(tick.percent.is_none());
        assert!(tick.eta_secs.is_none());
    }

    #[test]
    fn throttle_limits_emit_rate() {
        let mut parser = ProgressParser::new(Some(60.0));
        // The constructor back-dates last_emit → the very first feed emits.
        assert!(parser.feed("out_time_us=1000000").is_some());
        // Follow-up data inside the 250ms window must not emit again.
        assert!(parser.feed("out_time_us=2000000").is_none());
        unthrottle(&mut parser);
        assert!(parser.feed("out_time_us=3000000").is_some());
    }

    #[test]
    fn parse_clock_handles_hours_and_na() {
        assert!((parse_clock("01:02:03").unwrap() - 3723.0).abs() < 0.001);
        assert!((parse_clock("00:00:10.5").unwrap() - 10.5).abs() < 0.001);
        assert!(parse_clock("N/A").is_none());
        assert!(parse_clock("bad").is_none());
    }

    #[test]
    fn parse_bitrate_variants() {
        assert_eq!(parse_bitrate_kbps("8192kbits/s"), Some(8192));
        assert_eq!(parse_bitrate_kbps("  512 kbits/s"), Some(512));
        assert_eq!(parse_bitrate_kbps("N/A"), None);
        assert_eq!(parse_bitrate_kbps("junk"), None);
    }
}
