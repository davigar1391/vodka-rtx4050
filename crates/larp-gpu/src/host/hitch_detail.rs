//! Optional breakdown of long frames. Like HITCH_US, sample all submissions
//! between presents. Different workers can contribute to the same interval.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Totals([AtomicU64; 5]);

pub(super) fn enabled() -> Option<&'static Totals> {
    static DETAIL: OnceLock<Option<Totals>> = OnceLock::new();
    DETAIL.get_or_init(|| {
        (super::hitch_threshold_us() != 0
            && std::env::var("LARP_LOG_HITCH_DETAIL").as_deref() == Ok("1"))
            .then(Totals::default)
    }).as_ref()
}

impl Totals {
    pub(super) fn locked(&self, elapsed: Duration) {
        self.add(0, elapsed);
    }

    // Both checkpoints carry the cumulative time spent settling earlier
    // flights. Only asynchronous submissions subtract it from prep_ms.
    pub(super) fn preparation(
        &self,
        start: Instant,
        (setup, first): (Instant, Duration),
        (refresh, total): (Instant, Duration),
        ready: Instant,
        late: bool,
    ) {
        let (first, total) = if late { (first, total) } else { (Duration::ZERO, Duration::ZERO) };
        self.add(1, (setup - start).saturating_sub(first));
        self.add(2, (refresh - setup).saturating_sub(total.saturating_sub(first)));
        self.add(3, ready - refresh);
    }

    // Time on the CPU from preparation through the asynchronous queue call.
    pub(super) fn sent(&self, elapsed: Duration) {
        self.add(4, elapsed);
    }

    fn add(&self, slot: usize, elapsed: Duration) {
        self.0[slot].fetch_add(elapsed.as_nanos() as u64, Ordering::Relaxed);
    }

    pub(super) fn take(&self) -> [f64; 5] {
        self.0.each_ref().map(|v| v.swap(0, Ordering::Relaxed) as f64 / 1e6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_lock_and_queue_and_exclude_each_async_wait_once() {
        let sample = Totals::default();
        let start = Instant::now();
        let ms = Duration::from_millis;
        let setup = (start + ms(10), ms(3));
        let refresh = (start + ms(30), ms(8));
        let ready = start + ms(34);
        sample.locked(ms(5));
        sample.preparation(start, setup, refresh, ready, true);
        sample.sent(ms(6));
        assert_eq!(sample.take(), [5., 7., 15., 4., 6.]);
        assert_eq!(sample.take(), [0.; 5]);
        sample.preparation(start, setup, refresh, ready, false);
        sample.preparation(start, setup, refresh, ready, true);
        assert_eq!(sample.take(), [0., 17., 35., 8., 0.]);
    }
}
