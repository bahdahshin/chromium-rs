// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/ash/enterprise_reporting/enterprise_reporting_page_handler.{h,cc}`.
//!
//! The mojo receiver and remote are the traits [`PageHandler`] and [`Page`].
//! The caller's dispatch calls the handler, and the handler calls the page.
//! `Create` returns an `Rc`: the C++ deleter that runs the destructor on the
//! sequence is not needed, because the handler is used on one thread only.
//!
//! The history tracker holds an observer target, which keeps only a `Weak`
//! reference to the handler. The handler removes that target in its
//! destructor, as the C++ destructor does with `RemoveObserver`.

use std::rc::{Rc, Weak};

use chromeos_printing_s1::history_tracker::{HistoryTracker, HistoryTrackerObserver};
use chromium_base::task::TaskQueue;
use chromium_proto::components::reporting::proto::synced::health::ERPHealthData;

use crate::enterprise_reporting_mojom::{ErpHistoryData, Page, PageHandler};
use crate::history_converter::convert_history;

/// The observer that the history tracker holds for a handler. It keeps only a
/// `Weak` reference to the handler, so the tracker does not keep it alive.
struct HistoryObserverTarget {
    handler: Weak<EnterpriseReportingPageHandler>,
}

impl HistoryTrackerObserver for HistoryObserverTarget {
    fn on_new_data(&self, data: &ERPHealthData) {
        if let Some(handler) = self.handler.upgrade() {
            handler.on_new_data(data);
        }
    }
}

/// `EnterpriseReportingPageHandler`.
pub struct EnterpriseReportingPageHandler {
    /// The task runner of the handler, where the page is called.
    sequenced_task_runner: TaskQueue,
    /// The remote of the page.
    page: Rc<dyn Page>,
    /// The handler itself, for the tasks that must not keep it alive.
    weak_self: Weak<Self>,
    /// The observer that is added to the history tracker, and removed when the
    /// handler is destroyed.
    observer: Rc<dyn HistoryTrackerObserver>,
}

impl EnterpriseReportingPageHandler {
    /// `Create`: a handler for `page`, which observes the history of this
    /// thread. The handler runs its tasks on `sequenced_task_runner`.
    pub fn create(sequenced_task_runner: TaskQueue, page: Rc<dyn Page>) -> Rc<Self> {
        let handler = Rc::new_cyclic(|weak: &Weak<Self>| {
            let observer: Rc<dyn HistoryTrackerObserver> = Rc::new(HistoryObserverTarget {
                handler: weak.clone(),
            });
            Self {
                sequenced_task_runner,
                page,
                weak_self: weak.clone(),
                observer,
            }
        });
        HistoryTracker::get().add_observer(&handler.observer);
        handler
    }
}

impl Drop for EnterpriseReportingPageHandler {
    /// `~EnterpriseReportingPageHandler`: removes the observer.
    fn drop(&mut self) {
        HistoryTracker::get().remove_observer(&self.observer);
    }
}

impl PageHandler for EnterpriseReportingPageHandler {
    fn record_debug_state(&self, state: bool) {
        HistoryTracker::get().set_debug_state(state);
    }

    fn get_debug_state(&self, cb: impl FnOnce(bool) + 'static) {
        cb(HistoryTracker::get().debug_state());
    }

    fn get_erp_history_data(&self, cb: impl FnOnce(ErpHistoryData) + 'static) {
        HistoryTracker::get().retrieve_data(move |data: &ERPHealthData| {
            cb(convert_history(data));
        });
    }
}

impl HistoryTrackerObserver for EnterpriseReportingPageHandler {
    /// `OnNewData`: converts the data now, and gives it to the page on the
    /// task runner, if the handler still exists then.
    fn on_new_data(&self, data: &ERPHealthData) {
        let history_data = convert_history(data);
        let this = self.weak_self.clone();
        self.sequenced_task_runner.post(move || {
            if let Some(this) = this.upgrade() {
                this.page.set_erp_history_data(history_data);
            }
        });
    }
}
