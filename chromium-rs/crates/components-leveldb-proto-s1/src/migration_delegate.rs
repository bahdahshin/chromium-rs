// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/internal/migration_delegate.{h,cc}`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

use crate::leveldb_database::{KeyValueMap, KeyValueVector, KeyVector};
use crate::unique_proto_database::UniqueProtoDatabase;

/// `MigrationDelegate::MigrationCallback`.
pub type MigrationCallback = Box<dyn FnOnce(bool)>;

/// Small class that strictly performs the migration functionality of
/// SharedProtoDatabase.
///
/// The C++ callbacks are bound to a weak pointer to the delegate. Here the
/// delegate holds a token, and the callbacks hold a `Weak` to it. A callback
/// that runs after the delegate is dropped does nothing, and its callback is
/// dropped without running, as a `WeakPtr` does in C++.
pub struct MigrationDelegate {
    alive: Rc<()>,
}

impl Default for MigrationDelegate {
    fn default() -> Self {
        Self::new()
    }
}

impl MigrationDelegate {
    /// `MigrationDelegate()`.
    pub fn new() -> Self {
        Self { alive: Rc::new(()) }
    }

    /// `DoMigration`: copies the keys and entries of `from` to `to`, and calls
    /// `callback` with whether it worked.
    pub fn do_migration(
        &self,
        from: &mut UniqueProtoDatabase,
        to: Rc<RefCell<UniqueProtoDatabase>>,
        callback: MigrationCallback,
    ) {
        let alive = Rc::downgrade(&self.alive);
        let queue = from.task_runner().clone();
        from.load_keys_and_entries(Box::new(move |success, keys_entries| {
            on_load_keys_and_entries(alive, queue, callback, to, success, keys_entries);
        }));
    }
}

/// `OnLoadKeysAndEntries`.
fn on_load_keys_and_entries(
    alive: Weak<()>,
    queue: TaskQueue,
    callback: MigrationCallback,
    to: Rc<RefCell<UniqueProtoDatabase>>,
    success: bool,
    keys_entries: Option<KeyValueMap>,
) {
    if alive.upgrade().is_none() {
        return;
    }
    // The C++ code dereferences `keys_entries` after a success. Here a success
    // without the entries is a failure, so no empty migration is reported as
    // done.
    let keys_entries = match (success, keys_entries) {
        (true, Some(keys_entries)) => keys_entries,
        _ => {
            queue.post(move || callback(false));
            return;
        }
    };
    // Convert the map into the pairs that UpdateEntries takes. The pairs keep
    // the map's key order.
    let entries: KeyValueVector = keys_entries.into_iter().collect();

    // Save the entries in `to`. The borrow ends before the callback is made.
    to.borrow().update_entries(
        entries,
        KeyVector::new(),
        Box::new(move |success| on_update_entries(alive, queue, callback, success)),
    );
}

/// `OnUpdateEntries`.
fn on_update_entries(
    alive: Weak<()>,
    queue: TaskQueue,
    callback: MigrationCallback,
    success: bool,
) {
    if alive.upgrade().is_none() {
        return;
    }
    queue.post(move || callback(success));
    // The C++ code does not check that the entries match after a
    // successful update, and this port does not either.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leveldb::MemoryEnv;
    use crate::leveldb::Options;
    use crate::leveldb_database::DbContext;
    use chromium_base::feature::FeatureList;
    use std::cell::Cell;
    use std::path::PathBuf;

    fn context(env: Rc<MemoryEnv>) -> DbContext {
        DbContext {
            env,
            features: FeatureList::default(),
        }
    }

    fn open_db(
        queue: &TaskQueue,
        env: Rc<MemoryEnv>,
        dir: &str,
    ) -> Rc<RefCell<UniqueProtoDatabase>> {
        let mut db = UniqueProtoDatabase::with_directory(
            PathBuf::from(dir),
            Options {
                create_if_missing: true,
                ..Options::default()
            },
            queue.clone(),
            context(env),
        );
        let opened = Rc::new(Cell::new(false));
        let flag = opened.clone();
        db.init(
            "Test",
            Box::new(move |status| {
                flag.set(status == components_history_s1::proto_database::InitStatus::Ok);
            }),
        );
        queue.run_until_idle();
        assert!(opened.get());
        Rc::new(RefCell::new(db))
    }

    #[test]
    fn migration_copies_every_entry_and_reports_success() {
        let queue = TaskQueue::default();
        let env = Rc::new(MemoryEnv::default());
        let from = open_db(&queue, env.clone(), "/from");
        let to = open_db(&queue, env.clone(), "/to");

        let seeded = Rc::new(Cell::new(false));
        let seeded_in = seeded.clone();
        from.borrow().update_entries(
            vec![
                (b"b".to_vec(), b"2".to_vec()),
                (b"a".to_vec(), b"1".to_vec()),
            ],
            Vec::new(),
            Box::new(move |ok| seeded_in.set(ok)),
        );
        queue.run_until_idle();
        assert!(seeded.get());

        let saved = Rc::new(Cell::new(false));

        let delegate = MigrationDelegate::new();
        let done = saved.clone();
        delegate.do_migration(
            &mut from.borrow_mut(),
            to.clone(),
            Box::new(move |ok| done.set(ok)),
        );
        queue.run_until_idle();
        assert!(saved.get());

        let loaded = Rc::new(RefCell::new(Vec::new()));
        let loaded_in = loaded.clone();
        to.borrow().load_entries(Box::new(move |ok, entries| {
            assert!(ok);
            loaded_in.borrow_mut().extend(entries.unwrap_or_default());
        }));
        queue.run_until_idle();
        assert_eq!(*loaded.borrow(), vec![b"1".to_vec(), b"2".to_vec()]);
    }

    #[test]
    fn callback_is_not_run_after_the_delegate_is_dropped() {
        let queue = TaskQueue::default();
        let env = Rc::new(MemoryEnv::default());
        let from = open_db(&queue, env.clone(), "/from");
        let to = open_db(&queue, env, "/to");
        let ran = Rc::new(Cell::new(false));
        let ran_in = ran.clone();
        {
            let delegate = MigrationDelegate::new();
            delegate.do_migration(
                &mut from.borrow_mut(),
                to,
                Box::new(move |_| ran_in.set(true)),
            );
        }
        queue.run_until_idle();
        assert!(!ran.get());
    }
}
