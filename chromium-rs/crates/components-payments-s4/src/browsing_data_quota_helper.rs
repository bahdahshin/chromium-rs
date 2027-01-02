// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browsing_data/content/browsing_data_quota_helper.{h,cc}`.
//!
//! The C++ class is reference counted, and `BrowsingDataQuotaHelperDeleter`
//! destroys it on the IO thread. That thread is a trait here
//! ([`IoThreadTaskRunner`]), and the deleter posts the helper to it.
//!
//! The implementation of the trait is `BrowsingDataQuotaHelperImpl`, in
//! `browsing_data_quota_helper_impl.cc`, which no slice has. Its unit test
//! `browsing_data_quota_helper_unittest.cc` tests that class, so it is not
//! ported here.

use third_party_blink_s3::storage_key::StorageKey;

/// `BrowsingDataQuotaHelper::QuotaInfo`: the quota usage of one storage key.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct QuotaInfo {
    /// The storage key that the usage belongs to.
    pub storage_key: StorageKey,
    /// The temporary storage usage of the storage key, in bytes.
    pub usage: i64,
}

impl QuotaInfo {
    /// `QuotaInfo(storage_key)`: the usage is zero.
    pub fn new(storage_key: StorageKey) -> Self {
        Self {
            storage_key,
            usage: 0,
        }
    }

    /// `QuotaInfo(storage_key, usage)`.
    pub fn with_usage(storage_key: StorageKey, usage: i64) -> Self {
        Self { storage_key, usage }
    }
}

/// `BrowsingDataQuotaHelper::QuotaInfoArray`.
pub type QuotaInfoArray = Vec<QuotaInfo>;

/// `BrowsingDataQuotaHelper`: fetches and deletes the quota data of storage keys.
pub trait BrowsingDataQuotaHelper {
    /// Fetches the quota information. `callback` gets the result when the fetch
    /// is complete.
    fn start_fetching(&mut self, callback: Box<dyn FnOnce(QuotaInfoArray)>);

    /// Deletes the data of `storage_key`. `completed` is called when the deletion
    /// is complete.
    fn delete_storage_key_data(&mut self, storage_key: &StorageKey, completed: Box<dyn FnOnce()>);
}

/// The task runner of the IO thread, as `content::GetIOThreadTaskRunner`
/// gives it. Only `DeleteSoon` is used.
pub trait IoThreadTaskRunner {
    /// `SequencedTaskRunner::DeleteSoon`: drops `helper` on the IO thread, as a
    /// later task.
    fn delete_soon(&self, helper: Box<dyn BrowsingDataQuotaHelper>);
}

/// `BrowsingDataQuotaHelperDeleter`: the deleter of the reference counted
/// helper. It does not drop the helper on the calling thread.
pub struct BrowsingDataQuotaHelperDeleter;

impl BrowsingDataQuotaHelperDeleter {
    /// `BrowsingDataQuotaHelperDeleter::Destruct`: posts the deletion of
    /// `helper` to the IO thread.
    pub fn destruct(
        io_task_runner: &dyn IoThreadTaskRunner,
        helper: Box<dyn BrowsingDataQuotaHelper>,
    ) {
        io_task_runner.delete_soon(helper);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// A fake IO thread that records the helpers that it was asked to delete,
    /// and how many were deleted when the deletion ran.
    #[derive(Default)]
    struct FakeIoTaskRunner {
        posted: RefCell<Vec<Box<dyn BrowsingDataQuotaHelper>>>,
        delete_calls: Cell<u32>,
    }

    impl IoThreadTaskRunner for FakeIoTaskRunner {
        fn delete_soon(&self, helper: Box<dyn BrowsingDataQuotaHelper>) {
            self.delete_calls.set(self.delete_calls.get() + 1);
            self.posted.borrow_mut().push(helper);
        }
    }

    /// A helper that counts its drops, to show that the deletion is not run on
    /// the calling thread.
    struct DropCountingHelper {
        drops: Rc<Cell<u32>>,
    }

    impl BrowsingDataQuotaHelper for DropCountingHelper {
        fn start_fetching(&mut self, callback: Box<dyn FnOnce(QuotaInfoArray)>) {
            callback(Vec::new());
        }

        fn delete_storage_key_data(
            &mut self,
            _storage_key: &StorageKey,
            completed: Box<dyn FnOnce()>,
        ) {
            completed();
        }
    }

    impl Drop for DropCountingHelper {
        fn drop(&mut self) {
            self.drops.set(self.drops.get() + 1);
        }
    }

    #[test]
    fn destruct_posts_the_deletion_to_the_io_thread() {
        let runner = FakeIoTaskRunner::default();
        let drops = Rc::new(Cell::new(0));
        BrowsingDataQuotaHelperDeleter::destruct(
            &runner,
            Box::new(DropCountingHelper {
                drops: Rc::clone(&drops),
            }),
        );
        // The helper is posted, not dropped, on the calling thread.
        assert_eq!(runner.delete_calls.get(), 1);
        assert_eq!(runner.posted.borrow().len(), 1);
        assert_eq!(drops.get(), 0);
        // The IO thread drops it when the posted task runs.
        runner.posted.borrow_mut().clear();
        assert_eq!(drops.get(), 1);
    }

    #[test]
    fn quota_info_constructors_set_usage() {
        let key = StorageKey::default();
        assert_eq!(QuotaInfo::new(key.clone()).usage, 0);
        assert_eq!(QuotaInfo::with_usage(key, 42).usage, 42);
    }
}
