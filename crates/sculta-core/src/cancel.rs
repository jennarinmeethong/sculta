//! Cooperative interruption of a running script: a host's cancel flag or the scene's time limit.
//!
//! [`check`] is called from long loops. It does nothing outside [`interruptible`], so code that
//! has no way to roll back is never cut short. The stop travels as an unwind that
//! `interruptible` turns into an error. WASM builds abort on panic, but they have neither a
//! clock nor a host flag, so `check` never fires there.

use std::cell::RefCell;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// What can stop the current thread's work; copy it to worker threads with [`adopt`].
#[derive(Clone, Default)]
pub struct Interrupt {
    flag: Option<Arc<AtomicBool>>,
    /// Start of the script and its limit in milliseconds.
    time_limit: Option<(Instant, u64)>,
    armed: bool,
}

thread_local! {
    static CURRENT: RefCell<Interrupt> = RefCell::default();
}

struct Stop(String);

/// Restores the previous state, also during an unwind.
struct Restore(Interrupt);

impl Drop for Restore {
    fn drop(&mut self) {
        CURRENT.with(|c| *c.borrow_mut() = std::mem::take(&mut self.0));
    }
}

/// The current thread's interrupt state.
pub fn current() -> Interrupt {
    CURRENT.with(|c| c.borrow().clone())
}

/// Run `f` with `state` installed, then restore what was there before.
pub fn adopt<T>(state: Interrupt, f: impl FnOnce() -> T) -> T {
    let _restore = Restore(CURRENT.with(|c| c.replace(state)));
    f()
}

/// Let `flag` cancel any script evaluated inside `f`.
pub fn with_flag<T>(flag: Arc<AtomicBool>, f: impl FnOnce() -> T) -> T {
    let mut state = current();
    state.flag = Some(flag);
    adopt(state, f)
}

/// Run `f` so that [`check`] may stop it. `Err` carries the reason; the caller must then discard
/// whatever `f` had changed.
pub fn interruptible<T>(
    time_limit: Option<(Instant, u64)>,
    f: impl FnOnce() -> T,
) -> Result<T, String> {
    let mut state = current();
    state.time_limit = time_limit;
    state.armed = true;
    match catch_unwind(AssertUnwindSafe(|| adopt(state, f))) {
        Ok(value) => Ok(value),
        Err(payload) => match payload.downcast::<Stop>() {
            Ok(stop) => Err(stop.0),
            Err(other) => resume_unwind(other),
        },
    }
}

/// Stop here if the running script was cancelled or ran out of time.
pub fn check() {
    let reason = CURRENT.with(|c| {
        let state = c.borrow();
        if !state.armed {
            return None;
        }
        if state
            .flag
            .as_ref()
            .is_some_and(|f| f.load(Ordering::Relaxed))
        {
            return Some("script cancelled".to_string());
        }
        let (start, limit) = state.time_limit?;
        let elapsed = start.elapsed().as_millis();
        (elapsed >= u128::from(limit))
            .then(|| format!("script exceeds time limit (max_eval_ms={limit}, observed={elapsed})"))
    });
    if let Some(reason) = reason {
        // `resume_unwind` skips the panic hook: this is a requested stop, not a bug.
        resume_unwind(Box::new(Stop(reason)));
    }
}
