// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/browsing_data/conditional_cache_deletion_helper.{h,cc}`.
//!
//! The C++ helper deletes itself when the iteration ends. The Rust helper is
//! kept alive by the `Rc` that the pending callbacks of the iterator hold, and
//! the last of them drops it. The completion callback is posted to the task
//! queue that is given to [`ConditionalCacheDeletionHelper::new`], since the
//! C++ code posts it to the current task runner and never runs it directly.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::Time;
use net_base_s2::net_error_list::{ERR_CACHE_OPEN_FAILURE, ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s2::net_errors::Error;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_http_s4::disk_cache::{Backend, BackendIterator, Entry, EntryResult};
use url_s2::gurl::GURL;

/// The condition that an entry must match to be deleted.
pub type EntryCondition = Rc<dyn Fn(&dyn Entry) -> bool>;

/// The parser that turns the URL bytes of an entry into a `GURL`. The C++ code
/// calls `GURL(url)` directly; here the caller supplies the parser, since the
/// URL parser is not a dependency of this crate.
pub type UrlParser = Rc<dyn Fn(&[u8]) -> GURL>;

/// The function that takes the URL out of an entry key.
pub type KeyToUrl = dyn Fn(&[u8]) -> Vec<u8>;

/// `EntryPredicateFromURLsAndTime`: the entry was used in `[begin_time,
/// end_time)`, and the URL of its key, after `get_url_from_key` if it is set,
/// is not empty and matches `url_predicate`.
fn entry_predicate_from_urls_and_time(
    url_predicate: &dyn Fn(&GURL) -> bool,
    parse_url: &dyn Fn(&[u8]) -> GURL,
    get_url_from_key: Option<&KeyToUrl>,
    begin_time: Time,
    end_time: Time,
    entry: &dyn Entry,
) -> bool {
    let key = entry.get_key();
    let url = match get_url_from_key {
        Some(get_url_from_key) => get_url_from_key(&key),
        None => key,
    };
    let last_used = entry.get_last_used();
    last_used >= begin_time
        && last_used < end_time
        && !url.is_empty()
        && url_predicate(&parse_url(&url))
}

/// The state of one deletion. It is shared by the callbacks of the iterator.
struct Helper {
    /// The cache that is iterated, which the caller keeps alive.
    cache: Rc<RefCell<dyn Backend>>,
    condition: EntryCondition,
    completion_callback: Option<CompletionOnceCallback>,
    iterator: Option<Box<dyn BackendIterator>>,
    /// The entry of the previous iteration, which is closed after its check.
    previous_entry: Option<Box<dyn Entry>>,
    queue: TaskQueue,
}

type HelperRef = Rc<RefCell<Helper>>;

/// `ConditionalCacheDeletionHelper`: deletes the entries of a cache that match
/// a condition.
pub struct ConditionalCacheDeletionHelper {
    helper: HelperRef,
}

impl ConditionalCacheDeletionHelper {
    /// `ConditionalCacheDeletionHelper(cache, condition)`. The completion
    /// callback is posted to `queue`.
    pub fn new(
        cache: Rc<RefCell<dyn Backend>>,
        condition: EntryCondition,
        queue: TaskQueue,
    ) -> Self {
        Self {
            helper: Rc::new(RefCell::new(Helper {
                cache,
                condition,
                completion_callback: None,
                iterator: None,
                previous_entry: None,
                queue,
            })),
        }
    }

    /// `CreateURLAndTimeCondition`: a condition for the entries whose last use
    /// is between `begin_time` (included) and `end_time` (excluded), and whose
    /// URL, after `get_url_from_key` if it is given and parsed with
    /// `parse_url`, matches `url_predicate`.
    /// A null `begin_time` is the zero time, and a null `end_time` is the
    /// maximum time.
    pub fn create_url_and_time_condition(
        url_predicate: Rc<dyn Fn(&GURL) -> bool>,
        parse_url: UrlParser,
        get_url_from_key: Option<Rc<KeyToUrl>>,
        begin_time: Time,
        end_time: Time,
    ) -> EntryCondition {
        let begin_time = if begin_time.is_null() {
            Time::default()
        } else {
            begin_time
        };
        let end_time = if end_time.is_null() {
            Time::MAX
        } else {
            end_time
        };
        Rc::new(move |entry: &dyn Entry| {
            entry_predicate_from_urls_and_time(
                url_predicate.as_ref(),
                parse_url.as_ref(),
                get_url_from_key.as_deref(),
                begin_time,
                end_time,
                entry,
            )
        })
    }

    /// `DeleteAndDestroySelfWhenFinished`. Deletes the matching entries, and
    /// calls `completion_callback` with `OK` when the iteration ends. The
    /// result is `ERR_IO_PENDING`, as the completion is always asynchronous.
    pub fn delete_and_destroy_self_when_finished(
        self,
        completion_callback: CompletionOnceCallback,
    ) -> Error {
        {
            let mut helper = self.helper.borrow_mut();
            helper.completion_callback = Some(completion_callback);
            let iterator = helper.cache.borrow_mut().create_iterator();
            helper.iterator = Some(iterator);
        }

        // Any status other than OK (no entry), IO_PENDING, or FAILED works here.
        iterate_over_entries(
            &self.helper,
            EntryResult::make_error(ERR_CACHE_OPEN_FAILURE),
        );

        // The completion is always posted and never run directly.
        ERR_IO_PENDING
    }
}

/// `IterateOverEntries`. Checks the previous entry, and opens the next one
/// until the open is pending or the iteration is over.
fn iterate_over_entries(helper: &HelperRef, mut result: EntryResult) {
    while result.net_error() != ERR_IO_PENDING {
        // The entry of the previous iteration matches the condition: it is
        // doomed. The iterator is already one step forward, so it is not
        // invalidated. The previous entry is always closed, so it does not leak.
        let previous = helper.borrow_mut().previous_entry.take();
        if let Some(mut previous) = previous {
            let condition = Rc::clone(&helper.borrow().condition);
            if condition(previous.as_ref()) {
                previous.doom();
            }
            previous.close();
        }

        if result.net_error() == ERR_FAILED {
            // The iteration finished, or the cache can no longer be iterated
            // (for example because it was destroyed). Both are reported as OK.
            let (completion, queue) = {
                let mut state = helper.borrow_mut();
                (state.completion_callback.take(), state.queue.clone())
            };
            let Some(completion) = completion else {
                panic!("the completion callback must be set");
            };
            queue.post(move || completion(OK));
            // The helper is dropped with the last callback that holds it.
            let mut state = helper.borrow_mut();
            state.iterator = None;
            return;
        }

        let previous_entry = result.release_entry();
        helper.borrow_mut().previous_entry = previous_entry;

        let mut iterator = helper
            .borrow_mut()
            .iterator
            .take()
            .expect("the iterator is created before the iteration starts");
        let next_helper = Rc::clone(helper);
        result = iterator.open_next_entry(Box::new(move |next| {
            iterate_over_entries(&next_helper, next);
        }));
        helper.borrow_mut().iterator = Some(iterator);
    }
}
