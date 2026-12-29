// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/password_store_backend_metrics_recorder.h`
//! and `.cc`.
//!
//! The histograms go to a `Histograms` that the caller passes in, instead of
//! the global UMA functions. Time comes from a `Clock`.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;

use crate::android_backend_error::{AndroidBackendError, AndroidBackendErrorType};

/// The prefix of every histogram name.
const METRIC_PREFIX: &str = "PasswordManager.PasswordStore";

/// `password_manager::MethodName`, `base::StrongAlias<std::string>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodName(pub String);

/// `password_manager::BackendInfix`, `base::StrongAlias<std::string>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackendInfix(pub String);

/// `password_manager::ErrorFromPasswordStoreOrAndroidBackend`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorFromPasswordStoreOrAndroidBackend {
    PasswordStoreBackend(PasswordStoreBackendError),
    AndroidBackend(AndroidBackendError),
}

/// `PasswordStoreBackendMetricsRecorder::SuccessStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuccessStatus {
    Success,
    Error,
    CancelledTimeout,
    CancelledPwdSyncStateChanged,
}

/// `PasswordStoreBackendMetricsRecorder::PasswordStoreAndroidBackendType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordStoreAndroidBackendType {
    Local,
    Account,
    None,
}

/// The values of the request status histogram. They are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StoreBackendRequestStatus {
    RequestIssued = 0,
    Timeout = 1,
    Completed = 2,
    /// The request was cancelled because the sync or sign-in status changed,
    /// so its destination storage became invalid.
    CancelledPwdSyncStateChanged = 3,
}

/// `HasRunToCompletion`: whether the job ran to the end, so that its latency
/// is recorded.
fn has_run_to_completion(success_status: SuccessStatus) -> bool {
    match success_status {
        SuccessStatus::Success | SuccessStatus::Error => true,
        SuccessStatus::CancelledTimeout | SuccessStatus::CancelledPwdSyncStateChanged => false,
    }
}

/// The state of a recorder that was created with a job's parameters.
struct Recording {
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    backend_infix: BackendInfix,
    method_name: MethodName,
    store_type: PasswordStoreAndroidBackendType,
    start: Time,
}

impl Recording {
    fn has_store_type(&self) -> bool {
        self.store_type != PasswordStoreAndroidBackendType::None
    }

    /// `GetStoreInfix()`: the backend infix with `.Local` or `.Account`.
    /// Called only when there is a store type.
    fn store_infix(&self) -> String {
        match self.store_type {
            PasswordStoreAndroidBackendType::Account => format!("{}.Account", self.backend_infix.0),
            PasswordStoreAndroidBackendType::Local => format!("{}.Local", self.backend_infix.0),
            PasswordStoreAndroidBackendType::None => String::new(),
        }
    }

    /// The infixes for the overall and backend specific histograms, and for
    /// the store type when there is one.
    fn possible_infixes(&self) -> Vec<String> {
        let mut infixes = vec!["Backend".to_owned(), self.backend_infix.0.clone()];
        if self.has_store_type() {
            infixes.push(self.store_infix());
        }
        infixes
    }

    /// Records `value` in each of `names`.
    fn record_all(&self, names: &[String], value: i64) {
        for name in names {
            self.histograms.record(name, value);
        }
    }

    /// `RecordRequestStatus`.
    fn record_request_status(&self, request_status: StoreBackendRequestStatus) {
        let names: Vec<String> = self
            .possible_infixes()
            .iter()
            .map(|infix| format!("{METRIC_PREFIX}{infix}.{}", self.method_name.0))
            .collect();
        self.record_all(&names, request_status as i64);
    }

    /// `RecordSuccess`.
    fn record_success(&self, success_status: SuccessStatus) {
        let success = i64::from(success_status == SuccessStatus::Success);
        if self.has_store_type() {
            self.histograms.record(
                &format!("{METRIC_PREFIX}{}.Success", self.store_infix()),
                success,
            );
        }
        let names: Vec<String> = self
            .possible_infixes()
            .iter()
            .map(|infix| format!("{METRIC_PREFIX}{infix}.{}.Success", self.method_name.0))
            .collect();
        self.record_all(&names, success);
    }

    /// `RecordErrorCode`.
    fn record_error_code(&self, backend_error: &AndroidBackendError) {
        let error_type = backend_error.r#type as i64;
        let method = &self.method_name.0;
        self.histograms.record(
            &format!("{METRIC_PREFIX}AndroidBackend.ErrorCode"),
            error_type,
        );
        self.histograms.record(
            &format!("{METRIC_PREFIX}{}.{method}.ErrorCode", self.backend_infix.0),
            error_type,
        );
        if self.has_store_type() {
            let store = self.store_infix();
            self.histograms
                .record(&format!("{METRIC_PREFIX}{store}.ErrorCode"), error_type);
            self.histograms.record(
                &format!("{METRIC_PREFIX}{store}.{method}.ErrorCode"),
                error_type,
            );
        }
        if backend_error.r#type == AndroidBackendErrorType::ExternalError {
            // The C++ DCHECKs that the code is present. Without it, this panics.
            let Some(api_error_code) = backend_error.api_error_code else {
                panic!("an ExternalError must have an api_error_code");
            };
            self.record_api_error_code(api_error_code);
        }
        if let Some(connection_result_code) = backend_error.connection_result_code {
            self.record_connection_result_code(connection_result_code);
        }
    }

    /// `RecordLatency`. The latency is recorded in milliseconds.
    fn record_latency(&self) {
        let duration = self.elapsed();
        let names: Vec<String> = self
            .possible_infixes()
            .iter()
            .map(|infix| format!("{METRIC_PREFIX}{infix}.{}.Latency", self.method_name.0))
            .collect();
        self.record_all(&names, duration.in_millis());
    }

    /// `RecordApiErrorCode`.
    fn record_api_error_code(&self, api_error_code: i32) {
        let method = &self.method_name.0;
        let value = i64::from(api_error_code);
        self.histograms
            .record(&format!("{METRIC_PREFIX}AndroidBackend.APIError"), value);
        self.histograms.record(
            &format!("{METRIC_PREFIX}{}.{method}.APIError", self.backend_infix.0),
            value,
        );
        if self.has_store_type() {
            let store = self.store_infix();
            self.histograms
                .record(&format!("{METRIC_PREFIX}{store}.APIError"), value);
            self.histograms
                .record(&format!("{METRIC_PREFIX}{store}.{method}.APIError"), value);
        }
    }

    /// `RecordConnectionResultCode`.
    fn record_connection_result_code(&self, connection_result_code: i32) {
        let method = &self.method_name.0;
        let value = i64::from(connection_result_code);
        self.histograms.record(
            &format!("{METRIC_PREFIX}AndroidBackend.ConnectionResultCode"),
            value,
        );
        self.histograms.record(
            &format!(
                "{METRIC_PREFIX}{}.{method}.ConnectionResultCode",
                self.backend_infix.0
            ),
            value,
        );
        if self.has_store_type() {
            let store = self.store_infix();
            self.histograms.record(
                &format!("{METRIC_PREFIX}{store}.{method}.ConnectionResultCode"),
                value,
            );
        }
    }

    /// `GetElapsedTimeSinceCreation`.
    fn elapsed(&self) -> TimeDelta {
        self.clock.now() - self.start
    }
}

/// Records metrics for an asynchronous job or a series of jobs. The job is
/// expected to have started when the recorder is created. Latency is reported
/// in `record_metrics` under that assumption.
///
/// The C++ default constructor sets `start_` to the current time, but leaves
/// `store_type_` uninitialized, so there is no behaviour to copy for its
/// histograms. A recorder made with `default()` has no clock and no job. It
/// records nothing, and its elapsed time is zero. Use `new` to record.
#[derive(Default)]
pub struct PasswordStoreBackendMetricsRecorder {
    recording: Option<Recording>,
}

impl PasswordStoreBackendMetricsRecorder {
    /// Constructs a new recorder and immediately records a request status of
    /// `RequestIssued`, to indicate a new request is started.
    pub fn new(
        histograms: Histograms,
        clock: Rc<dyn Clock>,
        backend_infix: BackendInfix,
        method_name: MethodName,
        store_type: PasswordStoreAndroidBackendType,
    ) -> Self {
        let start = clock.now();
        let recording = Recording {
            histograms,
            clock,
            backend_infix,
            method_name,
            store_type,
            start,
        };
        recording.record_request_status(StoreBackendRequestStatus::RequestIssued);
        Self {
            recording: Some(recording),
        }
    }

    /// Records the metrics for the success status, the latency, and the error
    /// code if `error` is an Android backend error.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `error` is given with a success status. Panics
    /// if `error` is an `ExternalError` without an API error code, as the C++
    /// `CHECK` does.
    pub fn record_metrics(
        &self,
        success_status: SuccessStatus,
        error: Option<ErrorFromPasswordStoreOrAndroidBackend>,
    ) {
        let Some(recording) = &self.recording else {
            return;
        };
        recording.record_success(success_status);
        if has_run_to_completion(success_status) {
            recording.record_latency();
            recording.record_request_status(StoreBackendRequestStatus::Completed);
        } else if success_status == SuccessStatus::CancelledTimeout {
            recording.record_request_status(StoreBackendRequestStatus::Timeout);
        } else if success_status == SuccessStatus::CancelledPwdSyncStateChanged {
            recording
                .record_request_status(StoreBackendRequestStatus::CancelledPwdSyncStateChanged);
        }
        if let Some(error) = error {
            debug_assert_ne!(success_status, SuccessStatus::Success);
            if let ErrorFromPasswordStoreOrAndroidBackend::AndroidBackend(backend_error) = error {
                recording.record_error_code(&backend_error);
            }
        }
    }

    /// Returns the delta between creating this recorder and calling this method.
    pub fn get_elapsed_time_since_creation(&self) -> TimeDelta {
        self.recording
            .as_ref()
            .map_or_else(TimeDelta::default, Recording::elapsed)
    }
}

#[cfg(test)]
mod tests;
