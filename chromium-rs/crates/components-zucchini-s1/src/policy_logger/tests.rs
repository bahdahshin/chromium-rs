// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/policy/core/common/policy_logger_unittest.cc`.
//!
//! The C++ file is `policy_logger_unittest.cc`, so the file name in the logs
//! is `tests.rs` here. The gzip used for compression is a copy, since gzip is
//! not in any crate. The tests check the logger, not the compression format.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::value::{List, Value};

use super::{
    get_instance, Gzip, PolicyLogger, Severity, Source, MAX_COMPRESSED_LOG_COUNT,
    MAX_UNCOMPRESSED_LOG_COUNT, POLICY_FETCHING,
};

// Stands in for gzip: the compressed buffer is a copy of the data.
struct CopyGzip;

impl Gzip for CopyGzip {
    fn compress(&self, data: &[u8]) -> Option<Vec<u8>> {
        Some(data.to_vec())
    }

    fn uncompress(&self, data: &[u8]) -> Option<Vec<u8>> {
        Some(data.to_vec())
    }
}

// Like `SetUp()` and `TearDown()` of the C++ fixture.
fn fresh_logger() -> Rc<PolicyLogger> {
    let logger = get_instance();
    logger.reset_logger_for_testing();
    logger
}

fn add_logs(message: &str) {
    log_policy!(INFO, POLICY_FETCHING)
        .stream("Element added: ")
        .stream(message);
}

// Like `GetLogsAsList()`: runs the task queue, as `TestFuture::Take()` does.
fn get_logs_as_list(logger: &PolicyLogger, queue: &TaskQueue) -> List {
    let result = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    logger.get_as_list(move |list| *sink.borrow_mut() = Some(list));
    queue.run_until_idle();
    let list = result.borrow_mut().take();
    list.expect("the callback ran")
}

fn get_logs_as_mojo_list(
    logger: &PolicyLogger,
    queue: &TaskQueue,
) -> Vec<chromium_mojom::components::policy::resources::webui::mojom::policy::Log> {
    let result = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    logger.get_as_mojo_list(move |list| *sink.borrow_mut() = Some(list));
    queue.run_until_idle();
    let list = result.borrow_mut().take();
    list.expect("the callback ran")
}

fn get_count(logger: &PolicyLogger, queue: &TaskQueue) -> usize {
    get_logs_as_list(logger, queue).len()
}

// The message of entry `index` of a list.
fn message_at(list: &List, index: usize) -> String {
    match list.get(index) {
        Some(Value::Dict(dict)) => match dict.get("message") {
            Some(Value::String(message)) => message.clone(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

// `\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} (AM|PM)`.
fn is_timestamp(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digits_at = [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18];
    bytes.len() == 22
        && digits_at
            .iter()
            .all(|&i| bytes.get(i).is_some_and(u8::is_ascii_digit))
        && [4, 7].iter().all(|&i| bytes.get(i) == Some(&b'-'))
        && bytes.get(10) == Some(&b' ')
        && [13, 16].iter().all(|&i| bytes.get(i) == Some(&b':'))
        && bytes.get(19) == Some(&b' ')
        && (text.ends_with(" AM") || text.ends_with(" PM"))
}

fn dict_string(list: &List, index: usize, key: &str) -> String {
    match list.get(index) {
        Some(Value::Dict(dict)) => match dict.get(key) {
            Some(Value::String(text)) => text.clone(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

#[test]
fn policy_logging_enabled() {
    let logger = fresh_logger();
    let queue = TaskQueue::default();

    let log_count_before_adding = get_count(&logger, &queue);
    add_logs("when the feature is enabled.");

    let logs = get_logs_as_list(&logger, &queue);
    assert_eq!(logs.len(), log_count_before_adding + 1);
    assert_eq!(
        message_at(&logs, log_count_before_adding),
        "Element added: when the feature is enabled."
    );
    let timestamp = dict_string(&logs, log_count_before_adding, "timestamp");
    assert!(is_timestamp(&timestamp), "{timestamp}");

    let mojo_logs = get_logs_as_mojo_list(&logger, &queue);
    assert_eq!(mojo_logs.len(), log_count_before_adding + 1);
    assert_eq!(
        mojo_logs[log_count_before_adding].message,
        "Element added: when the feature is enabled."
    );
    assert!(is_timestamp(&mojo_logs[log_count_before_adding].timestamp));
    logger.reset_logger_for_testing();
}

#[test]
fn max_count_exceeded_without_compression_deletes_oldest_log() {
    let logger = fresh_logger();
    let queue = TaskQueue::default();

    add_logs("First log that will be removed.");

    // Adds `MAX_UNCOMPRESSED_LOG_COUNT - 1` more elements until the maximum is
    // reached.
    for i in 0..MAX_UNCOMPRESSED_LOG_COUNT - 1 {
        add_logs(&(i + 1).to_string());
    }
    assert_eq!(get_count(&logger, &queue), MAX_UNCOMPRESSED_LOG_COUNT);

    add_logs("Last log added and size is exceeded.");

    let current_logs = get_logs_as_list(&logger, &queue);
    assert_eq!(current_logs.len(), MAX_UNCOMPRESSED_LOG_COUNT);
    assert_eq!(message_at(&current_logs, 0), "Element added: 1");
    assert_eq!(
        message_at(&current_logs, MAX_UNCOMPRESSED_LOG_COUNT - 1),
        "Element added: Last log added and size is exceeded."
    );
    logger.reset_logger_for_testing();
}

#[test]
fn max_count_exceeded_with_compression_clears_memory() {
    let logger = fresh_logger();
    let queue = TaskQueue::default();
    logger.enable_log_compression(queue.clone(), Rc::new(CopyGzip));

    for i in 0..MAX_UNCOMPRESSED_LOG_COUNT {
        add_logs(&i.to_string());
    }

    let current_logs = get_logs_as_list(&logger, &queue);
    assert_eq!(current_logs.len(), MAX_UNCOMPRESSED_LOG_COUNT);
    assert_eq!(message_at(&current_logs, 0), "Element added: 0");
    assert_eq!(
        message_at(&current_logs, MAX_UNCOMPRESSED_LOG_COUNT - 1),
        format!("Element added: {}", MAX_UNCOMPRESSED_LOG_COUNT - 1)
    );
    logger.reset_logger_for_testing();
}

#[test]
fn compressed_logs_prepended_to_new_in_memory_logs() {
    let logger = fresh_logger();
    let queue = TaskQueue::default();
    logger.enable_log_compression(queue.clone(), Rc::new(CopyGzip));

    for i in 0..MAX_UNCOMPRESSED_LOG_COUNT {
        add_logs(&i.to_string());
    }

    // Add 2 more logs to memory.
    add_logs("New in-memory log 1");
    add_logs("New in-memory log 2");

    let current_logs = get_logs_as_list(&logger, &queue);
    assert_eq!(current_logs.len(), MAX_UNCOMPRESSED_LOG_COUNT + 2);
    assert_eq!(message_at(&current_logs, 0), "Element added: 0");
    assert_eq!(
        message_at(&current_logs, MAX_UNCOMPRESSED_LOG_COUNT),
        "Element added: New in-memory log 1"
    );
    assert_eq!(
        message_at(&current_logs, MAX_UNCOMPRESSED_LOG_COUNT + 1),
        "Element added: New in-memory log 2"
    );
    logger.reset_logger_for_testing();
}

#[test]
fn max_compressed_log_count_exceeded_deletes_oldest_logs() {
    let logger = fresh_logger();
    let queue = TaskQueue::default();
    logger.enable_log_compression(queue.clone(), Rc::new(CopyGzip));

    let extra_log_count = MAX_UNCOMPRESSED_LOG_COUNT;
    for i in 0..MAX_COMPRESSED_LOG_COUNT + extra_log_count {
        add_logs(&i.to_string());
    }

    let current_logs = get_logs_as_list(&logger, &queue);
    assert_eq!(current_logs.len(), MAX_COMPRESSED_LOG_COUNT);
    assert_eq!(
        message_at(&current_logs, 0),
        format!("Element added: {extra_log_count}")
    );
    assert_eq!(
        message_at(&current_logs, MAX_COMPRESSED_LOG_COUNT - 1),
        format!(
            "Element added: {}",
            MAX_COMPRESSED_LOG_COUNT + extra_log_count - 1
        )
    );
    logger.reset_logger_for_testing();
}

#[test]
fn handles_special_characters_and_newlines() {
    let logger = fresh_logger();
    let queue = TaskQueue::default();
    logger.enable_log_compression(queue.clone(), Rc::new(CopyGzip));

    let multiline_message = "Line 1\nLine 2\n{\"key\": \"value\"}\t\r\n";
    add_logs(multiline_message);

    // Fill up to trigger compression.
    for i in 1..MAX_UNCOMPRESSED_LOG_COUNT {
        add_logs(&i.to_string());
    }

    let current_logs = get_logs_as_list(&logger, &queue);
    assert_eq!(current_logs.len(), MAX_UNCOMPRESSED_LOG_COUNT);
    assert_eq!(
        dict_string(&current_logs, 0, "message"),
        format!("Element added: {multiline_message}")
    );
    assert_eq!(dict_string(&current_logs, 0, "logSeverity"), "INFO");
    assert_eq!(
        dict_string(&current_logs, 0, "logSource"),
        "Policy Fetching"
    );
    // The file is this test file, not the C++ unit test.
    let file_and_line = dict_string(&current_logs, 0, "fileAndLine");
    assert!(file_and_line.starts_with("tests.rs:"), "{file_and_line}");
    assert!(is_timestamp(&dict_string(&current_logs, 0, "timestamp")));
    logger.reset_logger_for_testing();
}

#[test]
fn severity_and_source_values_are_round_trip() {
    for value in 0..=Severity::MAX_VALUE as u8 {
        let severity = Severity::from_u8(value).expect("valid severity");
        assert_eq!(severity as u8, value);
    }
    assert_eq!(Severity::from_u8(4), None);
    for value in 0..=Source::MAX_VALUE as u8 {
        let source = Source::from_u8(value).expect("valid source");
        assert_eq!(source as u8, value);
    }
    assert_eq!(Source::from_u8(11), None);
}
