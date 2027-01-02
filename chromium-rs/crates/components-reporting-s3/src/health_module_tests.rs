// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/health/health_module_unittest.cc`.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chromium_proto::components::reporting::proto::synced::health::{
    ERPHealthData, EnqueueRecordCall, HealthDataHistory, HealthDataHistory_RecordOneof,
};
use chromium_proto::components::reporting::proto::synced::record_constants::Priority;
use components_reporting_s1::status::{error, Status};
use components_reporting_s2::health_module_delegate::{HealthCallback, HealthModuleDelegateImpl};

use crate::health_module::{HealthModule, Recorder};
use crate::sequenced_runner::post_to_thread_pool;
use crate::test_support_callbacks::{TestEvent, TestMultiEvent};

/// A delegate that records what it gets, and serves it back as the health data.
struct MockHealthModuleDelegate {
    init_status: Status,
    /// Runs when `do_init` is called, before it returns.
    on_init: Option<Box<dyn FnOnce() + Send>>,
    posted: Arc<Mutex<Vec<HealthDataHistory>>>,
}

impl HealthModuleDelegateImpl for MockHealthModuleDelegate {
    fn do_init(&mut self) -> Status {
        if let Some(on_init) = self.on_init.take() {
            on_init();
        }
        self.init_status.clone()
    }

    fn do_get_erp_health_data(&self, cb: HealthCallback) {
        let history = lock(&self.posted).clone();
        cb(ERPHealthData {
            history,
            ..Default::default()
        });
    }

    fn do_post_health_record(&mut self, history: HealthDataHistory) {
        lock(&self.posted).push(history);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn mock(
    init_status: Status,
    on_init: Option<Box<dyn FnOnce() + Send>>,
) -> MockHealthModuleDelegate {
    MockHealthModuleDelegate {
        init_status,
        on_init,
        posted: Arc::new(Mutex::new(Vec::new())),
    }
}

fn add_enqueue_record_call() -> HealthDataHistory {
    let call = EnqueueRecordCall {
        priority: Some(Priority::IMMEDIATE),
        ..Default::default()
    };
    HealthDataHistory {
        record: Some(HealthDataHistory_RecordOneof::EnqueueRecordCall(call)),
        timestamp_seconds: Some(now_seconds()),
        ..Default::default()
    }
}

fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
        .unwrap_or(0)
}

/// Creates a module, and waits until its `Init` has run.
fn create_module_and_wait_init(
    init_status: Status,
) -> (
    Arc<HealthModule<MockHealthModuleDelegate>>,
    Arc<Mutex<Vec<HealthDataHistory>>>,
) {
    let init_event: TestMultiEvent<()> = TestMultiEvent::new();
    let init_cb = init_event.cb();
    let delegate = mock(init_status, Some(Box::new(move || init_cb(()))));
    let posted = Arc::clone(&delegate.posted);
    let module = HealthModule::create(delegate);
    init_event.result();
    (module, posted)
}

#[test]
fn init() {
    let (_module, _posted) = create_module_and_wait_init(Status::default());
}

#[test]
fn init_fails() {
    let (_module, _posted) =
        create_module_and_wait_init(Status::new(error::UNKNOWN, "Test fails init"));
}

#[test]
fn write_and_read_data() {
    let (module, _posted) = create_module_and_wait_init(Status::default());

    let call = add_enqueue_record_call();
    let ref_data = ERPHealthData {
        history: vec![call.clone()],
        ..Default::default()
    };

    module.post_health_record(call);

    let read_event: TestEvent<ERPHealthData> = TestEvent::new();
    module.get_health_data(read_event.cb());
    assert_eq!(read_event.result(), ref_data);
}

#[test]
fn use_recorder() {
    let (module, _posted) = create_module_and_wait_init(Status::default());

    let call = add_enqueue_record_call();
    let recorder = Recorder::new(Some(Arc::clone(&module)));
    assert!(recorder.is_active());

    // Hand the recorder over for async processing. Its drop posts the record.
    let done: TestEvent<()> = TestEvent::new();
    let done_cb = done.cb();
    let record_call = call.clone();
    post_to_thread_pool(move || {
        let mut recorder = recorder;
        *recorder.history_mut() = record_call;
        drop(recorder);
        done_cb(());
    });
    done.result();

    let read_event: TestEvent<ERPHealthData> = TestEvent::new();
    module.get_health_data(read_event.cb());
    assert_eq!(
        read_event.result(),
        ERPHealthData {
            history: vec![call],
            ..Default::default()
        }
    );
}

#[test]
fn inactive_recorder_posts_nothing() {
    let (module, posted) = create_module_and_wait_init(Status::default());
    {
        let recorder: Recorder<MockHealthModuleDelegate> = Recorder::new(None);
        assert!(!recorder.is_active());
    }
    let read_event: TestEvent<ERPHealthData> = TestEvent::new();
    module.get_health_data(read_event.cb());
    assert!(read_event.result().history.is_empty());
    assert!(lock(&posted).is_empty());
}
