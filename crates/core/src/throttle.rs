//! Per-host pacing with automatic back-off.
//!
//! Each host has a minimum interval between request starts (from `max_requests_per_second`,
//! or zero). When a host pushes back (429, 503, dropped connection):
//! * requests to it wait for `Retry-After` if the server sent one;
//! * the interval doubles (at least [`MIN_BACKOFF`], at most [`MAX_INTERVAL`]) — but at most
//!   once per current interval (min. 1 s), so a burst of simultaneous errors counts once.
//!
//! After [`RECOVER_AFTER`] successes in a row the interval halves; below [`MIN_BACKOFF`] it
//! snaps back to the configured base. So recovery is gradual but quick once the host is fine.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tokio::time::Instant;

pub const RECOVER_AFTER: u32 = 5;
pub const MIN_BACKOFF: Duration = Duration::from_millis(250);
pub const MAX_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Debug, Clone)]
struct HostState {
    interval: Duration,
    next_slot: Instant,
    blocked_until: Instant,
    ok_streak: u32,
    last_increase: Option<Instant>,
}

#[derive(Debug)]
pub struct Throttle {
    base: Duration,
    auto: bool,
    hosts: Mutex<HashMap<String, HostState>>,
}

impl Throttle {
    pub fn new(max_rps: Option<f64>, auto: bool) -> Throttle {
        let base = max_rps
            .map(|r| Duration::from_secs_f64(1.0 / r))
            .unwrap_or(Duration::ZERO);
        Throttle {
            base,
            auto,
            hosts: Mutex::new(HashMap::new()),
        }
    }

    fn with_host<R>(&self, host: &str, f: impl FnOnce(&mut HostState) -> R) -> R {
        let mut hosts = self.hosts.lock().expect("throttle lock");
        let now = Instant::now();
        let st = hosts.entry(host.to_string()).or_insert_with(|| HostState {
            interval: self.base,
            next_slot: now,
            blocked_until: now,
            ok_streak: 0,
            last_increase: None,
        });
        f(st)
    }

    /// Reserve the next request slot for `host` and return when it may start.
    pub fn reserve(&self, host: &str) -> Instant {
        self.with_host(host, |st| {
            let now = Instant::now();
            let start = now.max(st.next_slot).max(st.blocked_until);
            st.next_slot = start + st.interval;
            start
        })
    }

    /// Wait until `host` may be requested again.
    pub async fn wait_turn(&self, host: &str) {
        let at = self.reserve(host);
        tokio::time::sleep_until(at).await;
    }

    pub fn on_success(&self, host: &str) {
        let base = self.base;
        self.with_host(host, |st| {
            if st.interval <= base {
                st.ok_streak = 0;
                return;
            }
            st.ok_streak += 1;
            if st.ok_streak >= RECOVER_AFTER {
                st.interval = (st.interval / 2).max(base);
                if st.interval < MIN_BACKOFF {
                    st.interval = base;
                }
                st.ok_streak = 0;
            }
        });
    }

    /// The host pushed back. `retry_after` is the server's requested wait, already capped.
    pub fn on_pushback(&self, host: &str, retry_after: Option<Duration>) {
        let auto = self.auto;
        self.with_host(host, |st| {
            let now = Instant::now();
            if auto {
                st.ok_streak = 0;
                let cooldown = st.interval.max(Duration::from_secs(1));
                let may_increase = st.last_increase.is_none_or(|t| now - t >= cooldown);
                if may_increase {
                    st.interval = (st.interval * 2).max(MIN_BACKOFF).min(MAX_INTERVAL);
                    st.last_increase = Some(now);
                }
            }
            let wait = retry_after.unwrap_or(if auto { st.interval } else { Duration::ZERO });
            st.blocked_until = st.blocked_until.max(now + wait);
        });
    }

    /// True if any host is currently slowed down below its configured rate.
    pub fn is_throttled(&self) -> bool {
        let now = Instant::now();
        self.hosts
            .lock()
            .expect("throttle lock")
            .values()
            .any(|s| s.interval > self.base || s.blocked_until > now)
    }

    pub fn interval_for(&self, host: &str) -> Duration {
        self.with_host(host, |st| st.interval)
    }
}

/// Parse a `Retry-After` value: delay in seconds or an HTTP date.
pub fn parse_retry_after(value: &str, cap: Duration) -> Option<Duration> {
    let v = value.trim();
    let d = if let Ok(secs) = v.parse::<u64>() {
        Duration::from_secs(secs)
    } else {
        let when = httpdate::parse_http_date(v).ok()?;
        when.duration_since(std::time::SystemTime::now())
            .unwrap_or(Duration::ZERO)
    };
    Some(d.min(cap))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn backs_off_honours_retry_after_and_recovers() {
        let t = Throttle::new(None, true);
        assert_eq!(t.interval_for("h"), Duration::ZERO);
        assert!(!t.is_throttled());

        t.on_pushback("h", Some(Duration::from_secs(2)));
        assert!(t.is_throttled());
        assert_eq!(t.interval_for("h"), MIN_BACKOFF);
        // A burst of errors at the same moment counts once.
        t.on_pushback("h", None);
        t.on_pushback("h", None);
        assert_eq!(t.interval_for("h"), MIN_BACKOFF);

        let start = Instant::now();
        t.wait_turn("h").await;
        assert!(
            Instant::now() - start >= Duration::from_secs(2),
            "Retry-After honoured"
        );

        // Later pushback (after the cooldown) doubles the interval.
        t.on_pushback("h", None);
        assert_eq!(t.interval_for("h"), MIN_BACKOFF * 2);

        for _ in 0..RECOVER_AFTER {
            t.on_success("h");
        }
        assert_eq!(t.interval_for("h"), MIN_BACKOFF);
        for _ in 0..RECOVER_AFTER {
            t.on_success("h");
        }
        assert_eq!(
            t.interval_for("h"),
            Duration::ZERO,
            "recovers fully to the base rate"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn interval_is_capped() {
        let t = Throttle::new(None, true);
        for _ in 0..20 {
            t.on_pushback("h", None);
            tokio::time::advance(MAX_INTERVAL).await;
        }
        assert_eq!(t.interval_for("h"), MAX_INTERVAL);
    }

    #[tokio::test(start_paused = true)]
    async fn paces_to_max_rps_and_never_below_it() {
        let t = Throttle::new(Some(4.0), true);
        let a = t.reserve("h");
        let b = t.reserve("h");
        assert_eq!(b - a, Duration::from_millis(250));
        let other = t.reserve("other");
        assert!(other <= b, "hosts are paced independently");
        t.on_pushback("h", None);
        for _ in 0..RECOVER_AFTER * 3 {
            t.on_success("h");
        }
        assert_eq!(t.interval_for("h"), Duration::from_millis(250));
    }

    #[tokio::test(start_paused = true)]
    async fn without_auto_throttle_only_retry_after_applies() {
        let t = Throttle::new(None, false);
        t.on_pushback("h", Some(Duration::from_secs(1)));
        assert_eq!(t.interval_for("h"), Duration::ZERO);
        assert!(t.is_throttled());
    }

    #[test]
    fn parses_retry_after() {
        let cap = Duration::from_secs(600);
        assert_eq!(parse_retry_after("3", cap), Some(Duration::from_secs(3)));
        assert_eq!(parse_retry_after("99999", cap), Some(cap));
        assert_eq!(
            parse_retry_after("Wed, 21 Oct 2015 07:28:00 GMT", cap),
            Some(Duration::ZERO)
        );
        assert_eq!(parse_retry_after("soon", cap), None);
    }
}
