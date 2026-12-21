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
    /// Script line being evaluated, named in the error (`0` = unknown).
    line: usize,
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
    state.line = 0;
    match catch_unwind(AssertUnwindSafe(|| adopt(state, f))) {
        Ok(value) => Ok(value),
        Err(payload) => match payload.downcast::<Stop>() {
            Ok(stop) => Err(stop.0),
            Err(other) => resume_unwind(other),
        },
    }
}

/// Name the script line a stop from here on is reported against, and stop if one is due.
pub fn at_line(line: usize) {
    CURRENT.with(|c| c.borrow_mut().line = line);
    check();
}

/// Stop here if the running script was cancelled or ran out of time.
///
/// Compiled out of WASM builds, which have no clock and no second thread to stop a script.
#[inline]
pub fn check() {
    if cfg!(not(target_arch = "wasm32")) {
        stop_if_due();
    }
}

fn stop_if_due() {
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
            return Some((state.line, "script cancelled".to_string()));
        }
        let (start, limit) = state.time_limit?;
        let elapsed = start.elapsed().as_millis();
        (elapsed >= u128::from(limit)).then(|| {
            let reason =
                format!("script exceeds time limit (max_eval_ms={limit}, observed={elapsed})");
            (state.line, reason)
        })
    });
    if let Some((line, reason)) = reason {
        let reason = if line > 0 {
            format!("line {line}: {reason}")
        } else {
            reason
        };
        // `resume_unwind` skips the panic hook: this is a requested stop, not a bug.
        resume_unwind(Box::new(Stop(reason)));
    }
}

/// Items a loop may process between two [`check`]s; short enough that a stop is prompt, long
/// enough that the clock read does not show up in a profile.
const CHUNK: usize = 256;

/// Iterate over `items`, calling [`check`] once every 256 of them.
pub fn watch<I: IntoIterator>(items: I) -> Watch<I::IntoIter> {
    Watch {
        items: items.into_iter(),
        ticker: Ticker::new(),
    }
}

/// See [`watch`].
pub struct Watch<I> {
    items: I,
    ticker: Ticker,
}

impl<I: Iterator> Iterator for Watch<I> {
    type Item = I::Item;

    #[inline]
    fn next(&mut self) -> Option<I::Item> {
        let item = self.items.next()?;
        self.ticker.tick(1);
        Some(item)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.items.size_hint()
    }
}

/// Shorter lists sort in a few milliseconds and take the plain path.
const LONG_SORT: usize = 1 << 17;

/// Calls [`check`] every 65536 comparisons of a sort.
fn sort_ticker() -> impl FnMut() {
    let mut comparisons = 0u16;
    move || {
        comparisons = comparisons.wrapping_add(1);
        if comparisons == 0 {
            check();
        }
    }
}

/// `items.sort_unstable()` that a stop can interrupt when the list is long.
pub fn sort_unstable<T: Ord>(items: &mut [T]) {
    if cfg!(target_arch = "wasm32") || items.len() < LONG_SORT {
        return items.sort_unstable();
    }
    let mut tick = sort_ticker();
    items.sort_unstable_by(|a, b| {
        tick();
        a.cmp(b)
    });
    check();
}

/// `items.sort_by_key(key)` that a stop can interrupt when the list is long.
pub fn sort_by_key<T, K: Ord>(items: &mut [T], key: impl Fn(&T) -> K) {
    if cfg!(target_arch = "wasm32") || items.len() < LONG_SORT {
        return items.sort_by_key(key);
    }
    let mut tick = sort_ticker();
    items.sort_by(|a, b| {
        tick();
        key(a).cmp(&key(b))
    });
    check();
}

/// Calls [`check`] after every 256 units of work, for loops that are not a plain `for`.
#[derive(Default)]
pub struct Ticker {
    done: usize,
}

impl Ticker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Count `work` units, each worth up to a few microseconds.
    #[inline]
    pub fn tick(&mut self, work: usize) {
        if cfg!(target_arch = "wasm32") {
            return;
        }
        self.done += work;
        if self.done >= CHUNK {
            self.done = 0;
            check();
        }
    }
}
