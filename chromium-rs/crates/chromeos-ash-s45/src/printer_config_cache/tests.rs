// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `printer_config_cache_unittest.cc`.
//!
//! The network is a [`FakeDownloader`]: a URL gets a response that the test
//! sets, and each answer is a task of the queue, as a network reply is. Time is
//! a [`TestClock`] for the tests that move the clock by hand, and the queue's own
//! time for the tests of the idle eviction.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{TestClock, TimeDelta};

use super::*;
use crate::url_download::fake::FakeDownloader;

const KNOWN_GOOD_RESOURCE_URL: &str =
    "https://printerconfigurations.googleusercontent.com/chromeos_printing/known-good";
const KNOWN_GOOD_RESOURCE_CONTENT: &[u8] = b"yakisaba";
const KNOWN_BAD_RESOURCE_URL: &str =
    "https://printerconfigurations.googleusercontent.com/chromeos_printing/known-bad";
const SECOND_GOOD_RESOURCE_URL: &str =
    "https://printerconfigurations.googleusercontent.com/chromeos_printing/second-good";

/// Maximum age of cached entries in the tests that use [`TestClock`].
fn max_age() -> TimeDelta {
    TimeDelta::from_secs(32)
}

/// The cache under test, with its queue, clock and network.
struct Harness {
    queue: TaskQueue,
    clock: TestClock,
    loader: Rc<FakeDownloader>,
    cache: Box<dyn PrinterConfigCache>,
    fetched_results: Rc<RefCell<Vec<FetchResult>>>,
}

impl Harness {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let clock = TestClock::default();
        let loader = FakeDownloader::new(queue.clone());
        loader.add_response(KNOWN_GOOD_RESOURCE_URL, KNOWN_GOOD_RESOURCE_CONTENT);
        loader.add_response_with_status(KNOWN_BAD_RESOURCE_URL, b"", 406);
        let cache = create(
            queue.clone(),
            Rc::new(clock.clone()),
            max_age(),
            loader.clone(),
            /*use_localhost_as_root=*/ false,
        );
        Self {
            queue,
            clock,
            loader,
            cache,
            fetched_results: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// Fetches `key` and queues the answer, without running the queue. The answer
    /// goes to `fetched_results`.
    fn start_fetch(&self, key: &[u8]) {
        let results = self.fetched_results.clone();
        self.cache.fetch(
            key.to_vec(),
            Box::new(move |result| results.borrow_mut().push(result)),
        );
    }

    /// Fetches `key`, and runs the queue until the answer is in.
    fn fetch_and_wait(&self, key: &[u8]) -> FetchResult {
        let before = self.fetched_results.borrow().len();
        self.start_fetch(key);
        self.queue.run_until_idle();
        let results = self.fetched_results.borrow();
        assert_eq!(results.len(), before + 1, "the fetch must answer");
        results[before].clone()
    }

    fn advance_clock(&self, amount: TimeDelta) {
        self.clock.advance(amount);
    }
}

/// Checks the answers without their times, as `TimeInsensitiveFetchResultEquals`.
fn without_times(results: &[FetchResult]) -> Vec<(bool, Vec<u8>, Vec<u8>)> {
    results
        .iter()
        .map(|r| (r.succeeded, r.key.clone(), r.contents.clone()))
        .collect()
}

#[test]
fn succeed_at_single_fetch() {
    let h = Harness::new();
    let result = h.fetch_and_wait(b"known-good");
    assert_eq!(
        without_times(&[result]),
        without_times(&[FetchResult::success(
            b"known-good".to_vec(),
            b"yakisaba".to_vec(),
            Time::default(),
        )])
    );
}

#[test]
fn fail_at_single_fetch() {
    let h = Harness::new();
    let result = h.fetch_and_wait(b"known-bad");
    assert_eq!(
        without_times(&[result]),
        without_times(&[FetchResult::failure(b"known-bad".to_vec())])
    );
}

#[test]
fn refresh_subsequent_fetch() {
    let h = Harness::new();
    let first = h.fetch_and_wait(b"known-good");

    // The served content changes. The old entry is still cached.
    h.loader
        .add_response(KNOWN_GOOD_RESOURCE_URL, b"one Argentinian peso");

    // The entry expires, so the next fetch is networked and gets new contents.
    h.advance_clock(max_age());
    let second = h.fetch_and_wait(b"known-good");

    assert_eq!(
        without_times(&[first, second]),
        without_times(&[
            FetchResult::success(
                b"known-good".to_vec(),
                b"yakisaba".to_vec(),
                Time::default()
            ),
            FetchResult::success(
                b"known-good".to_vec(),
                b"one Argentinian peso".to_vec(),
                Time::default(),
            ),
        ])
    );
}

#[test]
fn locally_perform_subsequent_fetch() {
    let h = Harness::new();
    h.fetch_and_wait(b"known-good");

    // The live content changes, but the clock has not moved, so the fetches
    // below answer from the cache.
    h.loader
        .add_response(KNOWN_GOOD_RESOURCE_URL, b"apologize darn you");
    h.start_fetch(b"known-good");
    h.start_fetch(b"known-good");
    h.start_fetch(b"known-good");
    h.queue.run_until_idle();
    assert_eq!(h.fetched_results.borrow().len(), 4);

    // Let the entry expire, then fetch the live content.
    h.advance_clock(max_age());
    h.fetch_and_wait(b"known-good");

    let all = h.fetched_results.borrow().clone();
    assert_eq!(
        without_times(&all),
        without_times(&[
            FetchResult::success(
                b"known-good".to_vec(),
                b"yakisaba".to_vec(),
                Time::default()
            ),
            FetchResult::success(
                b"known-good".to_vec(),
                b"yakisaba".to_vec(),
                Time::default()
            ),
            FetchResult::success(
                b"known-good".to_vec(),
                b"yakisaba".to_vec(),
                Time::default()
            ),
            FetchResult::success(
                b"known-good".to_vec(),
                b"yakisaba".to_vec(),
                Time::default()
            ),
            FetchResult::success(
                b"known-good".to_vec(),
                b"apologize darn you".to_vec(),
                Time::default(),
            ),
        ])
    );
}

#[test]
fn fetch_expiration_is_respected() {
    let h = Harness::new();
    // No entry is cached yet, so this fetch is networked.
    let first = h.fetch_and_wait(b"known-good");
    let time_zero = h.clock.now();

    // T+31: the cached entry is still young, so this answers locally.
    h.advance_clock(TimeDelta::from_secs(31));
    let second = h.fetch_and_wait(b"known-good");

    // T+32: the entry fetched at T+0 is stale, so this fetch is networked.
    h.advance_clock(TimeDelta::from_secs(1));
    let third = h.fetch_and_wait(b"known-good");
    let time_of_third_fetch = h.clock.now();

    assert_eq!(first.time_of_fetch, time_zero);
    assert_eq!(
        second,
        FetchResult::success(b"known-good".to_vec(), b"yakisaba".to_vec(), time_zero)
    );
    assert_eq!(
        third,
        FetchResult::success(
            b"known-good".to_vec(),
            b"yakisaba".to_vec(),
            time_of_third_fetch,
        )
    );
}

#[test]
fn drop_local_contents() {
    let h = Harness::new();
    let first = h.fetch_and_wait(b"known-good");

    // Drops the entry. The served content changes. The next fetch, at the same
    // time, is networked, because the entry is gone.
    h.cache.drop_entry(b"known-good");
    h.loader
        .add_response(KNOWN_GOOD_RESOURCE_URL, b"ultimate dogeza");
    let second = h.fetch_and_wait(b"known-good");

    assert_eq!(
        without_times(&[first, second]),
        without_times(&[
            FetchResult::success(
                b"known-good".to_vec(),
                b"yakisaba".to_vec(),
                Time::default()
            ),
            FetchResult::success(
                b"known-good".to_vec(),
                b"ultimate dogeza".to_vec(),
                Time::default(),
            ),
        ])
    );
}

/// A cache whose clock is the queue's own clock, so that the cleanup timer
/// moves with [`TaskQueue::fast_forward_by`].
fn idle_harness(queue: &TaskQueue) -> (Box<dyn PrinterConfigCache>, Rc<FakeDownloader>) {
    let loader = FakeDownloader::new(queue.clone());
    loader.add_response(KNOWN_GOOD_RESOURCE_URL, KNOWN_GOOD_RESOURCE_CONTENT);
    loader.add_response(SECOND_GOOD_RESOURCE_URL, b"takoyaki");
    let cache = create(
        queue.clone(),
        Rc::new(queue.clone()),
        TimeDelta::from_secs(1800),
        loader.clone(),
        /*use_localhost_as_root=*/ false,
    );
    (cache, loader)
}

/// Fetches `key` with the idle harness, and runs the queue until it answers.
fn idle_fetch(queue: &TaskQueue, cache: &dyn PrinterConfigCache, key: &[u8]) -> FetchResult {
    let slot = Rc::new(RefCell::new(None));
    let sink = slot.clone();
    cache.fetch(
        key.to_vec(),
        Box::new(move |result| *sink.borrow_mut() = Some(result)),
    );
    queue.run_until_idle();
    let result = slot.borrow_mut().take();
    result.expect("the fetch must answer")
}

#[test]
fn evicts_expired_entries_when_idle() {
    let queue = TaskQueue::default();
    let (cache, _loader) = idle_harness(&queue);

    let first = idle_fetch(&queue, cache.as_ref(), b"known-good");
    assert!(first.succeeded);
    assert_eq!(cache.size_for_testing(), 1);

    // The second resource is fetched 10 minutes later, so the expirations are
    // staggered.
    queue.fast_forward_by(TimeDelta::from_secs(600));
    let second = idle_fetch(&queue, cache.as_ref(), b"second-good");
    assert!(second.succeeded);
    assert_eq!(cache.size_for_testing(), 2);

    // Both entries remain at T+29m.
    queue.fast_forward_by(TimeDelta::from_secs(1140));
    assert_eq!(cache.size_for_testing(), 2);

    // At T+30m the first entry expires, and the second remains.
    queue.fast_forward_by(TimeDelta::from_secs(60));
    assert_eq!(cache.size_for_testing(), 1);

    // At T+40m the second entry expires too.
    queue.fast_forward_by(TimeDelta::from_secs(600));
    assert_eq!(cache.size_for_testing(), 0);
}

#[test]
fn reschedules_after_early_cleanup() {
    let queue = TaskQueue::default();
    let (cache, _loader) = idle_harness(&queue);

    // "known-good" is fetched at T+0, which schedules the cleanup for T+30m.
    let first = idle_fetch(&queue, cache.as_ref(), b"known-good");
    assert!(first.succeeded);

    // "second-good" is fetched at T+5m.
    queue.fast_forward_by(TimeDelta::from_secs(300));
    let second = idle_fetch(&queue, cache.as_ref(), b"second-good");
    assert!(second.succeeded);

    // At T+10m, "known-good" is dropped and fetched again. The oldest entry is
    // now "second-good", which expires at T+35m, while the timer is still set
    // for T+30m.
    queue.fast_forward_by(TimeDelta::from_secs(300));
    cache.drop_entry(b"known-good");
    let third = idle_fetch(&queue, cache.as_ref(), b"known-good");
    assert!(third.succeeded);
    assert_eq!(cache.size_for_testing(), 2);

    // The timer fires early at T+30m, and evicts nothing.
    queue.fast_forward_by(TimeDelta::from_secs(1200));
    assert_eq!(cache.size_for_testing(), 2);

    // The rescheduled timer evicts "second-good" at T+35m, and "known-good" at
    // T+40m.
    queue.fast_forward_by(TimeDelta::from_secs(300));
    assert_eq!(cache.size_for_testing(), 1);
    queue.fast_forward_by(TimeDelta::from_secs(300));
    assert_eq!(cache.size_for_testing(), 0);
}
