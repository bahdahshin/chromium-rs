// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/service_worker/service_worker_status_code.cc`.
//!
//! The enum `ServiceWorkerStatusCode` and its header are ported in
//! `third-party-blink-s3`. This file gives the function of the `.cc` file, which
//! is a thin call to that port.

pub use third_party_blink_s3::service_worker_status_code::ServiceWorkerStatusCode;

/// `blink::ServiceWorkerStatusToString`: the message of a status code.
pub fn service_worker_status_to_string(status: ServiceWorkerStatusCode) -> &'static str {
    third_party_blink_s3::service_worker_status_code::service_worker_status_to_string(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ok_has_its_message() {
        assert_eq!(
            service_worker_status_to_string(ServiceWorkerStatusCode::Ok),
            "Operation has succeeded"
        );
    }

    #[test]
    fn storage_data_corrupted_has_its_message() {
        assert_eq!(
            service_worker_status_to_string(ServiceWorkerStatusCode::ErrorStorageDataCorrupted),
            "Storage data corrupted"
        );
    }
}
