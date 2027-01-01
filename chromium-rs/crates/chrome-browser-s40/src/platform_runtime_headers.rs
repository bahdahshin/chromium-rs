// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/request_header_integrity/platform_runtime_headers.{h,cc}`.
//!
//! The C++ keeps one process-wide instance, made by `base::NoDestructor`.
//! [`PlatformRuntimeHeaders::get_instance`] returns a `static`. The tests use
//! their own instances with [`PlatformRuntimeHeaders::new`], so that they do not
//! affect each other when they run in parallel.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use http_util::{is_valid_header_name, is_valid_header_value};
use net_http_s1::http_request_headers::HttpRequestHeaders;

/// What [`PlatformRuntimeHeaders::apply`] did. The values are those of the C++
/// enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformRuntimeApplyResult {
    /// No headers have been published to this process yet, so the request goes
    /// out with whatever the throttle itself set.
    Unavailable = 0,
    /// Headers are available but the request carried none of them, so there was
    /// nothing to overwrite.
    NotApplicable = 1,
    /// At least one header was modified.
    Applied = 2,
}

impl PlatformRuntimeApplyResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: PlatformRuntimeApplyResult = PlatformRuntimeApplyResult::Applied;
}

/// The headers that the platform runtime has computed for requests.
#[derive(Debug, Default)]
pub struct PlatformRuntimeHeaders {
    headers: Mutex<HttpRequestHeaders>,
}

static INSTANCE: OnceLock<PlatformRuntimeHeaders> = OnceLock::new();

impl PlatformRuntimeHeaders {
    /// An instance with no headers. `GetInstance()` has one of these for the
    /// whole process.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// `PlatformRuntimeHeaders::GetInstance()`: the instance of this process.
    pub fn get_instance() -> &'static PlatformRuntimeHeaders {
        INSTANCE.get_or_init(PlatformRuntimeHeaders::new)
    }

    /// The lock of the headers. A panic in another thread does not stop the
    /// headers from being used, as `base::AutoLock` does not either.
    fn lock(&self) -> MutexGuard<'_, HttpRequestHeaders> {
        self.headers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Replaces the current headers. Headers with an invalid name or value are
    /// left out. If none is left, the holder is cleared.
    pub fn set(&self, headers: &HttpRequestHeaders) {
        let mut valid_headers = HttpRequestHeaders::new();
        for header in headers.get_header_vector() {
            if !is_valid_header_name(&header.key) || !is_valid_header_value(&header.value) {
                continue;
            }
            valid_headers.set_header(&header.key, &header.value);
        }
        *self.lock() = valid_headers;
    }

    /// Overwrites those headers in `headers` for which the library produced a
    /// value. A header is only overwritten if the request already has it. If
    /// `headers` is `None`, the result is `NotApplicable` when headers are
    /// published, as in the C++.
    pub fn apply(&self, headers: Option<&mut HttpRequestHeaders>) -> PlatformRuntimeApplyResult {
        let published = self.lock();
        if published.is_empty() {
            return PlatformRuntimeApplyResult::Unavailable;
        }
        let Some(headers) = headers else {
            return PlatformRuntimeApplyResult::NotApplicable;
        };
        let mut applied = false;
        for header in published.get_header_vector() {
            if headers.has_header(&header.key) {
                headers.set_header(&header.key, &header.value);
                applied = true;
            }
        }
        if applied {
            PlatformRuntimeApplyResult::Applied
        } else {
            PlatformRuntimeApplyResult::NotApplicable
        }
    }

    /// Removes all headers.
    pub fn reset_for_testing(&self) {
        self.lock().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_headers(name: &[u8], value: &[u8]) -> HttpRequestHeaders {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header_without_check_for_testing(name, value);
        headers
    }

    fn fresh() -> PlatformRuntimeHeaders {
        PlatformRuntimeHeaders::new()
    }

    #[test]
    fn no_block_leaves_request_untouched() {
        let runtime = fresh();
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"X-Test", b"original");
        assert_eq!(
            PlatformRuntimeApplyResult::Unavailable,
            runtime.apply(Some(&mut headers))
        );
        assert_eq!(Some(b"original".to_vec()), headers.get_header(b"X-Test"));
    }

    #[test]
    fn overwrites_header_already_present() {
        let runtime = fresh();
        runtime.set(&make_headers(b"X-Test", b"computed"));
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"X-Test", b"original");
        assert_eq!(
            PlatformRuntimeApplyResult::Applied,
            runtime.apply(Some(&mut headers))
        );
        assert_eq!(Some(b"computed".to_vec()), headers.get_header(b"X-Test"));
    }

    #[test]
    fn does_not_add_missing_header() {
        // The library only ever rewrites a header the request already carries.
        // Adding one here would change which requests are marked at all.
        let runtime = fresh();
        runtime.set(&make_headers(b"X-Test", b"computed"));
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"X-Other", b"untouched");
        assert_eq!(
            PlatformRuntimeApplyResult::NotApplicable,
            runtime.apply(Some(&mut headers))
        );
        assert!(!headers.has_header(b"X-Test"));
        assert_eq!(Some(b"untouched".to_vec()), headers.get_header(b"X-Other"));
    }

    #[test]
    fn header_name_match_is_case_insensitive() {
        let runtime = fresh();
        runtime.set(&make_headers(b"x-test", b"computed"));
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"X-Test", b"original");
        assert_eq!(
            PlatformRuntimeApplyResult::Applied,
            runtime.apply(Some(&mut headers))
        );
        assert_eq!(Some(b"computed".to_vec()), headers.get_header(b"X-Test"));
    }

    #[test]
    fn empty_headers_clears_holder() {
        let runtime = fresh();
        runtime.set(&make_headers(b"X-Test", b"computed"));
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"X-Test", b"original");
        assert_eq!(
            PlatformRuntimeApplyResult::Applied,
            runtime.apply(Some(&mut headers))
        );
        runtime.set(&HttpRequestHeaders::new());
        assert_eq!(
            PlatformRuntimeApplyResult::Unavailable,
            runtime.apply(Some(&mut headers))
        );
    }

    #[test]
    fn garbage_is_rejected_rather_than_stamped() {
        let runtime = fresh();
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"X-Test", b"original");
        runtime.set(&make_headers(b"invalid header name with spaces", b"value"));
        assert_eq!(
            PlatformRuntimeApplyResult::Unavailable,
            runtime.apply(Some(&mut headers))
        );
        runtime.set(&make_headers(b"X-Test", b"invalid\r\nvalue"));
        assert_eq!(
            PlatformRuntimeApplyResult::Unavailable,
            runtime.apply(Some(&mut headers))
        );
        assert_eq!(Some(b"original".to_vec()), headers.get_header(b"X-Test"));
    }

    #[test]
    fn latest_value_wins() {
        let runtime = fresh();
        runtime.set(&make_headers(b"X-Test", b"first"));
        runtime.set(&make_headers(b"X-Test", b"second"));
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"X-Test", b"original");
        runtime.apply(Some(&mut headers));
        assert_eq!(Some(b"second".to_vec()), headers.get_header(b"X-Test"));
    }

    #[test]
    fn missing_request_headers_are_not_applicable_when_published() {
        let runtime = fresh();
        assert_eq!(PlatformRuntimeApplyResult::Unavailable, runtime.apply(None));
        runtime.set(&make_headers(b"X-Test", b"computed"));
        assert_eq!(
            PlatformRuntimeApplyResult::NotApplicable,
            runtime.apply(None)
        );
    }

    #[test]
    fn reset_for_testing_clears_the_headers() {
        let runtime = fresh();
        runtime.set(&make_headers(b"X-Test", b"computed"));
        runtime.reset_for_testing();
        assert_eq!(PlatformRuntimeApplyResult::Unavailable, runtime.apply(None));
    }

    #[test]
    fn apply_result_values_match_the_cpp_enum() {
        assert_eq!(0, PlatformRuntimeApplyResult::Unavailable as i32);
        assert_eq!(1, PlatformRuntimeApplyResult::NotApplicable as i32);
        assert_eq!(2, PlatformRuntimeApplyResult::Applied as i32);
        assert_eq!(
            PlatformRuntimeApplyResult::Applied,
            PlatformRuntimeApplyResult::MAX_VALUE
        );
    }

    #[test]
    fn process_instance_is_shared() {
        let first = PlatformRuntimeHeaders::get_instance();
        let second = PlatformRuntimeHeaders::get_instance();
        assert!(std::ptr::eq(first, second));
    }
}
