// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `PersistentPrefStore`, from `components/prefs/persistent_pref_store.h`.

use crate::pref_filter::PrefFilter;
use crate::writeable_pref_store::WriteablePrefStore;
use chromium_base::task::TaskQueue;
use std::cell::RefCell;
use std::rc::Rc;

/// Why reading the preferences failed. The values match the C++ enum, since
/// they are recorded in a histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum PrefReadError {
    None = 0,
    JsonParse = 1,
    JsonType = 2,
    AccessDenied = 3,
    FileOther = 4,
    FileLocked = 5,
    NoFile = 6,
    JsonRepeat = 7,
    // 8 is deprecated.
    FileNotSpecified = 9,
    /// `ReadPrefs()` could not finish synchronously and waits for a task.
    AsynchronousTaskIncomplete = 10,
}

/// `PersistentPrefStore::ReadErrorDelegate`.
pub trait ReadErrorDelegate {
    fn on_error(&self, error: PrefReadError);
}

/// A `WriteablePrefStore` that is saved to storage.
pub trait PersistentPrefStore: WriteablePrefStore {
    /// Whether changes are kept in memory only, as after some read errors.
    fn read_only(&self) -> bool;

    /// The read error. Only valid once `is_initialization_complete()`.
    fn get_read_error(&self) -> PrefReadError;

    /// Reads the preferences from storage. Observers are notified with
    /// `on_initialization_completed` when done.
    fn read_prefs(&self) -> PrefReadError;

    /// Reads the preferences asynchronously. `error_delegate`, if any, is
    /// called on a read error.
    fn read_prefs_async(&self, error_delegate: Option<Box<dyn ReadErrorDelegate>>);

    /// Writes pending changes to storage.
    ///
    /// `reply_callback` runs later, on the current sequence, once the
    /// changes are written. `synchronous_done_callback` runs as soon as the
    /// writes finish, wherever that is.
    ///
    /// This default has no disk writes, so it runs `synchronous_done_callback`
    /// now and posts `reply_callback` to `task_queue`.
    fn commit_pending_write(
        &self,
        reply_callback: Option<Box<dyn FnOnce()>>,
        synchronous_done_callback: Option<Box<dyn FnOnce()>>,
        task_queue: &TaskQueue,
    ) {
        if let Some(done) = synchronous_done_callback {
            done();
        }
        if let Some(reply) = reply_callback {
            task_queue.post(reply);
        }
    }

    /// Schedules a write if lossy data is pending and no write is scheduled.
    /// Unlike `commit_pending_write`, this does not write right away.
    fn schedule_pending_lossy_writes(&self);

    /// Cleans preference data that may have been saved outside the store.
    fn on_store_deletion_from_disk(&self);

    /// Whether this store is only in memory. Default: no.
    fn is_in_memory_pref_store(&self) -> bool {
        false
    }

    /// Whether a read error delegate is held, even if null in C++ terms.
    fn has_read_error_delegate(&self) -> bool;

    /// The filter of this store, if it has one.
    fn get_filter(&self) -> Option<Rc<RefCell<dyn PrefFilter>>> {
        None
    }

    /// The default store filter used by `SegregatedPrefStore`. Default: none.
    fn get_default_store_filter(&self) -> Option<Rc<RefCell<dyn PrefFilter>>> {
        None
    }

    /// The selected store filter used by `SegregatedPrefStore`. Default: none.
    fn get_selected_store_filter(&self) -> Option<Rc<RefCell<dyn PrefFilter>>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pref_store::PrefStore;
    use crate::writeable_pref_store::DEFAULT_PREF_WRITE_FLAGS;
    use crate::Dict;
    use crate::Value;
    use std::cell::Cell;
    use std::collections::BTreeSet;

    /// A store that keeps nothing and has no disk.
    struct Stub;

    impl PrefStore for Stub {
        fn get_value(&self, _key: &str) -> Option<Value> {
            None
        }
        fn get_values(&self) -> Dict {
            Dict::new()
        }
    }

    impl WriteablePrefStore for Stub {
        fn set_value(&self, _key: &str, _value: Value, _flags: u32) {}
        fn remove_value(&self, _key: &str, _flags: u32) {}
        fn get_mutable_value(&self, _key: &str, _visit: &mut dyn FnMut(&mut Value)) -> bool {
            false
        }
        fn report_value_changed(&self, _key: &str, _flags: u32) {}
        fn set_value_silently(&self, _key: &str, _value: Value, _flags: u32) {}
        fn remove_values_by_prefix_silently(&self, _prefix: &str) {}
    }

    impl PersistentPrefStore for Stub {
        fn read_only(&self) -> bool {
            false
        }
        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }
        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }
        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}
        fn schedule_pending_lossy_writes(&self) {}
        fn on_store_deletion_from_disk(&self) {}
        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    #[test]
    fn commit_runs_synchronous_callback_now_and_reply_later() {
        let queue = TaskQueue::default();
        let log = Rc::new(RefCell::new(Vec::new()));
        let reply_log = log.clone();
        let done_log = log.clone();
        Stub.commit_pending_write(
            Some(Box::new(move || reply_log.borrow_mut().push("reply"))),
            Some(Box::new(move || done_log.borrow_mut().push("done"))),
            &queue,
        );
        assert_eq!(vec!["done"], *log.borrow());
        queue.run_until_idle();
        assert_eq!(vec!["done", "reply"], *log.borrow());
    }

    #[test]
    fn defaults_have_no_filter_and_are_not_in_memory() {
        assert!(!Stub.is_in_memory_pref_store());
        assert!(Stub.get_filter().is_none());
        assert!(Stub.get_default_store_filter().is_none());
        assert!(Stub.get_selected_store_filter().is_none());
    }

    #[test]
    fn sub_values_default_to_reporting_the_whole_value() {
        struct Counting(Cell<u32>);
        impl PrefStore for Counting {
            fn get_value(&self, _key: &str) -> Option<Value> {
                None
            }
            fn get_values(&self) -> Dict {
                Dict::new()
            }
        }
        impl WriteablePrefStore for Counting {
            fn set_value(&self, _: &str, _: Value, _: u32) {}
            fn remove_value(&self, _: &str, _: u32) {}
            fn get_mutable_value(&self, _: &str, _: &mut dyn FnMut(&mut Value)) -> bool {
                false
            }
            fn report_value_changed(&self, _: &str, _: u32) {
                self.0.set(self.0.get() + 1);
            }
            fn set_value_silently(&self, _: &str, _: Value, _: u32) {}
            fn remove_values_by_prefix_silently(&self, _: &str) {}
        }
        let store = Counting(Cell::new(0));
        let paths = BTreeSet::from([vec!["a".to_string()]]);
        store.report_sub_values_changed("k", &paths, DEFAULT_PREF_WRITE_FLAGS);
        assert_eq!(1, store.0.get());
    }
}
