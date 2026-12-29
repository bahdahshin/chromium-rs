// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/safe_browsing_token_fetch_tracker.{h,cc}`.
//!
//! The C++ timer posts to the current sequenced task runner. Here the tracker
//! takes the [`TaskQueue`] that it posts to. A timeout task holds a `Weak`
//! reference to the state, which plays the role of the `WeakPtr`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_signin_s1::safe_browsing_token_fetcher::Callback;

/// The delay after which a token fetch times out. The Linux and ChromeOS value.
/// (The Android value, 50 ms, is not ported.)
pub const TOKEN_FETCH_TIMEOUT_DELAY_FROM_MILLISECONDS: i64 = 1000;

/// The callback that is told about a token fetch timeout, with the request id.
pub type OnTokenFetchTimeoutCallback = Box<dyn FnOnce(i32)>;

#[derive(Default)]
struct State {
    /// The count of requests sent. This is used as an ID for requests.
    requests_sent: i32,
    /// Active callbacks, keyed by ID.
    callbacks: BTreeMap<i32, Callback>,
}

impl Drop for State {
    /// Runs the outstanding callbacks with an empty token, as the C++
    /// destructor does.
    fn drop(&mut self) {
        let callbacks = std::mem::take(&mut self.callbacks);
        for (_, callback) in callbacks {
            callback("");
        }
    }
}

/// Helper class for use by implementations of `SafeBrowsingTokenFetcher`:
/// tracks a set of outstanding access token fetches, timing out a fetch after a
/// given delay.
pub struct SafeBrowsingTokenFetchTracker {
    state: Rc<RefCell<State>>,
    task_queue: TaskQueue,
}

impl SafeBrowsingTokenFetchTracker {
    /// Creates a tracker whose timeouts are posted to `task_queue`.
    pub fn new(task_queue: TaskQueue) -> Self {
        Self {
            state: Rc::new(RefCell::new(State::default())),
            task_queue,
        }
    }

    /// Records a token fetch that was started. Returns the request id.
    ///
    /// If the access token is fetched before the timeout, the implementation
    /// calls [`on_token_fetch_complete`](Self::on_token_fetch_complete), and
    /// `on_token_fetched_callback` gets that token. If the timeout occurs, it
    /// gets an empty token, and `on_token_fetch_timeout_callback` is called with
    /// the request id so that the implementation can clean up.
    pub fn start_tracking_token_fetch(
        &self,
        on_token_fetched_callback: Callback,
        on_token_fetch_timeout_callback: OnTokenFetchTimeoutCallback,
    ) -> i32 {
        let request_id = {
            let mut state = self.state.borrow_mut();
            let request_id = state.requests_sent;
            state.requests_sent += 1;
            state
                .callbacks
                .insert(request_id, on_token_fetched_callback);
            request_id
        };
        let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
        self.task_queue.post_delayed(
            TimeDelta::from_millis(TOKEN_FETCH_TIMEOUT_DELAY_FROM_MILLISECONDS),
            move || {
                if let Some(state) = weak.upgrade() {
                    on_token_fetch_timeout(&state, request_id, on_token_fetch_timeout_callback);
                }
            },
        );
        request_id
    }

    /// Records that an access token fetch has completed.
    pub fn on_token_fetch_complete(&self, request_id: i32, access_token: &str) {
        finish(&self.state, request_id, access_token);
    }
}

fn on_token_fetch_timeout(
    state: &Rc<RefCell<State>>,
    request_id: i32,
    on_token_fetch_timeout_callback: OnTokenFetchTimeoutCallback,
) {
    // The request might have already completed, in which case there is
    // nothing to be done here.
    if !state.borrow().callbacks.contains_key(&request_id) {
        return;
    }
    finish(state, request_id, "");
    on_token_fetch_timeout_callback(request_id);
}

fn finish(state: &Rc<RefCell<State>>, request_id: i32, access_token: &str) {
    // Take the callback out of the map before running it, so that this object
    // does not run it again if it is destroyed from within the callback. The
    // borrow ends first, since the callback may use this object.
    let callback = state.borrow_mut().callbacks.remove(&request_id);
    if let Some(callback) = callback {
        callback(access_token);
    }
    // Running the callback can destroy the tracker, so nothing else is done here.
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn token_sink(target: &Rc<RefCell<String>>) -> Callback {
        let target = Rc::clone(target);
        Box::new(move |token: &str| *target.borrow_mut() = token.to_string())
    }

    #[test]
    fn success() {
        let queue = TaskQueue::default();
        let fetcher = SafeBrowsingTokenFetchTracker::new(queue);
        let access_token = Rc::new(RefCell::new(String::new()));
        let request_id =
            fetcher.start_tracking_token_fetch(token_sink(&access_token), Box::new(|_| {}));
        fetcher.on_token_fetch_complete(request_id, "token");
        assert_eq!(*access_token.borrow(), "token");
    }

    #[test]
    fn multiple_requests() {
        let queue = TaskQueue::default();
        let fetcher = SafeBrowsingTokenFetchTracker::new(queue);
        let access_token1 = Rc::new(RefCell::new(String::new()));
        let access_token2 = Rc::new(RefCell::new(String::new()));
        let request_id1 =
            fetcher.start_tracking_token_fetch(token_sink(&access_token1), Box::new(|_| {}));
        let request_id2 =
            fetcher.start_tracking_token_fetch(token_sink(&access_token2), Box::new(|_| {}));
        fetcher.on_token_fetch_complete(request_id2, "token2");
        assert_eq!(*access_token1.borrow(), "");
        assert_eq!(*access_token2.borrow(), "token2");
        fetcher.on_token_fetch_complete(request_id1, "token1");
        assert_eq!(*access_token1.borrow(), "token1");
        assert_eq!(*access_token2.borrow(), "token2");
    }

    #[test]
    fn fetcher_destruction() {
        let queue = TaskQueue::default();
        let fetcher = SafeBrowsingTokenFetchTracker::new(queue);
        let access_token1 = Rc::new(RefCell::new(String::new()));
        let access_token2 = Rc::new(RefCell::new(String::from("dummy_value")));
        let request_id1 =
            fetcher.start_tracking_token_fetch(token_sink(&access_token1), Box::new(|_| {}));
        fetcher.start_tracking_token_fetch(token_sink(&access_token2), Box::new(|_| {}));
        fetcher.on_token_fetch_complete(request_id1, "token1");
        assert_eq!(*access_token1.borrow(), "token1");
        assert_eq!(*access_token2.borrow(), "dummy_value");
        drop(fetcher);
        // The second request was outstanding when the fetcher was destroyed, so
        // it was invoked with the empty string.
        assert_eq!(*access_token1.borrow(), "token1");
        assert_eq!(*access_token2.borrow(), "");
    }

    /// Destroying the tracker from within the callback that receives the token
    /// does not crash. The callback drops the tracker handle that it holds in
    /// the slot. The completing call keeps its own handle until it returns.
    #[test]
    fn fetcher_destroyed_from_within_on_token_fetched_callback() {
        let queue = TaskQueue::default();
        let slot: Rc<RefCell<Option<Rc<SafeBrowsingTokenFetchTracker>>>> =
            Rc::new(RefCell::new(None));
        let access_token = Rc::new(RefCell::new(String::new()));
        let tracker = Rc::new(SafeBrowsingTokenFetchTracker::new(queue));
        *slot.borrow_mut() = Some(Rc::clone(&tracker));
        let target = Rc::clone(&access_token);
        let slot_in_callback = Rc::clone(&slot);
        let request_id = tracker.start_tracking_token_fetch(
            Box::new(move |token: &str| {
                *target.borrow_mut() = token.to_string();
                // Drops the slot's handle. The tracker is still alive here.
                slot_in_callback.borrow_mut().take();
            }),
            Box::new(|_| {}),
        );
        drop(tracker);
        let handle = slot.borrow().as_ref().map(Rc::clone);
        if let Some(handle) = handle {
            handle.on_token_fetch_complete(request_id, "token");
        }
        assert_eq!(*access_token.borrow(), "token");
    }

    #[test]
    fn timeout() {
        let queue = TaskQueue::default();
        let fetcher = SafeBrowsingTokenFetchTracker::new(queue.clone());
        let access_token1 = Rc::new(RefCell::new(String::from("dummy_value1")));
        let access_token2 = Rc::new(RefCell::new(String::from("dummy_value2")));
        let on_timeout1_invoked = Rc::new(Cell::new(false));
        let on_timeout2_invoked = Rc::new(Cell::new(false));
        let delay_before_second_request_from_ms = TOKEN_FETCH_TIMEOUT_DELAY_FROM_MILLISECONDS / 2;
        let timeout_flag = |flag: &Rc<Cell<bool>>| -> OnTokenFetchTimeoutCallback {
            let flag = Rc::clone(flag);
            Box::new(move |_| flag.set(true))
        };
        fetcher.start_tracking_token_fetch(
            token_sink(&access_token1),
            timeout_flag(&on_timeout1_invoked),
        );
        queue.fast_forward_by(TimeDelta::from_millis(delay_before_second_request_from_ms));
        fetcher.start_tracking_token_fetch(
            token_sink(&access_token2),
            timeout_flag(&on_timeout2_invoked),
        );
        // Fast-forward to trigger the first request's timeout, but not the second.
        let time_to_trigger_first_timeout_from_ms =
            TOKEN_FETCH_TIMEOUT_DELAY_FROM_MILLISECONDS - delay_before_second_request_from_ms;
        queue.fast_forward_by(TimeDelta::from_millis(
            time_to_trigger_first_timeout_from_ms,
        ));
        assert_eq!(*access_token1.borrow(), "");
        assert!(on_timeout1_invoked.get());
        assert_eq!(*access_token2.borrow(), "dummy_value2");
        assert!(!on_timeout2_invoked.get());
        // Fast-forward to trigger the second request's timeout.
        queue.fast_forward_by(TimeDelta::from_millis(
            TOKEN_FETCH_TIMEOUT_DELAY_FROM_MILLISECONDS - time_to_trigger_first_timeout_from_ms,
        ));
        assert_eq!(*access_token2.borrow(), "");
        assert!(on_timeout2_invoked.get());
    }
}
