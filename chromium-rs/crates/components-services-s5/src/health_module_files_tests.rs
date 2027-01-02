// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `health_module_files`. `base::Time::Now()` is a fixed time.

use std::path::PathBuf;

use chromium_base::metrics::Histograms;
use chromium_base::strings::hex_encode;
use chromium_proto::components::reporting::proto::synced::health::{
    ERPHealthData, EnqueueRecordCall, HealthDataHistory, HealthDataHistory_RecordOneof,
};
use chromium_proto::components::reporting::proto::synced::record_constants::Priority;
use chromium_proto::wire::Message;
use components_reporting_s2::reporting_file::append_line;

use crate::health_module_files::HealthModuleFiles;

const BASE_FILE_ONE: &str = "base_file_name";
const UNMATCHED_BASE_FILE: &str = "no_files_match_this";
const INITIAL_FILES: usize = 3;
const INITIAL_RECORDS_PER_FILE: usize = 5;
const SIMPLE_ENQUEUE_RECORD_CALL_LINE_SIZE: u32 = 21;
const SMALL_MAX_STORAGE_SIZE: u32 = 70;
const LARGE_MAX_STORAGE_SIZE: u32 = 1000;
const FULL_MAX_STORAGE_SIZE: u32 = 20000;
const TIMESTAMP_SECONDS: i64 = 1_767_225_600;
/// `Priority_MAX` of the proto enum.
const PRIORITY_MAX: i32 = 7;

/// A temporary directory that is removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!(
            "health-module-files-{}-{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create the test directory");
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The fixture: the files of `INITIAL_FILES` files, with their records.
struct Fixture {
    dir: TempDir,
    initial_health_data: ERPHealthData,
    priority_counter: i32,
    histograms: Histograms,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let mut fixture = Fixture {
            dir: TempDir::new(name),
            initial_health_data: ERPHealthData::default(),
            priority_counter: 0,
            histograms: Histograms::default(),
        };
        for i in 0..INITIAL_FILES {
            let file_name = format!("{BASE_FILE_ONE}{i}");
            for _ in 0..INITIAL_RECORDS_PER_FILE {
                let call = fixture.add_enqueue_record_call();
                fixture.initial_health_data.history.push(call.clone());
                append_line(
                    &fixture.dir.0.join(&file_name),
                    hex_encode(&call.encode()).as_bytes(),
                    &fixture.histograms,
                )
                .ok_or_status()
                .expect("write the initial record");
            }
        }
        fixture
    }

    fn add_enqueue_record_call(&mut self) -> HealthDataHistory {
        let priority = self.priority_counter % PRIORITY_MAX + 1;
        self.priority_counter += 1;
        HealthDataHistory {
            record: Some(HealthDataHistory_RecordOneof::EnqueueRecordCall(
                EnqueueRecordCall {
                    priority: Some(Priority(priority)),
                    ..Default::default()
                },
            )),
            timestamp_seconds: Some(TIMESTAMP_SECONDS),
            ..Default::default()
        }
    }

    fn create(&self, base: &str, max_storage_space: u32) -> Option<HealthModuleFiles> {
        HealthModuleFiles::create(&self.dir.0, base, max_storage_space, &self.histograms)
    }
}

/// Makes a `Status` check into a plain `Result` for the tests.
trait OkOrStatus {
    fn ok_or_status(self) -> Result<(), String>;
}

impl OkOrStatus for components_reporting_s1::status::Status {
    fn ok_or_status(self) -> Result<(), String> {
        if self.ok() {
            Ok(())
        } else {
            Err(self.error_message().to_owned())
        }
    }
}

fn populate(files: &HealthModuleFiles) -> ERPHealthData {
    let mut history = ERPHealthData::default();
    files.populate_history(&mut history);
    history
}

#[test]
fn test_creation() {
    let fixture = Fixture::new("creation");
    let files = fixture
        .create(BASE_FILE_ONE, LARGE_MAX_STORAGE_SIZE)
        .expect("the files are made");
    assert_eq!(
        populate(&files).encode(),
        fixture.initial_health_data.encode()
    );

    let no_files = fixture
        .create(UNMATCHED_BASE_FILE, LARGE_MAX_STORAGE_SIZE)
        .expect("the files are made");
    assert!(populate(&no_files).history.is_empty());

    let total_records_stored = SMALL_MAX_STORAGE_SIZE / SIMPLE_ENQUEUE_RECORD_CALL_LINE_SIZE;
    let small_files = fixture
        .create(BASE_FILE_ONE, SMALL_MAX_STORAGE_SIZE)
        .expect("the files are made");
    let small_history = populate(&small_files);
    let initial_size = fixture.initial_health_data.history.len();
    let mut expected = fixture.initial_health_data.clone();
    expected
        .history
        .drain(0..initial_size - total_records_stored as usize);
    assert_eq!(small_history.encode(), expected.encode());

    assert!(fixture.create(BASE_FILE_ONE, 0).is_none());
}

#[test]
fn test_full_storage() {
    let mut fixture = Fixture::new("full");
    let mut files = fixture
        .create(BASE_FILE_ONE, FULL_MAX_STORAGE_SIZE)
        .expect("the files are made");
    let total_records_stored = FULL_MAX_STORAGE_SIZE / SIMPLE_ENQUEUE_RECORD_CALL_LINE_SIZE;
    let mut history = ERPHealthData::default();
    for i in 0..1000 {
        let call = fixture.add_enqueue_record_call();
        files
            .write(hex_encode(&call.encode()).as_bytes())
            .ok_or_status()
            .expect("the record is written");
        if i + total_records_stored >= 1000 {
            history.history.push(call);
        }
    }
    let got = populate(&files);
    assert_eq!(history.encode(), got.encode());
}

#[test]
fn not_enough_storage() {
    let mut fixture = Fixture::new("not-enough");
    let mut files = fixture
        .create(BASE_FILE_ONE, 1)
        .expect("the files are made");
    assert!(populate(&files).history.is_empty());
    let call = fixture.add_enqueue_record_call();
    assert!(!files.write(hex_encode(&call.encode()).as_bytes()).ok());
    assert!(populate(&files).history.is_empty());
}

#[test]
fn just_enough_storage() {
    let mut fixture = Fixture::new("just-enough");
    let files = fixture
        .create(BASE_FILE_ONE, SIMPLE_ENQUEUE_RECORD_CALL_LINE_SIZE)
        .expect("the files are made");
    let history = populate(&files);
    let initial_size = fixture.initial_health_data.history.len();
    fixture
        .initial_health_data
        .history
        .drain(0..initial_size - 1);
    assert_eq!(history.encode(), fixture.initial_health_data.encode());

    let mut files = files;
    let mut history = ERPHealthData::default();
    let call = fixture.add_enqueue_record_call();
    fixture.initial_health_data.history[0] = call.clone();
    files
        .write(hex_encode(&call.encode()).as_bytes())
        .ok_or_status()
        .expect("the record is written");
    files.populate_history(&mut history);
    assert_eq!(history.encode(), fixture.initial_health_data.encode());
}
