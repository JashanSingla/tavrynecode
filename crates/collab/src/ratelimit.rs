//! Token buckets that keep a guest from flooding the host.
//!
//! Each guest gets three buckets: opens, edits and cursor moves. Edits weigh
//! more when they change more text, or when the guest is far behind the current
//! revision, so a paste costs more than a keystroke and an out-of-sync client
//! cannot drown the host in stale operations.

use std::time::Instant;

/// A token bucket with a capacity and a refill rate.
pub struct Bucket {
    capacity: f64,
    per_sec: f64,
    tokens: f64,
    last: Instant,
}

impl Bucket {
    pub fn new(capacity: u32, per_sec: u32) -> Self {
        let capacity = capacity as f64;
        Self {
            capacity,
            per_sec: per_sec as f64,
            tokens: capacity,
            last: Instant::now(),
        }
    }

    /// Refill from elapsed time, then pay `weight` tokens if possible.
    ///
    /// A weight above the capacity drains the bucket instead of being
    /// impossible to pay; otherwise an oversized message could starve a guest
    /// forever.
    pub fn take_weight(&mut self, weight: f64) -> bool {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + elapsed * self.per_sec).min(self.capacity);
        let weight = weight.min(self.capacity);
        if self.tokens >= weight {
            self.tokens -= weight;
            true
        } else {
            false
        }
    }

    /// Pay one token.
    pub fn take(&mut self) -> bool {
        self.take_weight(1.0)
    }

    /// Tokens currently available, for diagnostics and tests.
    pub fn available(&self) -> f64 {
        self.tokens
    }

    pub fn capacity(&self) -> f64 {
        self.capacity
    }

    pub fn refill_per_sec(&self) -> f64 {
        self.per_sec
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;
    use std::time::Duration;

    #[test]
    fn allows_burst_up_to_capacity() {
        let mut bucket = Bucket::new(10, 1);
        for _ in 0..10 {
            assert!(bucket.take());
        }
    }

    #[test]
    fn throttles_after_burst() {
        let mut bucket = Bucket::new(10, 1);
        for _ in 0..10 {
            assert!(bucket.take());
        }
        assert!(!bucket.take());
    }

    #[test]
    fn refills_over_time() {
        let mut bucket = Bucket::new(10, 10);
        for _ in 0..10 {
            bucket.take();
        }
        assert!(!bucket.take());
        sleep(Duration::from_millis(350));
        let mut got = 0;
        while bucket.take() {
            got += 1;
        }
        assert!(
            (2..=4).contains(&got),
            "expected ~3 refilled tokens, got {got}"
        );
    }

    #[test]
    fn never_exceeds_capacity() {
        let mut bucket = Bucket::new(3, 1);
        sleep(Duration::from_millis(300));
        for _ in 0..3 {
            assert!(bucket.take());
        }
        assert!(
            !bucket.take(),
            "idle time must not raise the bucket above its capacity"
        );
    }

    #[test]
    fn a_bulk_edit_costs_more_than_a_keystroke() {
        let mut bucket = Bucket::new(60, 60);
        for _ in 0..60 {
            assert!(bucket.take());
        }
        assert!(!bucket.take(), "keystrokes alone should exhaust the bucket");

        let mut bucket = Bucket::new(60, 60);
        let mut accepted = 0;
        while bucket.take_weight(1.0 + 2048.0 / 1024.0) {
            accepted += 1;
        }
        assert_eq!(
            accepted, 20,
            "a 2 KiB paste must cost three tokens, not one"
        );
    }

    #[test]
    fn an_oversized_message_drains_instead_of_being_unaffordable() {
        let mut bucket = Bucket::new(10, 10);
        assert!(
            bucket.take_weight(1_000_000.0),
            "a weight above capacity must still be payable"
        );
        assert!(!bucket.take(), "and it must leave the bucket empty");
    }
}
