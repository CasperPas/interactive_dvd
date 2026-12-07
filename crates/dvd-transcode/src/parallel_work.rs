//! Runs indexed work items on a few threads, stopping everything at the
//! first failure.
//!
//! Each item gets a cancel token that fires when the caller's token fires
//! or when any item fails, so a failure stops the items still running
//! (killing their ffmpeg) instead of letting them finish. The error that is
//! returned is the first one that happened, not the cancellations it caused.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::error::{Result, TranscodeError};
use crate::job_events::CancelToken;

/// No item has failed yet.
const NONE_FAILED: usize = usize::MAX;

/// Runs `work(i, token)` for every `i` in `0..count`, `threads` at a time;
/// returns the results in index order, or the first error.
pub fn run_indexed<T: Send>(
    count: usize,
    threads: usize,
    cancel: &CancelToken,
    work: impl Fn(usize, &CancelToken) -> Result<T> + Sync,
) -> Result<Vec<T>> {
    let local = cancel.child();
    let results: Mutex<Vec<Option<Result<T>>>> = Mutex::new((0..count).map(|_| None).collect());
    let (next, first_failed) = (AtomicUsize::new(0), AtomicUsize::new(NONE_FAILED));
    let worker = || {
        loop {
            let i = next.fetch_add(1, Ordering::SeqCst);
            if i >= count || local.is_cancelled() {
                return;
            }
            let outcome = work(i, &local);
            if outcome.is_err()
                && first_failed
                    .compare_exchange(NONE_FAILED, i, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                // Recorded before the siblings see the cancel, so their
                // `Cancelled` results never count as the first failure.
                local.cancel();
            }
            if let Ok(mut all) = results.lock() {
                all[i] = Some(outcome);
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, count.max(1)) {
            scope.spawn(worker);
        }
    });
    cancel.check()?;
    let mut all = results
        .into_inner()
        .map_err(|_| TranscodeError::Settings("an encode worker panicked".into()))?;
    let failed = first_failed.into_inner();
    if let Some(Some(Err(e))) = all.get_mut(failed).map(Option::take) {
        return Err(e);
    }
    let mut done = Vec::with_capacity(count);
    for (i, r) in all.into_iter().enumerate() {
        match r {
            Some(r) => done.push(r?),
            None => {
                return Err(TranscodeError::Settings(format!(
                    "work item {i} did not run"
                )));
            }
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn first_failure_cancels_running_items_and_is_the_error_returned() {
        let started = Instant::now();
        let result = run_indexed(3, 3, &CancelToken::new(), |i, token| {
            if i == 2 {
                std::thread::sleep(Duration::from_millis(50));
                return Err(TranscodeError::Settings("item 2 broke".into()));
            }
            // A long encode: runs until cancelled (or 30 s).
            while started.elapsed() < Duration::from_secs(30) {
                token.check()?;
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(i)
        });
        assert!(
            matches!(&result, Err(TranscodeError::Settings(m)) if m == "item 2 broke"),
            "{result:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn results_come_back_in_index_order() {
        let out = run_indexed(5, 2, &CancelToken::new(), |i, _| Ok(i * 10)).unwrap();
        assert_eq!(out, vec![0, 10, 20, 30, 40]);
    }

    #[test]
    fn caller_cancel_reports_cancelled() {
        let cancel = CancelToken::new();
        cancel.cancel();
        let result = run_indexed(2, 2, &cancel, |_, t| t.check().map(|()| 1));
        assert!(matches!(result, Err(TranscodeError::Cancelled)));
    }
}
