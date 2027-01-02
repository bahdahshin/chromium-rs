// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/task_logger.{h,cc}`.

use chromium_base::observers::ObserverList;
use chromium_base::time::TimeTicks;
use std::cell::{Ref, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicI32, Ordering};

/// `kMaxLogSize`: the number of logs kept.
const K_MAX_LOG_SIZE: usize = 500;

/// `GenerateLogID()`: the next ID, starting at 1, shared by all threads.
fn generate_log_id() -> i32 {
    static NEXT_LOG_ID: AtomicI32 = AtomicI32::new(1);
    NEXT_LOG_ID.fetch_add(1, Ordering::Relaxed)
}

/// `TaskLogger::TaskLog`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskLog {
    pub log_id: i32,
    pub start_time: TimeTicks,
    pub end_time: TimeTicks,
    pub task_description: String,
    pub result_description: String,
    pub details: Vec<String>,
}

impl Default for TaskLog {
    /// `TaskLog()`, the same as `TaskLog::new()`.
    fn default() -> Self {
        Self::new()
    }
}

impl TaskLog {
    /// `TaskLog::TaskLog()`. Takes the next log ID. The times are the default
    /// ticks, and the strings and details are empty.
    pub fn new() -> Self {
        Self {
            log_id: generate_log_id(),
            start_time: TimeTicks::default(),
            end_time: TimeTicks::default(),
            task_description: String::new(),
            result_description: String::new(),
            details: Vec::new(),
        }
    }
}

/// `TaskLogger::LogList`. The logs are shared, so that observers can be
/// called without a borrow of the list.
pub type LogList = VecDeque<Rc<TaskLog>>;

/// `TaskLogger::Observer`.
pub trait TaskLoggerObserver {
    fn on_log_recorded(&self, task_log: &TaskLog);
}

/// The state that `TaskLogger` and its weak pointers share.
struct Shared {
    log_history: RefCell<LogList>,
    observers: ObserverList<dyn TaskLoggerObserver>,
}

impl Drop for Shared {
    /// `~TaskLogger()` calls `ClearLog()`.
    fn drop(&mut self) {
        self.log_history.get_mut().clear();
    }
}

/// `sync_file_system::TaskLogger`.
pub struct TaskLogger {
    shared: Rc<Shared>,
}

/// `base::WeakPtr<TaskLogger>`.
#[derive(Clone)]
pub struct WeakTaskLogger(Weak<Shared>);

impl WeakTaskLogger {
    /// The logger, or `None` once it is gone.
    pub fn upgrade(&self) -> Option<TaskLogger> {
        self.0.upgrade().map(|shared| TaskLogger { shared })
    }
}

impl Default for TaskLogger {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskLogger {
    /// `TaskLogger()`.
    pub fn new() -> Self {
        Self {
            shared: Rc::new(Shared {
                log_history: RefCell::new(VecDeque::new()),
                observers: ObserverList::default(),
            }),
        }
    }

    /// `RecordLog(std::unique_ptr<TaskLog>)`. A `None` log is ignored, as a
    /// null `unique_ptr` is. The oldest log is dropped when there are
    /// `K_MAX_LOG_SIZE` of them. Observers are called after the borrow of the
    /// list has ended.
    pub fn record_log(&self, log: Option<TaskLog>) {
        let Some(log) = log else {
            return;
        };
        let log = Rc::new(log);
        {
            let mut history = self.shared.log_history.borrow_mut();
            if history.len() >= K_MAX_LOG_SIZE {
                history.pop_front();
            }
            history.push_back(Rc::clone(&log));
        }
        self.shared
            .observers
            .notify(|observer| observer.on_log_recorded(&log));
    }

    /// `ClearLog()`.
    pub fn clear_log(&self) {
        self.shared.log_history.borrow_mut().clear();
    }

    /// `AddObserver(Observer*)`. Observers are held weakly.
    pub fn add_observer(&self, observer: &Rc<dyn TaskLoggerObserver>) {
        self.shared.observers.add(observer);
    }

    /// `RemoveObserver(Observer*)`.
    pub fn remove_observer(&self, observer: &Rc<dyn TaskLoggerObserver>) {
        self.shared.observers.remove(observer);
    }

    /// `GetLog()`, oldest first.
    pub fn get_log(&self) -> Ref<'_, LogList> {
        self.shared.log_history.borrow()
    }

    /// `AsWeakPtr()`.
    pub fn as_weak_ptr(&self) -> WeakTaskLogger {
        WeakTaskLogger(Rc::downgrade(&self.shared))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Recorder {
        ids: RefCell<Vec<i32>>,
        count: Cell<usize>,
    }

    impl TaskLoggerObserver for Recorder {
        fn on_log_recorded(&self, task_log: &TaskLog) {
            self.ids.borrow_mut().push(task_log.log_id);
            self.count.set(self.count.get() + 1);
        }
    }

    fn log_with(description: &str) -> TaskLog {
        let mut log = TaskLog::new();
        log.task_description = description.to_string();
        log
    }

    #[test]
    fn log_ids_increase() {
        let first = TaskLog::new();
        let second = TaskLog::new();
        assert!(second.log_id > first.log_id);
    }

    #[test]
    fn new_log_has_empty_fields() {
        let log = TaskLog::new();
        assert!(log.task_description.is_empty());
        assert!(log.result_description.is_empty());
        assert!(log.details.is_empty());
        assert_eq!(log.start_time, TimeTicks::default());
        assert_eq!(log.end_time, TimeTicks::default());
    }

    #[test]
    fn record_log_ignores_none() {
        let logger = TaskLogger::new();
        logger.record_log(None);
        assert!(logger.get_log().is_empty());
    }

    #[test]
    fn record_log_keeps_order_and_notifies_observers() {
        let logger = TaskLogger::new();
        let recorder = Rc::new(Recorder {
            ids: RefCell::new(Vec::new()),
            count: Cell::new(0),
        });
        let observer: Rc<dyn TaskLoggerObserver> = recorder.clone();
        logger.add_observer(&observer);
        logger.record_log(Some(log_with("first")));
        logger.record_log(Some(log_with("second")));
        {
            let history = logger.get_log();
            let descriptions: Vec<&str> = history
                .iter()
                .map(|log| log.task_description.as_str())
                .collect();
            assert_eq!(descriptions, vec!["first", "second"]);
        }
        assert_eq!(recorder.count.get(), 2);
        assert_eq!(recorder.ids.borrow().len(), 2);

        logger.remove_observer(&observer);
        logger.record_log(Some(log_with("third")));
        assert_eq!(recorder.count.get(), 2);
        assert_eq!(logger.get_log().len(), 3);
    }

    #[test]
    fn history_is_capped_at_the_maximum() {
        let logger = TaskLogger::new();
        for i in 0..(K_MAX_LOG_SIZE + 5) {
            logger.record_log(Some(log_with(&i.to_string())));
        }
        let history = logger.get_log();
        assert_eq!(history.len(), K_MAX_LOG_SIZE);
        assert_eq!(
            history.front().map(|l| l.task_description.as_str()),
            Some("5")
        );
    }

    #[test]
    fn clear_log_empties_the_history() {
        let logger = TaskLogger::new();
        logger.record_log(Some(log_with("a")));
        logger.clear_log();
        assert!(logger.get_log().is_empty());
    }

    #[test]
    fn weak_pointer_ends_with_the_logger() {
        let logger = TaskLogger::new();
        let weak = logger.as_weak_ptr();
        assert!(weak.upgrade().is_some());
        drop(logger);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn observer_can_read_the_history_while_notified() {
        struct Reader {
            logger: WeakTaskLogger,
            seen: Cell<usize>,
        }
        impl TaskLoggerObserver for Reader {
            fn on_log_recorded(&self, _task_log: &TaskLog) {
                if let Some(logger) = self.logger.upgrade() {
                    self.seen.set(logger.get_log().len());
                }
            }
        }
        let logger = TaskLogger::new();
        let reader = Rc::new(Reader {
            logger: logger.as_weak_ptr(),
            seen: Cell::new(0),
        });
        let observer: Rc<dyn TaskLoggerObserver> = reader.clone();
        logger.add_observer(&observer);
        logger.record_log(Some(log_with("x")));
        assert_eq!(reader.seen.get(), 1);
    }
}
