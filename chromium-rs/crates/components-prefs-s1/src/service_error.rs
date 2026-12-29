// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `unexportable_keys::ServiceError`, from
//! `components/unexportable_keys/service_error.h` and `.cc`.
//!
//! The enum is the one generated from the Mojo definition, which is the same
//! enum as in the C++ header.

pub use chromium_mojom::components::unexportable_keys::mojom::unexportable_key_service::ServiceError;

/// `base::expected<Result, ServiceError>`.
pub type ServiceErrorOr<Result> = std::result::Result<Result, ServiceError>;

/// `kNoServiceErrorForMetrics`: zero, reserved for histograms. It is not a
/// `ServiceError`.
pub const NO_SERVICE_ERROR_FOR_METRICS: i32 = 0;

/// Whether retrying the operation later cannot succeed.
pub fn is_persistent_error(error: ServiceError) -> bool {
    match error {
        ServiceError::kCryptoApiFailed
        | ServiceError::kKeyNotFound
        | ServiceError::kKeyCollision
        | ServiceError::kNoKeyProvider
        | ServiceError::kAlgorithmNotSupported
        | ServiceError::kVerifySignatureFailed
        | ServiceError::kOperationNotSupported => true,
        ServiceError::kKeyNotReady | ServiceError::kOperationCancelled => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persistence_of_each_error() {
        assert!(is_persistent_error(ServiceError::kCryptoApiFailed));
        assert!(is_persistent_error(ServiceError::kOperationNotSupported));
        assert!(!is_persistent_error(ServiceError::kKeyNotReady));
        assert!(!is_persistent_error(ServiceError::kOperationCancelled));
    }
}
