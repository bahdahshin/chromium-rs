// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/health/health_module_delegate_impl_unittest.cc`.
//!
//! The C++ test uses a `ScopedTempDir`. This port uses a directory of its own
//! under the system temp directory, which is removed when the test ends.

use std::fs;
use std::path::{Path, PathBuf};

use chromium_base::metrics::Histograms;
use chromium_base::strings::hex_encode;
use chromium_proto::components::reporting::proto::synced::health::{
    ERPHealthData, EnqueueRecordCall, HealthDataHistory, HealthDataHistory_RecordOneof,
};
use chromium_proto::components::reporting::proto::synced::record_constants::Priority;
use chromium_proto::wire::Message;
use components_reporting_s2::health_module_delegate::HealthModuleDelegate;
use components_reporting_s2::reporting_file::append_line;

use crate::health_module_delegate_impl::HealthModuleDelegateImpl;
use crate::rand_util::random_u64;
use crate::test_support_callbacks::TestEvent;

const K_BASE_FILE_ONE: &str = "base";
const K_DEFAULT_CALL_SIZE: usize = 10;
const K_REPEATED_PTR_FIELD_SIZE_OVERHEAD: usize = 2;
const K_MAX_WRITE_COUNT: usize = 10;
const K_MAX_STORAGE: usize =
    K_MAX_WRITE_COUNT * (K_REPEATED_PTR_FIELD_SIZE_OVERHEAD + K_DEFAULT_CALL_SIZE);
const K_TINY_STORAGE: usize = 2;

/// A temporary directory, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("components-reporting-s3-health-{}", random_u64()));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn add_enqueue_record_call() -> HealthDataHistory {
    let call = EnqueueRecordCall {
        priority: Some(Priority::IMMEDIATE),
        ..Default::default()
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
        .unwrap_or(0);
    HealthDataHistory {
        record: Some(HealthDataHistory_RecordOneof::EnqueueRecordCall(call)),
        timestamp_seconds: Some(now),
        ..Default::default()
    }
}

/// Runs `GetERPHealthData` and compares the serialized result with `expected`.
fn compare_health_data(
    delegate: &HealthModuleDelegate<HealthModuleDelegateImpl>,
    expected: &ERPHealthData,
) {
    let event: TestEvent<ERPHealthData> = TestEvent::new();
    delegate.get_erp_health_data(event.cb());
    let got = event.result();
    assert_eq!(expected.encode(), got.encode());
}

fn new_delegate(
    dir: &TempDir,
    max_storage: usize,
) -> HealthModuleDelegate<HealthModuleDelegateImpl> {
    HealthModuleDelegate::new(HealthModuleDelegateImpl::new(
        dir.path().to_path_buf(),
        max_storage,
        K_BASE_FILE_ONE,
    ))
}

#[test]
fn test_init() {
    let dir = TempDir::new();
    let mut ref_data = ERPHealthData::default();
    let file_name = format!("{K_BASE_FILE_ONE}0");
    let call = add_enqueue_record_call();
    ref_data.history.push(call.clone());
    let histograms = Histograms::default();
    assert!(append_line(
        &dir.path().join(file_name),
        hex_encode(&call.encode()).as_bytes(),
        &histograms
    )
    .ok());

    let mut delegate = new_delegate(&dir, K_MAX_STORAGE);
    assert!(!delegate.is_initialized());
    delegate.init();
    assert!(delegate.is_initialized());
    compare_health_data(&delegate, &ref_data);
}

#[test]
fn test_write() {
    let dir = TempDir::new();
    let mut ref_data = ERPHealthData::default();
    let mut delegate = new_delegate(&dir, K_MAX_STORAGE);
    assert!(!delegate.is_initialized());

    // Can not post before initiating.
    delegate.post_health_record(add_enqueue_record_call());
    compare_health_data(&delegate, &ref_data);

    delegate.init();
    assert!(delegate.is_initialized());

    // Fill the local storage.
    for _ in 0..K_MAX_WRITE_COUNT {
        let call = add_enqueue_record_call();
        ref_data.history.push(call.clone());
        delegate.post_health_record(call);
    }
    compare_health_data(&delegate, &ref_data);

    // Overwrite half of the local storage.
    for _ in 0..K_MAX_WRITE_COUNT / 2 {
        let call = add_enqueue_record_call();
        ref_data.history.push(call.clone());
        delegate.post_health_record(call);
    }
    ref_data.history.drain(0..K_MAX_WRITE_COUNT / 2);
    compare_health_data(&delegate, &ref_data);
}

#[test]
fn test_oversized_write() {
    let dir = TempDir::new();
    let ref_data = ERPHealthData::default();
    let mut delegate = new_delegate(&dir, K_TINY_STORAGE);
    delegate.post_health_record(add_enqueue_record_call());
    compare_health_data(&delegate, &ref_data);
}
