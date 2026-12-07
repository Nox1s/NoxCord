use rand::Rng;
use std::time::Duration;

/// Tracks Discord Gateway heartbeat interval, jitter, and ACK health.
#[derive(Debug, Clone)]
pub struct HeartbeatTracker {
    interval: Duration,
    awaiting_ack: bool,
}

impl HeartbeatTracker {
    pub fn new(interval_ms: u64) -> Self {
        Self {
            interval: Duration::from_millis(interval_ms.max(50)),
            awaiting_ack: false,
        }
    }

    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// Computes initial Discord heartbeat jitter: `interval * random(0.0..1.0)`.
    pub fn initial_jitter(&self) -> Duration {
        let factor: f64 = rand::thread_rng().gen_range(0.1..0.9);
        Duration::from_secs_f64(self.interval.as_secs_f64() * factor)
    }

    /// Returns false if the previous heartbeat was never acknowledged (zombie connection).
    pub fn can_send_next(&self) -> bool {
        !self.awaiting_ack
    }

    pub fn mark_sent(&mut self) {
        self.awaiting_ack = true;
    }

    pub fn mark_ack(&mut self) {
        self.awaiting_ack = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heartbeat_detects_missing_ack() {
        let mut hb = HeartbeatTracker::new(1000);
        assert!(hb.can_send_next());

        hb.mark_sent();
        assert!(!hb.can_send_next());

        hb.mark_ack();
        assert!(hb.can_send_next());
    }
}
