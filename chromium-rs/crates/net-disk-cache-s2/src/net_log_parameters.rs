// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/net_log_parameters.h` and `.cc`.
//!
//! The parameters are built only when the net log is capturing, as in C++: the
//! `add_entry_with_params` closures are called by `NetLogWithSource`.
//!
//! Differences from the C++: the key of an entry is stored as a `Value` string,
//! and a `Value` string holds UTF-8. Key bytes that are not UTF-8 are replaced
//! with U+FFFD.

use chromium_base::value::{Dict, Value};
use net_base_s2::net_error_list::{ERR_IO_PENDING, OK};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s4::disk_cache::{Entry, RangeResult};
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use net_log_s1::net_log_source::NetLogSource;
use net_log_s1::net_log_values::net_log_number_value;

/// `NetLogReadWriteDataParams`.
fn net_log_read_write_data_params(index: i32, offset: i32, buf_len: i32, truncate: bool) -> Dict {
    let mut dict = Dict::new();
    dict.insert("index".to_owned(), Value::Int(index));
    dict.insert("offset".to_owned(), Value::Int(offset));
    dict.insert("buf_len".to_owned(), Value::Int(buf_len));
    if truncate {
        dict.insert("truncate".to_owned(), Value::Bool(truncate));
    }
    dict
}

/// `NetLogReadWriteCompleteParams`. A negative count is a net error.
fn net_log_read_write_complete_params(bytes_copied: i32) -> Dict {
    debug_assert_ne!(bytes_copied, ERR_IO_PENDING);
    let mut dict = Dict::new();
    if bytes_copied < 0 {
        dict.insert("net_error".to_owned(), Value::Int(bytes_copied));
    } else {
        dict.insert("bytes_copied".to_owned(), Value::Int(bytes_copied));
    }
    dict
}

/// `NetLogSparseOperationParams`.
fn net_log_sparse_operation_params(offset: i64, buf_len: i32) -> Dict {
    let mut dict = Dict::new();
    dict.insert("offset".to_owned(), net_log_number_value(offset));
    dict.insert("buf_len".to_owned(), Value::Int(buf_len));
    dict
}

/// `NetLogSparseReadWriteParams`.
fn net_log_sparse_read_write_params(source: &NetLogSource, child_len: i32) -> Dict {
    let mut dict = Dict::new();
    source.add_to_event_parameters(&mut dict);
    dict.insert("child_len".to_owned(), Value::Int(child_len));
    dict
}

/// `CreateNetLogParametersEntryCreationParams`: the key and whether the entry
/// was created.
pub fn create_net_log_parameters_entry_creation_params(entry: &dyn Entry, created: bool) -> Dict {
    let mut dict = Dict::new();
    let key = entry.get_key();
    dict.insert(
        "key".to_owned(),
        Value::String(String::from_utf8_lossy(&key).into_owned()),
    );
    dict.insert("created".to_owned(), Value::Bool(created));
    dict
}

/// `NetLogReadWriteData`.
#[allow(clippy::too_many_arguments)]
pub fn net_log_read_write_data(
    net_log: &NetLogWithSource,
    event_type: NetLogEventType,
    phase: NetLogEventPhase,
    index: i32,
    offset: i32,
    buf_len: i32,
    truncate: bool,
) {
    net_log.add_entry_with_params(event_type, phase, || {
        net_log_read_write_data_params(index, offset, buf_len, truncate)
    });
}

/// `NetLogReadWriteComplete`.
pub fn net_log_read_write_complete(
    net_log: &NetLogWithSource,
    event_type: NetLogEventType,
    phase: NetLogEventPhase,
    bytes_copied: i32,
) {
    net_log.add_entry_with_params(event_type, phase, || {
        net_log_read_write_complete_params(bytes_copied)
    });
}

/// `NetLogSparseOperation`.
pub fn net_log_sparse_operation(
    net_log: &NetLogWithSource,
    event_type: NetLogEventType,
    phase: NetLogEventPhase,
    offset: i64,
    buf_len: i32,
) {
    net_log.add_entry_with_params(event_type, phase, || {
        net_log_sparse_operation_params(offset, buf_len)
    });
}

/// `NetLogSparseReadWrite`.
pub fn net_log_sparse_read_write(
    net_log: &NetLogWithSource,
    event_type: NetLogEventType,
    phase: NetLogEventPhase,
    source: &NetLogSource,
    child_len: i32,
) {
    net_log.add_entry_with_params(event_type, phase, || {
        net_log_sparse_read_write_params(source, child_len)
    });
}

/// `CreateNetLogGetAvailableRangeResultParams`: the range, or the net error.
pub fn create_net_log_get_available_range_result_params(result: RangeResult) -> Dict {
    let mut dict = Dict::new();
    if result.net_error == OK {
        dict.insert("length".to_owned(), Value::Int(result.available_len));
        dict.insert("start".to_owned(), net_log_number_value(result.start));
    } else {
        dict.insert("net_error".to_owned(), Value::Int(result.net_error));
    }
    dict
}
