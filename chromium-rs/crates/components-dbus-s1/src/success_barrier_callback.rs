// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/properties/success_barrier_callback.h` and `.cc`.

use std::cell::RefCell;
use std::rc::Rc;

type DoneCallback = Box<dyn FnOnce(bool)>;

/// The state shared by the copies of a barrier callback.
struct BarrierInfo {
    num_calls_left: usize,
    done_callback: Option<DoneCallback>,
}

impl BarrierInfo {
    /// Counts one call. Returns the done callback and the result to give it,
    /// if it has to run now. The caller runs it after the borrow of `self` ends.
    fn run(&mut self, success: bool) -> Option<(DoneCallback, bool)> {
        if self.num_calls_left == 0 {
            return None;
        }
        self.num_calls_left -= 1;
        if !success {
            return self.take_done(false);
        }
        if self.num_calls_left == 0 {
            // `success` is true here, so it does not need a check.
            return self.take_done(true);
        }
        None
    }

    fn take_done(&mut self, success: bool) -> Option<(DoneCallback, bool)> {
        self.done_callback.take().map(|done| (done, success))
    }
}

/// Returns a callback that must be called `num_calls` times with true for
/// `done_callback` to run with true. If it is called with false, `done_callback`
/// runs at once with false. Further calls after `done_callback` has run have no
/// effect.
///
/// The C++ code has `DCHECK_GT(num_calls, 0)`, which is a `debug_assert!` here.
pub fn success_barrier_callback(
    num_calls: usize,
    done_callback: impl FnOnce(bool) + 'static,
) -> impl Fn(bool) {
    debug_assert!(num_calls > 0, "a barrier needs at least one call");
    let info = Rc::new(RefCell::new(BarrierInfo {
        num_calls_left: num_calls,
        done_callback: Some(Box::new(done_callback)),
    }));
    move |success| {
        // The borrow ends with this statement, so `done` can call back into
        // the barrier.
        let pending = info.borrow_mut().run(success);
        if let Some((done, result)) = pending {
            done(result);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    // Port of `SuccessBarrierCallbackTest.RunAfterNumClosures`.
    #[test]
    fn run_after_num_closures() {
        let success = Rc::new(Cell::new(false));
        let calls = Rc::new(Cell::new(0));
        let callback = {
            let success = Rc::clone(&success);
            let calls = Rc::clone(&calls);
            success_barrier_callback(3, move |result| {
                success.set(result);
                calls.set(calls.get() + 1);
            })
        };
        callback(true);
        assert_eq!(calls.get(), 0);
        callback(true);
        assert_eq!(calls.get(), 0);
        callback(true);
        assert_eq!(calls.get(), 1);
        assert!(success.get());

        // Further calls should have no effect.
        callback(true);
        assert_eq!(calls.get(), 1);
        assert!(success.get());
        callback(false);
        assert_eq!(calls.get(), 1);
        assert!(success.get());
    }

    // Port of `SuccessBarrierCallbackTest.RunFailureOnce`.
    #[test]
    fn run_failure_once() {
        let success = Rc::new(Cell::new(false));
        let calls = Rc::new(Cell::new(0));
        let callback = {
            let success = Rc::clone(&success);
            let calls = Rc::clone(&calls);
            success_barrier_callback(3, move |result| {
                success.set(result);
                calls.set(calls.get() + 1);
            })
        };
        callback(true);
        assert_eq!(calls.get(), 0);
        callback(false);
        assert_eq!(calls.get(), 1);
        assert!(!success.get());

        // Further calls should have no effect.
        callback(true);
        assert_eq!(calls.get(), 1);
        assert!(!success.get());
        callback(false);
        assert_eq!(calls.get(), 1);
        assert!(!success.get());
    }
}
