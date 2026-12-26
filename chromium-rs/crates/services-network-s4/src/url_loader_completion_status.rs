// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/network/public/cpp/url_loader_completion_status.h and .cc.
//!
//! The struct is the mojom Rust type, which the `URLLoaderClient` trait uses
//! for `on_complete`. The constructors are functions, since the struct is not
//! defined in this crate. `base::TimeTicks::Now()` is passed in as `now`.
//! `WriteIntoTrace` returns the entries that the C++ writes into the trace
//! dictionary, since perfetto is not ported.
//!
//! The C++ `operator==` compares only some fields, and [`operator_eq`] does the
//! same. The derived `PartialEq` of the mojom type compares all of them.

use chromium_base::time::TimeTicks;
use chromium_mojom::services::network::public::mojom::blocked_by_response_reason::BlockedByResponseReason;
use chromium_mojom::services::network::public::mojom::cors::CorsErrorStatus;
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::{
    BlockedByResponseReasonWrapper, URLLoaderCompletionStatus,
};
use net_base_s2::net_error_list::{ERR_BLOCKED_BY_RESPONSE, ERR_FAILED};

/// `URLLoaderCompletionStatus(int error_code)`: sets `error_code` and the
/// completion time to `now`, which stands for `base::TimeTicks::Now()`.
pub fn from_error_code(error_code: i32, now: TimeTicks) -> URLLoaderCompletionStatus {
    URLLoaderCompletionStatus {
        error_code,
        completion_time: now,
        ..URLLoaderCompletionStatus::default()
    }
}

/// `URLLoaderCompletionStatus(const CorsErrorStatus& error)`: sets ERR_FAILED,
/// the CORS error and the completion time.
pub fn from_cors_error_status(error: CorsErrorStatus, now: TimeTicks) -> URLLoaderCompletionStatus {
    let mut status = from_error_code(ERR_FAILED, now);
    status.cors_error_status = Some(error);
    status
}

/// `URLLoaderCompletionStatus(const mojom::BlockedByResponseReason&)`: sets
/// ERR_BLOCKED_BY_RESPONSE, the reason and the completion time.
pub fn from_blocked_by_response_reason(
    reason: BlockedByResponseReason,
    now: TimeTicks,
) -> URLLoaderCompletionStatus {
    let mut status = from_error_code(ERR_BLOCKED_BY_RESPONSE, now);
    status.blocked_by_response_reason = Some(BlockedByResponseReasonWrapper { reason });
    status
}

/// `URLLoaderCompletionStatus::operator==`. Compares the fields that the C++
/// compares: not `trust_token_operation_status`, `ssl_info` or
/// `resolve_error_info`.
pub fn operator_eq(lhs: &URLLoaderCompletionStatus, rhs: &URLLoaderCompletionStatus) -> bool {
    lhs.error_code == rhs.error_code
        && lhs.extended_error_code == rhs.extended_error_code
        && lhs.exists_in_cache == rhs.exists_in_cache
        && lhs.completion_time == rhs.completion_time
        && lhs.encoded_data_length == rhs.encoded_data_length
        && lhs.encoded_body_length == rhs.encoded_body_length
        && lhs.decoded_body_length == rhs.decoded_body_length
        && lhs.cors_error_status == rhs.cors_error_status
        && lhs.blocked_by_response_reason == rhs.blocked_by_response_reason
        && lhs.should_report_orb_blocking == rhs.should_report_orb_blocking
        && lhs.should_collapse_initiator == rhs.should_collapse_initiator
}

/// `WriteIntoTrace`: the entries of the trace dictionary, in order. Byte
/// counts are saturated to `i64::MAX`, since `InBytes()` is an int64.
pub fn WriteIntoTrace(status: &URLLoaderCompletionStatus) -> Vec<(&'static str, i64)> {
    vec![
        ("error_code", i64::from(status.error_code)),
        ("extended_error_code", i64::from(status.extended_error_code)),
        (
            "encoded_data_length",
            byte_count(status.encoded_data_length.size),
        ),
        (
            "encoded_body_length",
            byte_count(status.encoded_body_length.size),
        ),
        (
            "decoded_body_length",
            byte_count(status.decoded_body_length.size),
        ),
    ]
}

/// `base::ByteSize::InBytes()` as an int64, saturated.
fn byte_count(size: u64) -> i64 {
    i64::try_from(size).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_code_constructor_sets_the_time() {
        let now = TimeTicks::default() + chromium_base::time::TimeDelta::from_secs(5);
        let status = from_error_code(-3, now);
        assert_eq!(-3, status.error_code);
        assert_eq!(now, status.completion_time);
        assert!(status.cors_error_status.is_none());
    }

    #[test]
    fn blocked_constructor_sets_the_error_and_reason() {
        let status = from_blocked_by_response_reason(
            BlockedByResponseReason::kCoepFrameResourceNeedsCoepHeader,
            TimeTicks::default(),
        );
        assert_eq!(ERR_BLOCKED_BY_RESPONSE, status.error_code);
        assert_eq!(
            Some(BlockedByResponseReasonWrapper {
                reason: BlockedByResponseReason::kCoepFrameResourceNeedsCoepHeader,
            }),
            status.blocked_by_response_reason
        );
    }

    #[test]
    fn operator_eq_ignores_the_fields_that_the_cpp_ignores() {
        let a = from_error_code(-1, TimeTicks::default());
        let mut b = a.clone();
        b.resolve_error_info.error = -105;
        b.should_report_orb_blocking = false;
        assert!(operator_eq(&a, &b));
        b.exists_in_cache = true;
        assert!(!operator_eq(&a, &b));
    }

    #[test]
    fn trace_entries_are_in_order() {
        let mut status = from_error_code(-2, TimeTicks::default());
        status.encoded_data_length.size = 7;
        let entries = WriteIntoTrace(&status);
        assert_eq!(
            vec![
                ("error_code", -2),
                ("extended_error_code", 0),
                ("encoded_data_length", 7),
                ("encoded_body_length", 0),
                ("decoded_body_length", 0),
            ],
            entries
        );
    }
}
