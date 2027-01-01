// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/dbus/missive/history_tracker.h` and `.cc`.
//!
//! The tracker keeps the health data of the reporting client, and the
//! observers of that data. The C++ runs every call on a sequenced task runner.
//! Here the runner is a [`TaskQueue`], which runs its tasks on the thread that
//! runs the queue. The tracker of each thread is returned by [`HistoryTracker::get`].
//!
//! Observers are kept as `Weak` references, as `base::CheckedObserver` does:
//! an observer that has been dropped is skipped.

use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::reporting::proto::synced::health::ERPHealthData;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Observer of the health data. Called after every change of the data.
pub trait HistoryTrackerObserver {
    fn on_new_data(&self, data: &ERPHealthData);
}

thread_local! {
    static TRACKER: Rc<HistoryTracker> = Rc::new(HistoryTracker::new(TaskQueue::default()));
}

/// Asynchronous container for health tracking data. Attached to ReportClient,
/// accessed and modified on certain dBus calls.
pub struct HistoryTracker {
    sequenced_task_runner: TaskQueue,
    debug_state: AtomicBool,
    data: Rc<RefCell<ERPHealthData>>,
    observers: Rc<ObserverList<dyn HistoryTrackerObserver>>,
}

impl HistoryTracker {
    /// The constructor of the C++ class, which the singleton accessor calls.
    fn new(sequenced_task_runner: TaskQueue) -> Self {
        Self {
            sequenced_task_runner,
            debug_state: AtomicBool::new(false),
            data: Rc::new(RefCell::new(ERPHealthData::default())),
            observers: Rc::new(ObserverList::default()),
        }
    }

    /// Singleton of the current thread.
    pub fn get() -> Rc<HistoryTracker> {
        TRACKER.with(Rc::clone)
    }

    /// The task queue on which every call of this tracker runs.
    pub fn task_runner(&self) -> &TaskQueue {
        &self.sequenced_task_runner
    }

    /// Adds `observer`. The observer is added by a task on the queue.
    pub fn add_observer(&self, observer: &Rc<dyn HistoryTrackerObserver>) {
        let observers = Rc::clone(&self.observers);
        let observer = Rc::clone(observer);
        self.sequenced_task_runner
            .post(move || observers.add(&observer));
    }

    /// Removes `observer`. The observer is removed by a task on the queue.
    pub fn remove_observer(&self, observer: &Rc<dyn HistoryTrackerObserver>) {
        let observers = Rc::clone(&self.observers);
        let observer = Rc::clone(observer);
        self.sequenced_task_runner
            .post(move || observers.remove(&observer));
    }

    pub fn debug_state(&self) -> bool {
        self.debug_state.load(Ordering::SeqCst)
    }

    pub fn set_debug_state(&self, state: bool) {
        // The C++ logs a warning when the state changes. Logging is left out.
        self.debug_state.swap(state, Ordering::SeqCst);
    }

    /// Passes a copy of the data to `cb`. The copy is made and `cb` is run by a
    /// task on the queue. On one thread the reply is therefore run by this
    /// queue, not by the caller's sequence.
    pub fn retrieve_data(&self, cb: impl FnOnce(&ERPHealthData) + 'static) {
        let data = Rc::clone(&self.data);
        self.sequenced_task_runner.post(move || {
            let copy = data.borrow().clone();
            cb(&copy);
        });
    }

    /// Replaces the data, and then calls every observer with the new data. `cb`
    /// runs after that, in the same task.
    pub fn set_data(&self, data: ERPHealthData, cb: impl FnOnce() + 'static) {
        let stored = Rc::clone(&self.data);
        let observers = Rc::clone(&self.observers);
        self.sequenced_task_runner.post(move || {
            *stored.borrow_mut() = data;
            // No borrow of the data is held while the observers run.
            let current = stored.borrow().clone();
            observers.notify(|observer| observer.on_new_data(&current));
            cb();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::reporting::proto::synced::health::{
        EnqueueRecordCall, HealthDataHistory, HealthDataHistory_RecordOneof,
        UploadEncryptedRecordCall, UploadGapItem, UploadItem, UploadItem_ItemOneof,
        UploadRecordItem,
    };
    use chromium_proto::components::reporting::proto::synced::record_constants::{
        Destination, Priority,
    };
    use chromium_proto::wire::Message;
    use std::cell::Cell;

    /// Counts the calls of `on_new_data`.
    #[derive(Default)]
    struct CountingObserver {
        calls: Cell<u32>,
    }

    impl HistoryTrackerObserver for CountingObserver {
        fn on_new_data(&self, _data: &ERPHealthData) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    fn as_observer(observer: &Rc<CountingObserver>) -> Rc<dyn HistoryTrackerObserver> {
        Rc::clone(observer) as Rc<dyn HistoryTrackerObserver>
    }

    fn set_data_and_run(tracker: &HistoryTracker, data: ERPHealthData) {
        let done = Rc::new(Cell::new(false));
        let flag = Rc::clone(&done);
        tracker.set_data(data, move || flag.set(true));
        tracker.task_runner().run_until_idle();
        assert!(done.get());
    }

    #[test]
    fn debug_state_test() {
        let tracker = HistoryTracker::get();
        // False by default.
        assert!(!tracker.debug_state());
        // Enable and check.
        tracker.set_debug_state(true);
        assert!(tracker.debug_state());
        // Disable and check.
        tracker.set_debug_state(false);
        assert!(!tracker.debug_state());
    }

    #[test]
    fn collect_history_test() {
        let tracker = HistoryTracker::get();
        let data = ERPHealthData {
            history: vec![
                HealthDataHistory {
                    record: Some(HealthDataHistory_RecordOneof::EnqueueRecordCall(
                        EnqueueRecordCall {
                            priority: Some(Priority::FAST_BATCH),
                            destination: Some(Destination::HEARTBEAT_EVENTS),
                            ..Default::default()
                        },
                    )),
                    ..Default::default()
                },
                HealthDataHistory {
                    record: Some(HealthDataHistory_RecordOneof::UploadEncryptedRecordCall(
                        UploadEncryptedRecordCall {
                            items: vec![
                                UploadItem {
                                    item: Some(UploadItem_ItemOneof::Record(
                                        UploadRecordItem::default(),
                                    )),
                                    ..Default::default()
                                },
                                UploadItem {
                                    item: Some(UploadItem_ItemOneof::Gap(UploadGapItem::default())),
                                    ..Default::default()
                                },
                            ],
                            upload_reason: Some("PERIODIC".to_owned()),
                            priority: Some(Priority::SLOW_BATCH),
                            ..Default::default()
                        },
                    )),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let expected_result = data.encode();

        set_data_and_run(&tracker, data);

        let received = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&received);
        tracker.retrieve_data(move |data| *sink.borrow_mut() = Some(data.encode()));
        tracker.task_runner().run_until_idle();
        assert_eq!(
            received.borrow().as_deref(),
            Some(expected_result.as_slice())
        );
    }

    #[test]
    fn observers_test() {
        let tracker = HistoryTracker::get();
        let observer1 = Rc::new(CountingObserver::default());
        let observer2 = Rc::new(CountingObserver::default());
        let observer3 = Rc::new(CountingObserver::default());
        let dyn1 = as_observer(&observer1);
        let dyn2 = as_observer(&observer2);
        let dyn3 = as_observer(&observer3);

        tracker.add_observer(&dyn1);
        tracker.task_runner().run_until_idle();
        set_data_and_run(&tracker, ERPHealthData::default());
        assert_eq!(
            (
                observer1.calls.get(),
                observer2.calls.get(),
                observer3.calls.get()
            ),
            (1, 0, 0)
        );

        tracker.add_observer(&dyn2);
        tracker.add_observer(&dyn3);
        tracker.task_runner().run_until_idle();
        set_data_and_run(&tracker, ERPHealthData::default());
        assert_eq!(
            (
                observer1.calls.get(),
                observer2.calls.get(),
                observer3.calls.get()
            ),
            (2, 1, 1)
        );

        tracker.remove_observer(&dyn2);
        tracker.task_runner().run_until_idle();
        set_data_and_run(&tracker, ERPHealthData::default());
        assert_eq!(
            (
                observer1.calls.get(),
                observer2.calls.get(),
                observer3.calls.get()
            ),
            (3, 1, 2)
        );

        tracker.remove_observer(&dyn1);
        tracker.remove_observer(&dyn3);
        tracker.task_runner().run_until_idle();
        set_data_and_run(&tracker, ERPHealthData::default());
        assert_eq!(
            (
                observer1.calls.get(),
                observer2.calls.get(),
                observer3.calls.get()
            ),
            (3, 1, 2)
        );
    }
}
