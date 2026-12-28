// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/conditional_cache_deletion_helper.{h,cc}`.
//!
//! The helper walks over all entries of a disk cache with its iterator. It
//! dooms each entry whose last use is in the time range and whose URL matches,
//! and then calls the completion callback. Each step of the walk waits for the
//! iterator when the iterator reports `ERR_IO_PENDING`, and it continues with
//! the next callback.
//!
//! C++ posts the completion to `SingleThreadTaskRunner::GetCurrentDefault()`.
//! Rust has no such global, so the caller passes `post`, which runs a task on
//! the thread that called `create_and_start`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::Time;
use net_base_s2::net_error_list::{ERR_CACHE_OPEN_FAILURE, ERR_FAILED, ERR_IO_PENDING};
use net_http_s4::disk_cache::{Backend, BackendIterator, Entry, EntryResult};
use net_http_s5::http_cache::get_resource_url_from_http_cache_key;
use url_s2::gurl::GURL;

/// Runs a task later on the current thread (`GetCurrentDefault()->PostTask`).
pub type PostTask = Rc<dyn Fn(Box<dyn FnOnce()>)>;

/// `base::RepeatingCallback<bool(const disk_cache::Entry*)>`.
type EntryCondition = Box<dyn Fn(&dyn Entry) -> bool>;

/// The data that the callbacks share. Callbacks hold a `Weak` to it, so they
/// do nothing once the helper is dropped, as `WeakPtr` does in C++.
struct State {
    condition: EntryCondition,
    /// `OnceClosure`. Taken when the completion runs.
    completion_callback: Option<Box<dyn FnOnce()>>,
    /// `iterator_`. Taken out while an open call is in progress.
    iterator: Option<Box<dyn BackendIterator>>,
    /// The result of an `open_next_entry` callback that ran before the call
    /// returned. The loop in `iterate_over_entries` takes it as its next step,
    /// instead of recursing as the C++ does.
    deferred: Option<EntryResult>,
    /// `previous_entry_`: the entry from the last step, closed in the next step.
    previous_entry: Option<Box<dyn Entry>>,
    post: PostTask,
}

/// `network::ConditionalCacheDeletionHelper`.
pub struct ConditionalCacheDeletionHelper {
    state: Rc<RefCell<State>>,
}

/// `EntryPredicateFromURLsAndTime`: true if the entry was last used at or after
/// `begin_time`, before `end_time`, and its URL matches.
fn entry_predicate_from_urls_and_time(
    url_matcher: &dyn Fn(&GURL) -> bool,
    begin_time: Time,
    end_time: Time,
    entry: &dyn Entry,
) -> bool {
    let entry_key = entry.get_key();
    let url_bytes = get_resource_url_from_http_cache_key(&entry_key);
    // A key that is not UTF-8 gives an empty (invalid) URL. See the crate
    // documentation.
    let url = match std::str::from_utf8(url_bytes) {
        Ok(spec) => url_parse_s1::gurl(spec),
        Err(_) => url_parse_s1::gurl(""),
    };
    let last_used = entry.get_last_used();
    last_used >= begin_time && last_used < end_time && url_matcher(&url)
}

impl ConditionalCacheDeletionHelper {
    /// `CreateAndStart`. Creates a helper that dooms the entries of `cache`
    /// whose last-used time is in `[begin_time, end_time)` and whose URL
    /// `url_matcher` accepts. A null `end_time` means no upper bound. A null
    /// `begin_time` needs no change: it is already the start of time. The
    /// helper starts at once, and `completion_callback` runs on a later task
    /// posted with `post`.
    pub fn create_and_start(
        cache: &mut dyn Backend,
        url_matcher: Rc<dyn Fn(&GURL) -> bool>,
        begin_time: Time,
        end_time: Time,
        completion_callback: Box<dyn FnOnce()>,
        post: PostTask,
    ) -> Self {
        let end_time = if end_time.is_null() {
            Time::MAX
        } else {
            end_time
        };
        let condition: EntryCondition = Box::new(move |entry: &dyn Entry| {
            entry_predicate_from_urls_and_time(url_matcher.as_ref(), begin_time, end_time, entry)
        });
        let helper = Self {
            state: Rc::new(RefCell::new(State {
                condition,
                completion_callback: Some(completion_callback),
                iterator: Some(cache.create_iterator()),
                previous_entry: None,
                deferred: None,
                post,
            })),
        };
        // Any status other than OK (since no entry), IO_PENDING, or FAILED would
        // work here.
        iterate_over_entries(
            &helper.state,
            EntryResult::make_error(ERR_CACHE_OPEN_FAILURE),
        );
        helper
    }
}

/// `IterateOverEntries`. Runs steps until the iterator reports
/// `ERR_IO_PENDING`. Each step handles the entry from the step before, then
/// asks the iterator for the next one.
fn iterate_over_entries(state: &Rc<RefCell<State>>, mut result: EntryResult) {
    while result.net_error() != ERR_IO_PENDING {
        // If the entry obtained in the previous iteration matches the condition,
        // mark it for deletion. The iterator is already one step forward, so it
        // won't be invalidated. Always close the previous entry so it does not
        // leak.
        let previous = state.borrow_mut().previous_entry.take();
        if let Some(mut entry) = previous {
            let matches = (state.borrow().condition)(entry.as_ref());
            if matches {
                entry.doom();
            }
            entry.close();
        }
        if result.net_error() == ERR_FAILED {
            // The iteration finished successfully or we can no longer iterate
            // (e.g. the cache was destroyed). We cannot distinguish between the two,
            // but we know that there is nothing more that we can do.
            let (post, weak) = {
                let s = state.borrow();
                (s.post.clone(), Rc::downgrade(state))
            };
            post(Box::new(move || {
                if let Some(state) = weak.upgrade() {
                    notify_completion(&state);
                }
            }));
            return;
        }
        let entry = result.release_entry();
        state.borrow_mut().previous_entry = entry;
        // The iterator is taken out of the state while it runs, so that a callback
        // that runs at once does not find the state borrowed.
        // The iterator is always there at this point: the callback below does not
        // start a nested walk while the iterator is taken out.
        let Some(mut iterator) = state.borrow_mut().iterator.take() else {
            return;
        };
        let weak: Weak<RefCell<State>> = Rc::downgrade(state);
        let returned = iterator.open_next_entry(Box::new(move |next: EntryResult| {
            let Some(state) = weak.upgrade() else {
                // The helper is gone. `next` is dropped here, which closes its entry.
                return;
            };
            let iterator_is_out = state.borrow().iterator.is_none();
            if iterator_is_out {
                // The callback ran before `open_next_entry` returned. Hand the
                // result to the loop below, which goes on with it, so that the
                // walk completes as it does in C++.
                state.borrow_mut().deferred = Some(next);
            } else {
                iterate_over_entries(&state, next);
            }
        }));
        // A synchronous callback has the result for this step. Otherwise the
        // iterator returned it.
        let deferred = {
            let mut s = state.borrow_mut();
            s.iterator = Some(iterator);
            s.deferred.take()
        };
        result = deferred.unwrap_or(returned);
    }
}

/// `NotifyCompletion`: runs the completion callback once.
fn notify_completion(state: &Rc<RefCell<State>>) {
    let callback = state.borrow_mut().completion_callback.take();
    if let Some(callback) = callback {
        callback();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use net_base_s2::net_error_list::{ERR_IO_PENDING, ERR_NOT_IMPLEMENTED};
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_base_s4::io_buffer::IOBuffer;
    use net_http_s4::disk_cache::{
        BackendIterator, EntryResultCallback, RangeResult, RangeResultCallback,
    };

    /// Records what happened to each entry key.
    #[derive(Default)]
    struct Log {
        doomed: Vec<Vec<u8>>,
        closed: Vec<Vec<u8>>,
    }

    /// An entry with a key and a last-used time. Dooming and closing are logged.
    struct FakeEntry {
        key: Vec<u8>,
        last_used: Time,
        log: Rc<RefCell<Log>>,
    }

    impl Entry for FakeEntry {
        fn doom(&mut self) {
            self.log.borrow_mut().doomed.push(self.key.clone());
        }
        fn close(&mut self) {
            self.log.borrow_mut().closed.push(self.key.clone());
        }
        fn get_key(&self) -> Vec<u8> {
            self.key.clone()
        }
        fn get_last_used(&self) -> Time {
            self.last_used
        }
        fn get_data_size(&self, _index: i32) -> i64 {
            0
        }
        fn read_data(
            &mut self,
            _i: i32,
            _o: i64,
            _b: Rc<dyn IOBuffer>,
            _l: i32,
            _c: CompletionOnceCallback,
        ) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn write_data(
            &mut self,
            _i: i32,
            _o: i64,
            _b: Rc<dyn IOBuffer>,
            _l: i32,
            _c: CompletionOnceCallback,
            _t: bool,
        ) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn read_sparse_data(
            &mut self,
            _o: i64,
            _b: Rc<dyn IOBuffer>,
            _l: i32,
            _c: CompletionOnceCallback,
        ) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn write_sparse_data(
            &mut self,
            _o: i64,
            _b: Rc<dyn IOBuffer>,
            _l: i32,
            _c: CompletionOnceCallback,
        ) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn get_available_range(
            &mut self,
            _o: i64,
            _l: i32,
            _c: RangeResultCallback,
        ) -> RangeResult {
            RangeResult::from_error(ERR_NOT_IMPLEMENTED)
        }
        fn could_be_sparse(&self) -> bool {
            false
        }
        fn cancel_sparse_io(&mut self) {}
        fn ready_for_sparse_io(&mut self, _c: CompletionOnceCallback) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn set_last_used_time_for_test(&mut self, time: Time) {
            self.last_used = time;
        }
    }

    /// Yields its entries one at a time, synchronously, then reports the end.
    struct FakeIterator {
        pending: VecDeque<(Vec<u8>, Time)>,
        log: Rc<RefCell<Log>>,
    }

    impl BackendIterator for FakeIterator {
        fn open_next_entry(&mut self, _callback: EntryResultCallback) -> EntryResult {
            match self.pending.pop_front() {
                Some((key, last_used)) => EntryResult::make_opened(Box::new(FakeEntry {
                    key,
                    last_used,
                    log: self.log.clone(),
                })),
                None => EntryResult::make_error(ERR_FAILED),
            }
        }
    }

    /// An iterator that answers `ERR_IO_PENDING` and keeps each callback in
    /// `slot`, so that the test answers the step later, as a real backend does.
    struct PendingIterator {
        slot: Rc<RefCell<Option<EntryResultCallback>>>,
    }

    impl BackendIterator for PendingIterator {
        fn open_next_entry(&mut self, callback: EntryResultCallback) -> EntryResult {
            *self.slot.borrow_mut() = Some(callback);
            EntryResult::make_error(ERR_IO_PENDING)
        }
    }

    /// A backend with a fixed list of entries. Only the iterator is used. If
    /// `slot` is set, the iterator is a `PendingIterator`.
    struct FakeBackend {
        entries: Vec<(Vec<u8>, Time)>,
        log: Rc<RefCell<Log>>,
        slot: Option<Rc<RefCell<Option<EntryResultCallback>>>>,
    }

    impl Backend for FakeBackend {
        fn get_cache_type(&self) -> net_base_s4::cache_type::CacheType {
            net_base_s4::cache_type::CacheType::DiskCache
        }
        fn get_entry_count(
            &self,
            _callback: net_http_s4::disk_cache::GetEntryCountCallback,
        ) -> Result<i32, net_base_s2::net_error_list::Error> {
            Err(ERR_NOT_IMPLEMENTED)
        }
        fn open_or_create_entry(
            &mut self,
            _k: &[u8],
            _p: net_base_s2::request_priority::RequestPriority,
            _c: EntryResultCallback,
        ) -> EntryResult {
            EntryResult::make_error(ERR_NOT_IMPLEMENTED)
        }
        fn open_entry(
            &mut self,
            _k: &[u8],
            _p: net_base_s2::request_priority::RequestPriority,
            _c: EntryResultCallback,
        ) -> EntryResult {
            EntryResult::make_error(ERR_NOT_IMPLEMENTED)
        }
        fn create_entry(
            &mut self,
            _k: &[u8],
            _p: net_base_s2::request_priority::RequestPriority,
            _c: EntryResultCallback,
        ) -> EntryResult {
            EntryResult::make_error(ERR_NOT_IMPLEMENTED)
        }
        fn doom_entry(
            &mut self,
            _k: &[u8],
            _p: net_base_s2::request_priority::RequestPriority,
            _c: CompletionOnceCallback,
        ) -> net_base_s2::net_error_list::Error {
            ERR_NOT_IMPLEMENTED
        }
        fn doom_all_entries(
            &mut self,
            _c: CompletionOnceCallback,
        ) -> net_base_s2::net_error_list::Error {
            ERR_NOT_IMPLEMENTED
        }
        fn doom_entries_between(
            &mut self,
            _a: Time,
            _b: Time,
            _c: CompletionOnceCallback,
        ) -> net_base_s2::net_error_list::Error {
            ERR_NOT_IMPLEMENTED
        }
        fn doom_entries_since(
            &mut self,
            _a: Time,
            _c: CompletionOnceCallback,
        ) -> net_base_s2::net_error_list::Error {
            ERR_NOT_IMPLEMENTED
        }
        fn calculate_size_of_all_entries(&mut self, _c: Box<dyn FnOnce(i64)>) -> i64 {
            0
        }
        fn create_iterator(&mut self) -> Box<dyn BackendIterator> {
            if let Some(slot) = &self.slot {
                return Box::new(PendingIterator { slot: slot.clone() });
            }
            Box::new(FakeIterator {
                pending: self.entries.iter().cloned().collect(),
                log: self.log.clone(),
            })
        }
        fn get_stats(&mut self, _stats: &mut Vec<(Vec<u8>, Vec<u8>)>) {}
        fn on_external_cache_hit(&mut self, _key: &[u8]) {}
        fn max_file_size(&self) -> i64 {
            0
        }
        fn set_max_bytes(&mut self, _max_bytes: i64) {}
        fn get_max_bytes_for_testing(&self) -> i64 {
            0
        }
    }

    /// Tasks that the poster received and that the test has not run yet.
    type TaskList = Rc<RefCell<Vec<Box<dyn FnOnce()>>>>;

    /// A poster that keeps the posted tasks until the test runs them.
    fn queue_poster() -> (PostTask, TaskList) {
        let queue: TaskList = Rc::new(RefCell::new(Vec::new()));
        let q = queue.clone();
        let post: PostTask = Rc::new(move |task| q.borrow_mut().push(task));
        (post, queue)
    }

    /// Cache keys are "<index>/<flags>/<url>" in the http cache format.
    fn key(url: &str) -> Vec<u8> {
        format!("1/0/{url}").into_bytes()
    }

    fn matcher_for_host(host: &'static str) -> Rc<dyn Fn(&GURL) -> bool> {
        Rc::new(move |url: &GURL| url.spec().windows(host.len()).any(|w| w == host.as_bytes()))
    }

    #[test]
    fn dooms_matching_entries_in_range_and_runs_completion_when_posted() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut backend = FakeBackend {
            entries: vec![
                (key("https://a.com/one"), Time::from_time_t(100)),
                (key("https://b.com/two"), Time::from_time_t(150)),
                (key("https://a.com/three"), Time::from_time_t(300)),
            ],
            log: log.clone(),
            slot: None,
        };
        let done = Rc::new(RefCell::new(false));
        let d = done.clone();
        let (post, queue) = queue_poster();
        let _helper = ConditionalCacheDeletionHelper::create_and_start(
            &mut backend,
            matcher_for_host("a.com"),
            Time::from_time_t(100),
            Time::from_time_t(300),
            Box::new(move || *d.borrow_mut() = true),
            post,
        );
        // Only the first entry is in [100, 300) and matches. The third is at the
        // end time, which is excluded.
        assert_eq!(log.borrow().doomed, vec![key("https://a.com/one")]);
        assert_eq!(log.borrow().closed.len(), 3);
        // The completion waits for the posted task.
        assert!(!*done.borrow());
        let tasks: Vec<_> = queue.borrow_mut().drain(..).collect();
        assert_eq!(tasks.len(), 1);
        for task in tasks {
            task();
        }
        assert!(*done.borrow());
    }

    #[test]
    fn null_end_time_means_no_upper_bound() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut backend = FakeBackend {
            entries: vec![
                (key("https://a.com/one"), Time::from_time_t(100)),
                (key("https://a.com/three"), Time::from_time_t(300)),
            ],
            log: log.clone(),
            slot: None,
        };
        let (post, _queue) = queue_poster();
        let _helper = ConditionalCacheDeletionHelper::create_and_start(
            &mut backend,
            matcher_for_host("a.com"),
            Time::from_time_t(0),
            Time::default(),
            Box::new(|| {}),
            post,
        );
        assert_eq!(
            log.borrow().doomed,
            vec![key("https://a.com/one"), key("https://a.com/three")]
        );
    }

    #[test]
    fn empty_cache_completes_after_the_posted_task() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut backend = FakeBackend {
            entries: Vec::new(),
            log: log.clone(),
            slot: None,
        };
        let done = Rc::new(RefCell::new(false));
        let d = done.clone();
        let (post, queue) = queue_poster();
        let _helper = ConditionalCacheDeletionHelper::create_and_start(
            &mut backend,
            matcher_for_host("a.com"),
            Time::default(),
            Time::default(),
            Box::new(move || *d.borrow_mut() = true),
            post,
        );
        assert!(log.borrow().doomed.is_empty());
        assert!(log.borrow().closed.is_empty());
        assert!(!*done.borrow());
        for task in queue.borrow_mut().drain(..).collect::<Vec<_>>() {
            task();
        }
        assert!(*done.borrow());
    }

    #[test]
    fn waits_for_each_pending_step_before_dooming() {
        let log = Rc::new(RefCell::new(Log::default()));
        let slot: Rc<RefCell<Option<EntryResultCallback>>> = Rc::new(RefCell::new(None));
        let mut backend = FakeBackend {
            entries: Vec::new(),
            log: log.clone(),
            slot: Some(slot.clone()),
        };
        let done = Rc::new(RefCell::new(false));
        let d = done.clone();
        let (post, queue) = queue_poster();
        let _helper = ConditionalCacheDeletionHelper::create_and_start(
            &mut backend,
            matcher_for_host("a.com"),
            Time::default(),
            Time::default(),
            Box::new(move || *d.borrow_mut() = true),
            post,
        );
        // The first step is pending, so nothing has been handled yet.
        assert!(log.borrow().doomed.is_empty());
        assert!(log.borrow().closed.is_empty());

        // The backend opens an entry. The helper keeps it, and asks for the next
        // step, which is pending again.
        let answer = slot.borrow_mut().take();
        let answer = answer.expect("the first step is waiting");
        answer(EntryResult::make_opened(Box::new(FakeEntry {
            key: key("https://a.com/one"),
            last_used: Time::from_time_t(100),
            log: log.clone(),
        })));
        assert!(log.borrow().doomed.is_empty());
        assert!(log.borrow().closed.is_empty());
        assert!(!*done.borrow());

        // The backend reports the end. Only now is the kept entry tested, doomed
        // and closed, and the completion is posted.
        let answer = slot.borrow_mut().take();
        let answer = answer.expect("the next step is waiting");
        answer(EntryResult::make_error(ERR_FAILED));
        assert_eq!(log.borrow().doomed, vec![key("https://a.com/one")]);
        assert_eq!(log.borrow().closed, vec![key("https://a.com/one")]);
        assert!(!*done.borrow());
        let tasks: Vec<_> = queue.borrow_mut().drain(..).collect();
        assert_eq!(tasks.len(), 1);
        for task in tasks {
            task();
        }
        assert!(*done.borrow());
    }

    /// Answers each step by calling the callback before `open_next_entry`
    /// returns, and returns `ERR_IO_PENDING`, as the disk cache may do.
    struct SyncCallbackIterator {
        pending: VecDeque<(Vec<u8>, Time)>,
        log: Rc<RefCell<Log>>,
    }

    impl BackendIterator for SyncCallbackIterator {
        fn open_next_entry(&mut self, callback: EntryResultCallback) -> EntryResult {
            let next = match self.pending.pop_front() {
                Some((key, last_used)) => EntryResult::make_opened(Box::new(FakeEntry {
                    key,
                    last_used,
                    log: self.log.clone(),
                })),
                None => EntryResult::make_error(ERR_FAILED),
            };
            callback(next);
            EntryResult::make_error(ERR_IO_PENDING)
        }
    }

    #[test]
    fn synchronous_callbacks_walk_every_entry_and_complete() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut backend = SyncCallbackBackend {
            entries: vec![
                (key("https://a.com/one"), Time::from_time_t(100)),
                (key("https://a.com/two"), Time::from_time_t(150)),
                (key("https://a.com/three"), Time::from_time_t(200)),
            ],
            log: log.clone(),
        };
        let done = Rc::new(RefCell::new(false));
        let d = done.clone();
        let (post, queue) = queue_poster();
        let _helper = ConditionalCacheDeletionHelper::create_and_start(
            &mut backend,
            matcher_for_host("a.com"),
            Time::from_time_t(0),
            Time::from_time_t(0),
            Box::new(move || *d.borrow_mut() = true),
            post,
        );
        // All three entries are walked in the one call, with no recursion.
        assert_eq!(log.borrow().doomed.len(), 3);
        assert_eq!(log.borrow().closed.len(), 3);
        assert!(!*done.borrow());
        let tasks: Vec<_> = queue.borrow_mut().drain(..).collect();
        assert_eq!(tasks.len(), 1);
        for task in tasks {
            task();
        }
        assert!(*done.borrow());
    }

    /// A backend whose iterator calls back synchronously.
    struct SyncCallbackBackend {
        entries: Vec<(Vec<u8>, Time)>,
        log: Rc<RefCell<Log>>,
    }

    impl Backend for SyncCallbackBackend {
        fn get_cache_type(&self) -> net_base_s4::cache_type::CacheType {
            net_base_s4::cache_type::CacheType::DiskCache
        }
        fn get_entry_count(
            &self,
            _callback: net_http_s4::disk_cache::GetEntryCountCallback,
        ) -> Result<i32, net_base_s2::net_error_list::Error> {
            Err(ERR_NOT_IMPLEMENTED)
        }
        fn open_or_create_entry(
            &mut self,
            _k: &[u8],
            _p: net_base_s2::request_priority::RequestPriority,
            _c: EntryResultCallback,
        ) -> EntryResult {
            EntryResult::make_error(ERR_NOT_IMPLEMENTED)
        }
        fn open_entry(
            &mut self,
            _k: &[u8],
            _p: net_base_s2::request_priority::RequestPriority,
            _c: EntryResultCallback,
        ) -> EntryResult {
            EntryResult::make_error(ERR_NOT_IMPLEMENTED)
        }
        fn create_entry(
            &mut self,
            _k: &[u8],
            _p: net_base_s2::request_priority::RequestPriority,
            _c: EntryResultCallback,
        ) -> EntryResult {
            EntryResult::make_error(ERR_NOT_IMPLEMENTED)
        }
        fn doom_entry(
            &mut self,
            _k: &[u8],
            _p: net_base_s2::request_priority::RequestPriority,
            _c: CompletionOnceCallback,
        ) -> net_base_s2::net_error_list::Error {
            ERR_NOT_IMPLEMENTED
        }
        fn doom_all_entries(
            &mut self,
            _c: CompletionOnceCallback,
        ) -> net_base_s2::net_error_list::Error {
            ERR_NOT_IMPLEMENTED
        }
        fn doom_entries_between(
            &mut self,
            _a: Time,
            _b: Time,
            _c: CompletionOnceCallback,
        ) -> net_base_s2::net_error_list::Error {
            ERR_NOT_IMPLEMENTED
        }
        fn doom_entries_since(
            &mut self,
            _a: Time,
            _c: CompletionOnceCallback,
        ) -> net_base_s2::net_error_list::Error {
            ERR_NOT_IMPLEMENTED
        }
        fn calculate_size_of_all_entries(&mut self, _c: Box<dyn FnOnce(i64)>) -> i64 {
            0
        }
        fn create_iterator(&mut self) -> Box<dyn BackendIterator> {
            Box::new(SyncCallbackIterator {
                pending: self.entries.iter().cloned().collect(),
                log: self.log.clone(),
            })
        }
        fn get_stats(&mut self, _stats: &mut Vec<(Vec<u8>, Vec<u8>)>) {}
        fn on_external_cache_hit(&mut self, _key: &[u8]) {}
        fn max_file_size(&self) -> i64 {
            0
        }
        fn set_max_bytes(&mut self, _max_bytes: i64) {}
        fn get_max_bytes_for_testing(&self) -> i64 {
            0
        }
    }
}
