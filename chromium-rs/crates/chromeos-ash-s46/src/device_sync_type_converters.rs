// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/device_sync_type_converters.{h,cc}`:
//! converts the error of a network request to its mojom result.

use chromeos_ash_s39::network_request_error::NetworkRequestError;
use chromium_mojom::chromeos::ash::services::device_sync::public::mojom::device_sync::NetworkRequestResult;

/// `TypeConverter<mojom::NetworkRequestResult, NetworkRequestError>::Convert`.
pub fn convert_network_request_error(error: NetworkRequestError) -> NetworkRequestResult {
    match error {
        NetworkRequestError::Offline => NetworkRequestResult::kOffline,
        NetworkRequestError::EndpointNotFound => NetworkRequestResult::kEndpointNotFound,
        NetworkRequestError::AuthenticationError => NetworkRequestResult::kAuthenticationError,
        NetworkRequestError::BadRequest => NetworkRequestResult::kBadRequest,
        NetworkRequestError::ResponseMalformed => NetworkRequestResult::kResponseMalformed,
        NetworkRequestError::InternalServerError => NetworkRequestResult::kInternalServerError,
        NetworkRequestError::Unknown => NetworkRequestResult::kUnknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_has_its_result() {
        assert_eq!(
            convert_network_request_error(NetworkRequestError::Offline),
            NetworkRequestResult::kOffline
        );
        assert_eq!(
            convert_network_request_error(NetworkRequestError::EndpointNotFound),
            NetworkRequestResult::kEndpointNotFound
        );
        assert_eq!(
            convert_network_request_error(NetworkRequestError::AuthenticationError),
            NetworkRequestResult::kAuthenticationError
        );
        assert_eq!(
            convert_network_request_error(NetworkRequestError::BadRequest),
            NetworkRequestResult::kBadRequest
        );
        assert_eq!(
            convert_network_request_error(NetworkRequestError::ResponseMalformed),
            NetworkRequestResult::kResponseMalformed
        );
        assert_eq!(
            convert_network_request_error(NetworkRequestError::InternalServerError),
            NetworkRequestResult::kInternalServerError
        );
        assert_eq!(
            convert_network_request_error(NetworkRequestError::Unknown),
            NetworkRequestResult::kUnknown
        );
    }
}
