// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/service_worker/service_worker_status_code.h`
//! and of `third_party/blink/common/service_worker/service_worker_status_code.cc`.

/// `blink::ServiceWorkerStatusCode`. The discriminants are the C++ values, which
/// are recorded in histograms, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ServiceWorkerStatusCode {
    /// Operation succeeded.
    Ok = 0,
    /// Generic operation error (more specific error code should be used in
    /// general).
    ErrorFailed = 1,
    /// Operation was aborted (e.g. due to context or child process shutdown).
    ErrorAbort = 2,
    /// Starting a new service worker script context failed.
    ErrorStartWorkerFailed = 3,
    /// Could not find a renderer process to run a service worker.
    ErrorProcessNotFound = 4,
    /// Generic error code to indicate the specified item is not found.
    ErrorNotFound = 5,
    /// Generic error code to indicate the specified item already exists.
    ErrorExists = 6,
    /// Install event handling failed.
    ErrorInstallWorkerFailed = 7,
    /// Activate event handling failed.
    ErrorActivateWorkerFailed = 8,
    /// Sending an IPC to the worker failed (often due to child process is
    /// terminated).
    ErrorIpcFailed = 9,
    /// Operation is failed by network issue.
    ErrorNetwork = 10,
    /// Operation is failed by security issue.
    ErrorSecurity = 11,
    /// Event handling failed (event.waitUntil Promise rejected).
    ErrorEventWaitUntilRejected = 12,
    /// An error triggered by invalid worker state.
    ErrorState = 13,
    /// The Service Worker took too long to finish a task.
    ErrorTimeout = 14,
    /// An error occurred during initial script evaluation.
    ErrorScriptEvaluateFailed = 15,
    /// Generic error to indicate failure to read/write the disk cache.
    ErrorDiskCache = 16,
    /// The worker is in Redundant state.
    ErrorRedundant = 17,
    /// The worker was disallowed (by ContentClient: e.g., due to browser
    /// settings).
    ErrorDisallowed = 18,
    // 19 is obsolete (`kErrorDisabledWorker`).
    /// The arguments to call the API were invalid.
    ErrorInvalidArguments = 20,
    /// The storage operation failed due to a Mojo connection error with the
    /// Storage Service.
    ErrorStorageDisconnected = 21,
    /// The storage data is corrupted.
    ErrorStorageDataCorrupted = 22,
}

/// `ServiceWorkerStatusCode::kMaxValue`, the largest value of the enum.
pub const SERVICE_WORKER_STATUS_CODE_MAX_VALUE: ServiceWorkerStatusCode =
    ServiceWorkerStatusCode::ErrorStorageDataCorrupted;

/// `blink::ServiceWorkerStatusToString`.
pub fn service_worker_status_to_string(status: ServiceWorkerStatusCode) -> &'static str {
    match status {
        ServiceWorkerStatusCode::Ok => "Operation has succeeded",
        ServiceWorkerStatusCode::ErrorFailed => "Operation has failed (unknown reason)",
        ServiceWorkerStatusCode::ErrorAbort => "Operation has been aborted",
        ServiceWorkerStatusCode::ErrorProcessNotFound => {
            "Could not find a renderer process to run a service worker"
        }
        ServiceWorkerStatusCode::ErrorNotFound => "Not found",
        ServiceWorkerStatusCode::ErrorExists => "Already exists",
        ServiceWorkerStatusCode::ErrorStartWorkerFailed => "ServiceWorker cannot be started",
        ServiceWorkerStatusCode::ErrorInstallWorkerFailed => "ServiceWorker failed to install",
        ServiceWorkerStatusCode::ErrorActivateWorkerFailed => "ServiceWorker failed to activate",
        ServiceWorkerStatusCode::ErrorIpcFailed => {
            "IPC connection was closed or IPC error has occurred"
        }
        ServiceWorkerStatusCode::ErrorNetwork => "Operation failed by network issue",
        ServiceWorkerStatusCode::ErrorSecurity => "Operation failed by security issue",
        ServiceWorkerStatusCode::ErrorEventWaitUntilRejected => {
            "ServiceWorker failed to handle event (event.waitUntil Promise rejected)"
        }
        ServiceWorkerStatusCode::ErrorState => "The ServiceWorker state was not valid",
        ServiceWorkerStatusCode::ErrorTimeout => "The ServiceWorker timed out",
        ServiceWorkerStatusCode::ErrorScriptEvaluateFailed => {
            "ServiceWorker script evaluation failed"
        }
        ServiceWorkerStatusCode::ErrorDiskCache => "Disk cache error",
        ServiceWorkerStatusCode::ErrorRedundant => "Redundant worker",
        ServiceWorkerStatusCode::ErrorDisallowed => "Worker disallowed",
        ServiceWorkerStatusCode::ErrorInvalidArguments => "Invalid arguments",
        ServiceWorkerStatusCode::ErrorStorageDisconnected => "Storage operation error",
        ServiceWorkerStatusCode::ErrorStorageDataCorrupted => "Storage data corrupted",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cpp() {
        assert_eq!(ServiceWorkerStatusCode::Ok as i32, 0);
        assert_eq!(ServiceWorkerStatusCode::ErrorDisallowed as i32, 18);
        assert_eq!(ServiceWorkerStatusCode::ErrorInvalidArguments as i32, 20);
        assert_eq!(
            SERVICE_WORKER_STATUS_CODE_MAX_VALUE as i32,
            ServiceWorkerStatusCode::ErrorStorageDataCorrupted as i32
        );
    }

    #[test]
    fn strings_match_cpp() {
        assert_eq!(
            service_worker_status_to_string(ServiceWorkerStatusCode::Ok),
            "Operation has succeeded"
        );
        assert_eq!(
            service_worker_status_to_string(ServiceWorkerStatusCode::ErrorEventWaitUntilRejected),
            "ServiceWorker failed to handle event (event.waitUntil Promise rejected)"
        );
        assert_eq!(
            service_worker_status_to_string(ServiceWorkerStatusCode::ErrorStorageDataCorrupted),
            "Storage data corrupted"
        );
    }
}
