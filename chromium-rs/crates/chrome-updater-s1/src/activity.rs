// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/activity.h` and `activity.cc`.
//!
//! The C++ reads the files on the thread pool and posts the callback back to
//! the calling sequence. This port has no thread pool. It reads the files at
//! once, then posts the callback to the task queue it is given, so the callback
//! runs later on the same thread, as in C++.

use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_update_client_s1::activity_data_service::{
    ActiveIdsCallback, ActivityDataService as UpdateClientActivityDataService, DAYS_UNKNOWN,
};

use crate::activity_impl::{clear_active_bit, get_active_bit};
use crate::activity_impl_util_posix::ActivityUtilPosix;
use crate::updater_scope::UpdaterScope;

/// `updater::ActivityDataService`: the active bits of the apps, read from the
/// files of the home directories.
pub struct ActivityDataService {
    scope: UpdaterScope,
    util: Rc<dyn ActivityUtilPosix>,
    /// Where the callbacks are posted, so they run after the method returns.
    task_queue: TaskQueue,
}

impl ActivityDataService {
    /// `ActivityDataService(scope)`. `util` gives the home directories and the
    /// active files. `task_queue` is the sequence that the callbacks run on.
    pub fn new(
        scope: UpdaterScope,
        util: Rc<dyn ActivityUtilPosix>,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            scope,
            util,
            task_queue,
        }
    }

    /// Posts `callback` with `result` to the task queue. It runs when the queue
    /// runs, not inside the method that posts it.
    fn reply(&self, result: BTreeSet<String>, callback: ActiveIdsCallback) {
        self.task_queue.post(move || callback(&result));
    }
}

impl UpdateClientActivityDataService for ActivityDataService {
    fn get_active_bits(&self, ids: &[String], callback: ActiveIdsCallback) {
        let result: BTreeSet<String> = ids
            .iter()
            .filter(|id| get_active_bit(self.util.as_ref(), self.scope, id))
            .cloned()
            .collect();
        self.reply(result, callback);
    }

    fn get_and_clear_active_bits(&mut self, ids: &[String], callback: ActiveIdsCallback) {
        let mut result = BTreeSet::new();
        for id in ids {
            if get_active_bit(self.util.as_ref(), self.scope, id) {
                result.insert(id.clone());
            }
            clear_active_bit(self.util.as_ref(), self.scope, id);
        }
        self.reply(result, callback);
    }

    /// The updater does not report DaysSince data, only DateLast data.
    fn get_days_since_last_active(&self, _id: &str) -> i32 {
        DAYS_UNKNOWN
    }

    /// The updater does not report DaysSince data, only DateLast data.
    fn get_days_since_last_roll_call(&self, _id: &str) -> i32 {
        DAYS_UNKNOWN
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::activity_impl_util_posix::get_active_file;

    /// A util whose only home directory is `home`.
    struct TestUtil {
        home: PathBuf,
    }

    impl ActivityUtilPosix for TestUtil {
        fn get_home_dir_paths(&self, _scope: UpdaterScope) -> Vec<PathBuf> {
            vec![self.home.clone()]
        }

        fn get_active_file(&self, home_dir: &Path, id: &str) -> Option<PathBuf> {
            get_active_file(home_dir, id)
        }
    }

    /// Creates a home directory with an active file for `app1` only.
    fn make_home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!(
            "chrome-updater-s1-activity-service-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&home);
        let actives =
            get_active_file(&home, "app1").and_then(|path| path.parent().map(Path::to_path_buf));
        assert!(actives.is_some_and(|dir| fs::create_dir_all(dir).is_ok()));
        assert!(fs::write(get_active_file(&home, "app1").unwrap_or_default(), b"").is_ok());
        home
    }

    fn collecting_callback(out: &Rc<RefCell<Option<BTreeSet<String>>>>) -> ActiveIdsCallback {
        let out = out.clone();
        Box::new(move |ids: &BTreeSet<String>| {
            *out.borrow_mut() = Some(ids.clone());
        })
    }

    #[test]
    fn get_active_bits_posts_the_callback() {
        let home = make_home("get_active_bits");
        let queue = TaskQueue::default();
        let service = ActivityDataService::new(
            UpdaterScope::User,
            Rc::new(TestUtil { home: home.clone() }),
            queue.clone(),
        );
        let out = Rc::new(RefCell::new(None));
        let ids = vec!["app1".to_owned(), "app2".to_owned()];
        service.get_active_bits(&ids, collecting_callback(&out));
        // The callback is posted, so it has not run yet.
        assert!(out.borrow().is_none());
        queue.run_until_idle();
        let expected: BTreeSet<String> = ["app1".to_owned()].into_iter().collect();
        assert_eq!(*out.borrow(), Some(expected));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn get_and_clear_active_bits_clears_and_posts_the_callback() {
        let home = make_home("get_and_clear");
        let queue = TaskQueue::default();
        let mut service = ActivityDataService::new(
            UpdaterScope::User,
            Rc::new(TestUtil { home: home.clone() }),
            queue.clone(),
        );
        let out = Rc::new(RefCell::new(None));
        let ids = vec!["app1".to_owned()];
        service.get_and_clear_active_bits(&ids, collecting_callback(&out));
        let active_file = get_active_file(&home, "app1").unwrap_or_default();
        assert!(!active_file.exists());
        assert!(out.borrow().is_none());
        queue.run_until_idle();
        let expected: BTreeSet<String> = ["app1".to_owned()].into_iter().collect();
        assert_eq!(*out.borrow(), Some(expected));
        let _ = fs::remove_dir_all(&home);
    }
}
