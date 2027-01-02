// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/ash/printing/history/print_job_history_cleaner.{h,cc}.
//!
//! The cleaner removes print jobs that are older than the expiration period of
//! the `printing.print_job_history_expiration_period` pref.
//!
//! ## Differences from the C++
//!
//! - `base::DefaultClock::GetInstance()` has no counterpart in this workspace.
//!   The clock is passed to [`PrintJobHistoryCleaner::new`]. Tests pass the
//!   clock of their [`TaskQueue`].
//! - `SequencedTaskRunner::GetCurrentDefault()->PostTask` is
//!   [`TaskQueue::post`] of the queue that the caller passes in.
//! - The database is shared as `Rc<RefCell<dyn PrintJobDatabase>>`, because its
//!   methods take `&mut self`. Its callbacks are posted to the task queue. A
//!   database that runs its callback inside the call would otherwise find the
//!   database already borrowed when the cleaner uses it again.
//! - The C++ `WeakPtr` of each callback is a `Weak` of the cleaner's state. A
//!   callback whose cleaner was dropped is dropped without running.
//! - `base::Time::FromMillisecondsSinceUnixEpoch` is `UNIX_EPOCH` plus the
//!   milliseconds.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chrome_browser_s23::print_job_database::PrintJobDatabase;
use chrome_browser_s23::print_job_info::PrintJobInfo;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_prefs_s2::pref_service::{PrefInitializationStatus, PrefService};

/// The default amount of time the metadata of completed print jobs is stored on
/// the device, in days.
pub const DEFAULT_PRINT_JOB_HISTORY_EXPIRATION_PERIOD_DAYS: i32 = 90;

/// The value of the "PrintJobHistoryExpiration" policy that stores the history
/// indefinitely.
const PRINT_JOB_HISTORY_INDEFINITE: i32 = -1;

/// `IsCompletionTimeExpired()`.
fn is_completion_time_expired(
    completion_time: Time,
    now: Time,
    print_job_history_expiration_period: TimeDelta,
) -> bool {
    completion_time + print_job_history_expiration_period < now
}

/// The state that the cleaner shares with its callbacks.
struct Inner {
    print_job_database: Rc<RefCell<dyn PrintJobDatabase>>,
    pref_service: Rc<PrefService>,
    task_queue: TaskQueue,
    clock: RefCell<Rc<dyn Clock>>,
    /// The completion time of the oldest print job in the database, or the
    /// time of the last cleanup.
    oldest_print_job_completion_time: Cell<Time>,
}

/// `PrintJobHistoryCleaner`.
pub struct PrintJobHistoryCleaner {
    inner: Rc<Inner>,
}

impl PrintJobHistoryCleaner {
    /// `PrintJobHistoryCleaner(PrintJobDatabase*, PrefService*)`. `clock` is the
    /// clock that the C++ takes from `base::DefaultClock`.
    pub fn new(
        print_job_database: Rc<RefCell<dyn PrintJobDatabase>>,
        pref_service: Rc<PrefService>,
        task_queue: TaskQueue,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                print_job_database,
                pref_service,
                task_queue,
                clock: RefCell::new(clock),
                oldest_print_job_completion_time: Cell::new(Time::default()),
            }),
        }
    }

    /// `CleanUp(base::OnceClosure)`. Removes the expired print jobs from the
    /// database, then runs `callback`.
    pub fn clean_up(&self, callback: Box<dyn FnOnce()>) {
        if self.inner.is_pref_service_initialized() {
            self.inner.on_pref_service_initialized(callback, true);
            return;
        }
        // Run `callback` when the pref service is initialized.
        let weak: Weak<Inner> = Rc::downgrade(&self.inner);
        self.inner
            .pref_service
            .add_pref_init_observer(Box::new(move |success| {
                if let Some(inner) = weak.upgrade() {
                    inner.on_pref_service_initialized(callback, success);
                }
            }));
    }

    /// `SetClockForTesting(const base::Clock*)`.
    pub fn set_clock_for_testing(&self, clock: Rc<dyn Clock>) {
        *self.inner.clock.borrow_mut() = clock;
    }
}

impl Inner {
    /// `IsPrefServiceInitialized()`.
    fn is_pref_service_initialized(&self) -> bool {
        self.pref_service
            .get_all_pref_stores_initialization_status()
            != PrefInitializationStatus::Waiting
    }

    /// The expiration period of the pref, in days.
    fn expiration_period_days(&self) -> i32 {
        self.pref_service
            .get_integer(ash_constants_s2::ash_pref_names::PRINT_JOB_HISTORY_EXPIRATION_PERIOD)
    }

    fn now(&self) -> Time {
        let clock = self.clock.borrow().clone();
        clock.now()
    }

    /// `PostTask(FROM_HERE, callback)`.
    fn post(&self, callback: Box<dyn FnOnce()>) {
        let _ = self.task_queue.post(callback);
    }

    /// `OnPrefServiceInitialized(callback, success)`.
    fn on_pref_service_initialized(self: &Rc<Self>, callback: Box<dyn FnOnce()>, success: bool) {
        let expiration_period = self.expiration_period_days();
        // We don't want to run the cleanup if there are no expired print jobs.
        // The order of the checks is the order of the C++ code, and it decides
        // whether the database is asked for `is_initialized`.
        let run_cleanup = success
            && self.print_job_database.borrow_mut().is_initialized()
            && expiration_period != PRINT_JOB_HISTORY_INDEFINITE
            && is_completion_time_expired(
                self.oldest_print_job_completion_time.get(),
                self.now(),
                TimeDelta::from_days(i64::from(expiration_period)),
            );
        if !run_cleanup {
            self.post(callback);
            return;
        }

        let weak = Rc::downgrade(self);
        let queue = self.task_queue.clone();
        self.print_job_database
            .borrow_mut()
            .get_print_jobs(Box::new(move |success, print_job_infos| {
                // The database may call this while it is borrowed. The work
                // is posted, so that the database is free again.
                queue.post(move || {
                    if let Some(inner) = weak.upgrade() {
                        inner.on_print_jobs_retrieved(callback, success, print_job_infos);
                    }
                });
            }));
    }

    /// `OnPrintJobsRetrieved(callback, success, print_job_infos)`.
    fn on_print_jobs_retrieved(
        self: &Rc<Self>,
        callback: Box<dyn FnOnce()>,
        success: bool,
        print_job_infos: Vec<PrintJobInfo>,
    ) {
        if !success {
            self.post(callback);
            return;
        }

        let mut print_job_ids_to_remove: Vec<String> = Vec::new();
        let print_job_history_expiration_period =
            TimeDelta::from_days(i64::from(self.expiration_period_days()));
        let now = self.now();
        self.oldest_print_job_completion_time.set(now);
        for print_job_info in &print_job_infos {
            let completion_time =
                Time::UNIX_EPOCH + TimeDelta::from_millis(print_job_info.completion_time);
            if is_completion_time_expired(completion_time, now, print_job_history_expiration_period)
            {
                print_job_ids_to_remove.push(print_job_info.id.clone());
            } else if completion_time < self.oldest_print_job_completion_time.get() {
                self.oldest_print_job_completion_time.set(completion_time);
            }
        }

        let weak = Rc::downgrade(self);
        self.print_job_database.borrow_mut().delete_print_jobs(
            &print_job_ids_to_remove,
            Box::new(move |success| {
                if let Some(inner) = weak.upgrade() {
                    inner.on_print_jobs_deleted(callback, success);
                }
            }),
        );
    }

    /// `OnPrintJobsDeleted(callback, success)`. The result is not used.
    fn on_print_jobs_deleted(&self, callback: Box<dyn FnOnce()>, _success: bool) {
        self.post(callback);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use ash_constants_s2::ash_pref_names::PRINT_JOB_HISTORY_EXPIRATION_PERIOD;
    use chrome_browser_s23::print_job_database::{
        DeletePrintJobsCallback, GetPrintJobsCallback, InitializeCallback, PrintJobDatabase,
        SavePrintJobCallback,
    };
    use chrome_browser_s23::print_job_info::PrintJobInfo;
    use chromium_base::observers::ObserverList;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::{Clock, TimeDelta};
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service::PrefService;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    use super::{PrintJobHistoryCleaner, DEFAULT_PRINT_JOB_HISTORY_EXPIRATION_PERIOD_DAYS};

    const ID1: &str = "id1";
    const ID2: &str = "id2";

    /// `TestPrintJobDatabase` of `test_print_job_database.cc`. Jobs are kept by
    /// id, so they come back in the order of their ids.
    #[derive(Default)]
    struct TestPrintJobDatabase {
        database: BTreeMap<String, PrintJobInfo>,
    }

    impl PrintJobDatabase for TestPrintJobDatabase {
        fn initialize(&mut self, callback: InitializeCallback) {
            callback(true);
        }

        fn is_initialized(&mut self) -> bool {
            true
        }

        fn save_print_job(
            &mut self,
            print_job_info: &PrintJobInfo,
            callback: SavePrintJobCallback,
        ) {
            self.database
                .insert(print_job_info.id.clone(), print_job_info.clone());
            callback(true);
        }

        fn delete_print_jobs(&mut self, ids: &[String], callback: DeletePrintJobsCallback) {
            for id in ids {
                self.database.remove(id);
            }
            callback(true);
        }

        fn clear(&mut self, callback: DeletePrintJobsCallback) {
            self.database.clear();
            callback(true);
        }

        fn get_print_jobs(&mut self, callback: GetPrintJobsCallback) {
            let entries = self.database.values().cloned().collect();
            callback(true, entries);
        }
    }

    /// A user pref store that keeps its values in memory, and is always loaded.
    /// It is the store that `TestingPrefServiceSimple` has in C++. This copy is
    /// of `MemoryPrefStore` in `components-prefs-s2`, which is private there.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: RefCell<Dict>,
        observers: ObserverList<dyn PrefStoreObserver>,
    }

    impl PrefStore for MemoryPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }

        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }

        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, key: &str, _flags: u32) {
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for MemoryPrefStore {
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

    /// `ConstructPrintJobInfo()`. The completion time is in milliseconds since
    /// the Unix epoch.
    fn construct_print_job_info(
        id: &str,
        completion_time: chromium_base::time::Time,
    ) -> PrintJobInfo {
        PrintJobInfo {
            id: id.to_string(),
            completion_time: (completion_time - chromium_base::time::Time::UNIX_EPOCH).in_millis(),
            ..Default::default()
        }
    }

    struct Harness {
        queue: TaskQueue,
        database: Rc<RefCell<TestPrintJobDatabase>>,
        prefs: Rc<PrefService>,
        cleaner: PrintJobHistoryCleaner,
    }

    impl Harness {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let database = Rc::new(RefCell::new(TestPrintJobDatabase::default()));
            // The test preferences are initialized, as `SetInitializationCompleted`
            // makes them in C++.
            // `PrintJobHistoryService::RegisterProfilePrefs`.
            let registry = Rc::new(PrefRegistry::new());
            registry.register_preference(
                PRINT_JOB_HISTORY_EXPIRATION_PERIOD,
                Value::Int(DEFAULT_PRINT_JOB_HISTORY_EXPIRATION_PERIOD_DAYS),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
            let mut factory = PrefServiceFactory::default();
            factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
            let prefs = factory.create(registry);
            let database_dyn: Rc<RefCell<dyn PrintJobDatabase>> = database.clone();
            let cleaner = PrintJobHistoryCleaner::new(
                database_dyn,
                Rc::clone(&prefs),
                queue.clone(),
                Rc::new(queue.clone()),
            );
            Self {
                queue,
                database,
                prefs,
                cleaner,
            }
        }

        fn now(&self) -> chromium_base::time::Time {
            self.queue.now()
        }

        fn fast_forward_by(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }

        fn save_print_job(&self, print_job_info: &PrintJobInfo) {
            let result = Rc::new(Cell::new(None));
            let writer = Rc::clone(&result);
            self.database.borrow_mut().save_print_job(
                print_job_info,
                Box::new(move |success| writer.set(Some(success))),
            );
            assert_eq!(result.get(), Some(true));
        }

        fn get_print_jobs(&self) -> Vec<PrintJobInfo> {
            let result = Rc::new(RefCell::new(None));
            let writer = Rc::clone(&result);
            self.database
                .borrow_mut()
                .get_print_jobs(Box::new(move |success, entries| {
                    assert!(success);
                    *writer.borrow_mut() = Some(entries);
                }));
            let entries = result.borrow_mut().take();
            entries.unwrap_or_default()
        }

        /// Runs `CleanUp()` and the tasks that it posts, and returns whether the
        /// callback ran.
        fn clean_up(&self) -> bool {
            let ran = Rc::new(Cell::new(false));
            let flag = Rc::clone(&ran);
            self.cleaner.clean_up(Box::new(move || flag.set(true)));
            self.queue.run_until_idle();
            ran.get()
        }

        fn set_expiration_period(&self, days: i32) {
            self.prefs
                .set_integer(PRINT_JOB_HISTORY_EXPIRATION_PERIOD, days);
        }
    }

    #[test]
    fn clean_expired_print_jobs() {
        let h = Harness::new();
        // Set expiration period to 1 day.
        h.set_expiration_period(1);
        h.fast_forward_by(TimeDelta::from_days(300));

        let print_job_info1 = construct_print_job_info(ID1, h.now());
        h.save_print_job(&print_job_info1);

        h.fast_forward_by(TimeDelta::from_days(1));
        let print_job_info2 = construct_print_job_info(ID2, h.now());
        h.save_print_job(&print_job_info2);

        h.fast_forward_by(TimeDelta::from_hours(12));
        assert!(h.clean_up());

        let entries = h.get_print_jobs();
        // CleanUp() should clear the first entry, which is expected to expire.
        assert_eq!(entries.len(), 1);
        assert_eq!(entries.first().map(|entry| entry.id.as_str()), Some(ID2));

        h.fast_forward_by(TimeDelta::from_days(1));
        assert!(h.clean_up());

        // The second entry is expected to be removed after the cleaner ran again.
        assert!(h.get_print_jobs().is_empty());
    }

    #[test]
    fn clean_expired_print_jobs_after_pref_changed() {
        let h = Harness::new();
        // Set expiration period to 3 days.
        h.set_expiration_period(3);
        h.fast_forward_by(TimeDelta::from_days(300));

        let print_job_info = construct_print_job_info(ID1, h.now());
        h.save_print_job(&print_job_info);

        h.fast_forward_by(TimeDelta::from_hours(36));
        assert!(h.clean_up());

        let entries = h.get_print_jobs();
        // CleanUp() shouldn't clear anything.
        assert_eq!(entries.len(), 1);
        assert_eq!(entries.first().map(|entry| entry.id.as_str()), Some(ID1));

        h.set_expiration_period(1);
        assert!(h.clean_up());

        // The entry is expected to be removed after the pref has changed.
        assert!(h.get_print_jobs().is_empty());
    }

    #[test]
    fn store_print_job_history_indefinite() {
        let h = Harness::new();
        // Set expiration period policy to store history indefinitely.
        h.set_expiration_period(-1);
        h.fast_forward_by(TimeDelta::from_days(300));

        let print_job_info1 = construct_print_job_info(ID1, h.now());
        h.save_print_job(&print_job_info1);

        h.fast_forward_by(TimeDelta::from_days(300));
        assert!(h.clean_up());

        let entries = h.get_print_jobs();
        // CleanUp() shouldn't clear anything, as the pref stores the history
        // indefinitely.
        assert_eq!(entries.len(), 1);
        assert_eq!(entries.first().map(|entry| entry.id.as_str()), Some(ID1));
    }
}
