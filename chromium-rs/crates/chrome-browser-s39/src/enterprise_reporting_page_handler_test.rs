// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `enterprise_reporting_page_handler.rs`. There is no unit test file
//! for it in C++. These tests use a fake page, and the history tracker of this
//! thread.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromeos_printing_s1::history_tracker::HistoryTracker;
use chromium_base::task::TaskQueue;
use chromium_proto::components::reporting::proto::synced::health::{
    ERPHealthData, EnqueueRecordCall, HealthDataHistory, HealthDataHistory_RecordOneof,
};
use chromium_proto::components::reporting::proto::synced::record_constants::{
    Destination, Priority,
};

use crate::enterprise_reporting_mojom::{ErpHistoryData, Page, PageHandler};
use crate::enterprise_reporting_page_handler::EnterpriseReportingPageHandler;

/// A page that records the data it is given.
#[derive(Default)]
struct FakePage {
    received: RefCell<Vec<ErpHistoryData>>,
}

impl Page for FakePage {
    fn set_erp_history_data(&self, history_data: ErpHistoryData) {
        self.received.borrow_mut().push(history_data);
    }
}

/// Runs the tasks of the history tracker, which posts to the handler's queue,
/// and then the tasks of that queue.
fn settle(queue: &TaskQueue) {
    let tracker_queue = HistoryTracker::get().task_runner().clone();
    for _ in 0..2 {
        tracker_queue.run_until_idle();
        queue.run_until_idle();
    }
}

fn one_enqueue_record() -> ERPHealthData {
    ERPHealthData {
        history: vec![HealthDataHistory {
            timestamp_seconds: Some(5),
            record: Some(HealthDataHistory_RecordOneof::EnqueueRecordCall(
                EnqueueRecordCall {
                    destination: Some(Destination::UPLOAD_EVENTS),
                    priority: Some(Priority::IMMEDIATE),
                    ..EnqueueRecordCall::default()
                },
            )),
            unknown_fields: Vec::new(),
        }],
        unknown_fields: Vec::new(),
    }
}

#[test]
fn debug_state_is_recorded_and_read_back() {
    let queue = TaskQueue::default();
    let page = Rc::new(FakePage::default());
    let handler = EnterpriseReportingPageHandler::create(queue.clone(), page);

    handler.record_debug_state(true);
    let answer = Rc::new(Cell::new(false));
    handler.get_debug_state({
        let answer = Rc::clone(&answer);
        move |state| answer.set(state)
    });
    assert!(answer.get());
    handler.record_debug_state(false);
    assert!(!HistoryTracker::get().debug_state());
}

#[test]
fn history_is_converted_for_the_caller() {
    let queue = TaskQueue::default();
    let page = Rc::new(FakePage::default());
    let handler = EnterpriseReportingPageHandler::create(queue.clone(), page);

    HistoryTracker::get().set_data(one_enqueue_record(), || {});
    settle(&queue);

    let answer = Rc::new(RefCell::new(None));
    handler.get_erp_history_data({
        let answer = Rc::clone(&answer);
        move |data| *answer.borrow_mut() = Some(data)
    });
    settle(&queue);
    let data = answer.borrow().clone();
    let Some(data) = data else {
        panic!("the history was not given");
    };
    assert_eq!(data.events.len(), 1);
    assert_eq!(data.events[0].call, "Enqueue");
    assert_eq!(data.events[0].time, 5);
}

#[test]
fn new_data_is_given_to_the_page() {
    let queue = TaskQueue::default();
    let page = Rc::new(FakePage::default());
    let _handler = EnterpriseReportingPageHandler::create(queue.clone(), page.clone());

    HistoryTracker::get().set_data(one_enqueue_record(), || {});
    settle(&queue);

    let received = page.received.borrow();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].events[0].call, "Enqueue");
}

#[test]
fn a_dropped_handler_gets_no_data() {
    let queue = TaskQueue::default();
    let page = Rc::new(FakePage::default());
    let handler = EnterpriseReportingPageHandler::create(queue.clone(), page.clone());
    drop(handler);

    HistoryTracker::get().set_data(one_enqueue_record(), || {});
    settle(&queue);
    assert!(page.received.borrow().is_empty());
}
