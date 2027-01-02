// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/printing/printer_config_cache.{h,cc}`.
//!
//! [`PrinterConfigCache`] accepts requests to fetch things from the Chrome OS
//! Printing serving root. It only stores things in memory. Keys are relative
//! paths in the serving root, and are bytes, as in the C++.
//!
//! The class runs on one [`TaskQueue`], as the C++ runs on one sequence. The
//! callbacks and the cleanup timer are tasks of that queue. The network is
//! called through [`UrlDownloader`].

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_base_s2::net_errors::ERR_INVALID_URL;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

use crate::url_download::{DownloadCallback, DownloadRequest, DownloadResult, UrlDownloader};

#[cfg(test)]
mod tests;

/// `kServingRoot`.
const SERVING_ROOT: &str = "https://printerconfigurations.googleusercontent.com/chromeos_printing/";
/// `kLocalhostRoot`.
const LOCALHOST_ROOT: &str = "http://localhost:7002/";

/// `SimpleURLLoader::kMaxBoundedStringDownloadSize`.
const MAX_BOUNDED_STRING_DOWNLOAD_SIZE: usize =
    services_network_s7::simple_url_loader::SimpleURLLoader::K_MAX_BOUNDED_STRING_DOWNLOAD_SIZE;

/// Result of a call to [`PrinterConfigCache::fetch`]. `key` says how the fetch
/// was called. `contents` and `time_of_fetch` are meaningful only if
/// `succeeded` is true.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchResult {
    pub succeeded: bool,
    pub key: Vec<u8>,
    pub contents: Vec<u8>,
    pub time_of_fetch: Time,
}

impl FetchResult {
    /// `FetchResult::Failure`: only the key is meaningful.
    pub fn failure(key: Vec<u8>) -> Self {
        Self {
            succeeded: false,
            key,
            contents: Vec::new(),
            time_of_fetch: Time::default(),
        }
    }

    /// `FetchResult::Success`.
    pub fn success(key: Vec<u8>, contents: Vec<u8>, time_of_fetch: Time) -> Self {
        Self {
            succeeded: true,
            key,
            contents,
            time_of_fetch,
        }
    }
}

/// The callback of [`PrinterConfigCache::fetch`]. It runs once, as a task of the
/// queue of the cache.
pub type FetchCallback = Box<dyn FnOnce(FetchResult)>;

/// `PrinterConfigCache`: maps keys to values. Keys are relative paths in the
/// serving root, which start with `metadata_v3/` or `ppds_for_metadata_v3/`.
///
/// The cache must be used from the queue that created it.
pub trait PrinterConfigCache {
    /// Queries the serving root for `key` and calls `cb` with the result. If an
    /// entry fetched within the max age passed to [`create`] is resident, `cb`
    /// gets its contents in a task of the queue. Keys should not start with a
    /// slash.
    fn fetch(&self, key: Vec<u8>, cb: FetchCallback);

    /// Drops the entry for `key`.
    fn drop_entry(&self, key: &[u8]);

    /// The number of cached entries, for tests.
    fn size_for_testing(&self) -> usize;
}

/// `PrinterConfigCache::Create`.
///
/// `clock` gives the time of each fetch, and the age of each entry. `max_age`
/// must be positive and not [`TimeDelta::MAX`], else this panics, as the C++
/// `CHECK`s do. `queue` runs the callbacks and the cleanup timer.
/// `use_localhost_as_root` makes the serving root `localhost`, for integration
/// tests.
pub fn create(
    queue: TaskQueue,
    clock: Rc<dyn Clock>,
    max_age: TimeDelta,
    downloader: Rc<dyn UrlDownloader>,
    use_localhost_as_root: bool,
) -> Box<dyn PrinterConfigCache> {
    assert!(max_age > TimeDelta::ZERO);
    assert!(max_age != TimeDelta::MAX);
    Box::new(PrinterConfigCacheImpl {
        inner: Rc::new(Inner {
            queue,
            clock,
            max_age,
            downloader,
            use_localhost_as_root,
            cache: RefCell::new(BTreeMap::new()),
            cleanup_timer: Cell::new(None),
            fetch_queue: RefCell::new(VecDeque::new()),
            fetch_in_flight: Cell::new(false),
        }),
    })
}

/// A cached value: `Entry` of the C++.
struct Entry {
    contents: Vec<u8>,
    time_of_fetch: Time,
}

/// A networked fetch that waits its turn: `FetchContext` of the C++.
struct FetchContext {
    key: Vec<u8>,
    cb: FetchCallback,
}

/// The state of a cache. The callbacks that the network and the timer hold
/// only a `Weak` to it.
struct Inner {
    queue: TaskQueue,
    clock: Rc<dyn Clock>,
    max_age: TimeDelta,
    downloader: Rc<dyn UrlDownloader>,
    use_localhost_as_root: bool,
    cache: RefCell<BTreeMap<Vec<u8>, Entry>>,
    // The pending cleanup task. Dropping the cache cancels it.
    cleanup_timer: Cell<Option<TaskId>>,
    fetch_queue: RefCell<VecDeque<FetchContext>>,
    // Whether a networked fetch is in flight (`fetcher_` of the C++).
    fetch_in_flight: Cell<bool>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        stop_timer(self);
    }
}

/// `PrinterConfigCacheImpl`.
struct PrinterConfigCacheImpl {
    inner: Rc<Inner>,
}

impl PrinterConfigCache for PrinterConfigCacheImpl {
    fn fetch(&self, key: Vec<u8>, cb: FetchCallback) {
        let inner = &self.inner;
        // Answers from the cache while the entry is younger than the max age.
        let local = {
            let cache = inner.cache.borrow();
            cache.get(&key).and_then(|entry| {
                (entry.time_of_fetch + inner.max_age > inner.clock.now()).then(|| {
                    FetchResult::success(key.clone(), entry.contents.clone(), entry.time_of_fetch)
                })
            })
        };
        if let Some(result) = local {
            inner.queue.post(move || cb(result));
            return;
        }

        // Otherwise the fetch goes to the network, and the answer comes later.
        inner
            .fetch_queue
            .borrow_mut()
            .push_back(FetchContext { key, cb });
        try_to_start_networked_fetch(inner);
    }

    fn drop_entry(&self, key: &[u8]) {
        let is_empty = {
            let mut cache = self.inner.cache.borrow_mut();
            cache.remove(key);
            cache.is_empty()
        };
        if is_empty {
            stop_timer(&self.inner);
        }
    }

    fn size_for_testing(&self) -> usize {
        self.inner.cache.borrow().len()
    }
}

/// `PrependServingRoot`: the URL of `path` in the serving root, or in the
/// localhost root for tests.
fn prepend_serving_root(path: &[u8], use_localhost_as_root: bool) -> Vec<u8> {
    let root = if use_localhost_as_root {
        LOCALHOST_ROOT
    } else {
        SERVING_ROOT
    };
    let mut spec = Vec::with_capacity(root.len() + path.len());
    spec.extend_from_slice(root.as_bytes());
    spec.extend_from_slice(path);
    spec
}

/// `FormRequest`: the request for `path` in the serving root, or `None` when
/// the URL is not valid.
fn form_request(path: &[u8], use_localhost_as_root: bool) -> Option<DownloadRequest> {
    let spec = prepend_serving_root(path, use_localhost_as_root);
    let url = GURL::from_bytes(&Url::default(), &spec);
    if !url.is_valid() {
        return None;
    }
    Some(DownloadRequest {
        url,
        // LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE.
        load_flags: LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE,
        // CredentialsMode::kOmit.
        omit_credentials: true,
    })
}

/// `TryToStartNetworkedFetch`. Starts the next fetch in the queue, unless one is
/// in flight or none is waiting.
fn try_to_start_networked_fetch(inner: &Rc<Inner>) {
    if inner.fetch_in_flight.get() {
        return;
    }
    // The queue borrow ends with this statement, before the download starts,
    // since the download can call back into the cache.
    let Some(context) = inner.fetch_queue.borrow_mut().pop_front() else {
        return;
    };
    inner.fetch_in_flight.set(true);

    let request = form_request(&context.key, inner.use_localhost_as_root);
    let weak = Rc::downgrade(inner);
    let callback: DownloadCallback = Box::new(move |result: DownloadResult| {
        // A cache that is gone gets no answer, as with the C++ weak pointer.
        if let Some(inner) = weak.upgrade() {
            finish_networked_fetch(&inner, context, result);
        }
    });
    match request {
        Some(request) => {
            inner.downloader.download_to_string(
                request,
                MAX_BOUNDED_STRING_DOWNLOAD_SIZE,
                callback,
            );
        }
        // A key that does not make a valid URL fails at once.
        None => callback(Err(ERR_INVALID_URL)),
    }
}

/// `FinishNetworkedFetch`. Called when the download of `context` completes.
fn finish_networked_fetch(inner: &Rc<Inner>, context: FetchContext, result: DownloadResult) {
    let FetchContext { key, cb } = context;
    match result {
        Ok(contents) => {
            // Only a successful fetch replaces the cache entry. Otherwise the
            // stale entry stays, or there is none.
            let time_of_fetch = inner.clock.now();
            inner.cache.borrow_mut().insert(
                key.clone(),
                Entry {
                    contents: contents.clone(),
                    time_of_fetch,
                },
            );
            start_cleanup_timer_if_needed(inner);
            let result = FetchResult::success(key, contents, time_of_fetch);
            inner.queue.post(move || cb(result));
        }
        Err(_error) => {
            inner.queue.post(move || cb(FetchResult::failure(key)));
        }
    }
    inner.fetch_in_flight.set(false);
    try_to_start_networked_fetch(inner);
}

/// `PurgeExpiredEntries`. Erases the entries older than the max age, and
/// schedules the next purge for when the oldest remaining entry expires.
fn purge_expired_entries(inner: &Rc<Inner>) {
    let expiration = inner.clock.now() - inner.max_age;
    let oldest_fetch_time = {
        let mut cache = inner.cache.borrow_mut();
        cache.retain(|_, entry| entry.time_of_fetch > expiration);
        cache.values().map(|entry| entry.time_of_fetch).min()
    };
    let Some(oldest_fetch_time) = oldest_fetch_time else {
        return;
    };
    start_timer(inner, oldest_fetch_time - expiration);
}

/// `StartCleanupTimerIfNeeded`. Called after a new entry is cached. A pending
/// timer expires no later than the new entry. Otherwise the new entry is the
/// only one, and expires after the max age.
fn start_cleanup_timer_if_needed(inner: &Rc<Inner>) {
    if timer_is_running(inner) {
        return;
    }
    debug_assert_eq!(inner.cache.borrow().len(), 1);
    start_timer(inner, inner.max_age);
}

/// Whether the cleanup timer is pending.
fn timer_is_running(inner: &Inner) -> bool {
    inner
        .cleanup_timer
        .get()
        .is_some_and(|id| inner.queue.is_pending(id))
}

/// `OneShotTimer::Start` of the cleanup: a purge after `delay`, replacing any
/// pending one.
fn start_timer(inner: &Rc<Inner>, delay: TimeDelta) {
    stop_timer(inner);
    let weak = Rc::downgrade(inner);
    let id = inner.queue.post_delayed(delay, move || {
        if let Some(inner) = weak.upgrade() {
            purge_expired_entries(&inner);
        }
    });
    inner.cleanup_timer.set(Some(id));
}

/// `OneShotTimer::Stop` of the cleanup.
fn stop_timer(inner: &Inner) {
    if let Some(id) = inner.cleanup_timer.take() {
        inner.queue.cancel(id);
    }
}
