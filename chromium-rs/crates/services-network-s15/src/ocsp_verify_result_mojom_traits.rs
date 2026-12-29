// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/ocsp_verify_result_mojom_traits.h` and
//! `.cc`: the enums and the struct of `bssl::OCSPVerifyResult`.
//!
//! BoringSSL's `openssl/pki/ocsp.h` is not in the source tree of any crate. The
//! enum `OCSPVerifyResult::ResponseStatus` is no crate's type, so it is ported
//! here, as [`OcspResponseStatus`]. The revocation status and the result struct
//! are the types of `net-cert-s6` (`OcspRevocationStatus` and
//! `OcspVerifyResult<R>`, with `R` the response status). The values are the C++
//! names.

use chromium_mojom::services::network::public::mojom::ocsp_verify_result as wire;
use net_cert_s6::revocation_checker::{OcspRevocationStatus, OcspVerifyResult};

/// `bssl::OCSPVerifyResult::ResponseStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OcspResponseStatus {
    NotChecked,
    Missing,
    Provided,
    ErrorResponse,
    BadProducedAt,
    NoMatchingResponse,
    InvalidDate,
    ParseResponseError,
    ParseResponseDataError,
    UnhandledCriticalExtension,
}

/// `EnumTraits<OCSPVerifyResultResponseStatus, ResponseStatus>::ToMojom`.
pub fn response_status_to_mojom(
    status: OcspResponseStatus,
) -> wire::OCSPVerifyResultResponseStatus {
    match status {
        OcspResponseStatus::NotChecked => wire::OCSPVerifyResultResponseStatus::kNotChecked,
        OcspResponseStatus::Missing => wire::OCSPVerifyResultResponseStatus::kMissing,
        OcspResponseStatus::Provided => wire::OCSPVerifyResultResponseStatus::kProvided,
        OcspResponseStatus::ErrorResponse => wire::OCSPVerifyResultResponseStatus::kErrorResponse,
        OcspResponseStatus::BadProducedAt => wire::OCSPVerifyResultResponseStatus::kBadProducedAt,
        OcspResponseStatus::NoMatchingResponse => {
            wire::OCSPVerifyResultResponseStatus::kNoMatchingResponse
        }
        OcspResponseStatus::InvalidDate => wire::OCSPVerifyResultResponseStatus::kInvalidDate,
        OcspResponseStatus::ParseResponseError => {
            wire::OCSPVerifyResultResponseStatus::kParseResponseError
        }
        OcspResponseStatus::ParseResponseDataError => {
            wire::OCSPVerifyResultResponseStatus::kParseResponseDataError
        }
        OcspResponseStatus::UnhandledCriticalExtension => {
            wire::OCSPVerifyResultResponseStatus::kUnhandledCriticalExtension
        }
    }
}

/// `EnumTraits<OCSPVerifyResultResponseStatus, ResponseStatus>::FromMojom`.
pub fn response_status_from_mojom(
    input: wire::OCSPVerifyResultResponseStatus,
) -> OcspResponseStatus {
    match input {
        wire::OCSPVerifyResultResponseStatus::kNotChecked => OcspResponseStatus::NotChecked,
        wire::OCSPVerifyResultResponseStatus::kMissing => OcspResponseStatus::Missing,
        wire::OCSPVerifyResultResponseStatus::kProvided => OcspResponseStatus::Provided,
        wire::OCSPVerifyResultResponseStatus::kErrorResponse => OcspResponseStatus::ErrorResponse,
        wire::OCSPVerifyResultResponseStatus::kBadProducedAt => OcspResponseStatus::BadProducedAt,
        wire::OCSPVerifyResultResponseStatus::kNoMatchingResponse => {
            OcspResponseStatus::NoMatchingResponse
        }
        wire::OCSPVerifyResultResponseStatus::kInvalidDate => OcspResponseStatus::InvalidDate,
        wire::OCSPVerifyResultResponseStatus::kParseResponseError => {
            OcspResponseStatus::ParseResponseError
        }
        wire::OCSPVerifyResultResponseStatus::kParseResponseDataError => {
            OcspResponseStatus::ParseResponseDataError
        }
        wire::OCSPVerifyResultResponseStatus::kUnhandledCriticalExtension => {
            OcspResponseStatus::UnhandledCriticalExtension
        }
    }
}

/// `EnumTraits<OCSPRevocationStatus, OCSPRevocationStatus>::ToMojom`.
pub fn revocation_status_to_mojom(status: OcspRevocationStatus) -> wire::OCSPRevocationStatus {
    match status {
        OcspRevocationStatus::Good => wire::OCSPRevocationStatus::kGood,
        OcspRevocationStatus::Revoked => wire::OCSPRevocationStatus::kRevoked,
        OcspRevocationStatus::Unknown => wire::OCSPRevocationStatus::kUnknown,
    }
}

/// `EnumTraits<OCSPRevocationStatus, OCSPRevocationStatus>::FromMojom`.
pub fn revocation_status_from_mojom(input: wire::OCSPRevocationStatus) -> OcspRevocationStatus {
    match input {
        wire::OCSPRevocationStatus::kGood => OcspRevocationStatus::Good,
        wire::OCSPRevocationStatus::kRevoked => OcspRevocationStatus::Revoked,
        wire::OCSPRevocationStatus::kUnknown => OcspRevocationStatus::Unknown,
    }
}

/// `StructTraits<OCSPVerifyResultDataView, bssl::OCSPVerifyResult>`: the two
/// fields, as a wire struct.
pub fn ocsp_verify_result_to_mojom(
    result: &OcspVerifyResult<OcspResponseStatus>,
) -> wire::OCSPVerifyResult {
    wire::OCSPVerifyResult {
        response_status: response_status_to_mojom(result.response_status),
        revocation_status: revocation_status_to_mojom(result.revocation_status),
    }
}

/// `StructTraits<OCSPVerifyResultDataView, bssl::OCSPVerifyResult>::Read`.
pub fn ocsp_verify_result_from_mojom(
    data: wire::OCSPVerifyResult,
) -> OcspVerifyResult<OcspResponseStatus> {
    OcspVerifyResult {
        response_status: response_status_from_mojom(data.response_status),
        revocation_status: revocation_status_from_mojom(data.revocation_status),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_response_status_round_trips() {
        for status in [
            OcspResponseStatus::NotChecked,
            OcspResponseStatus::Missing,
            OcspResponseStatus::Provided,
            OcspResponseStatus::ErrorResponse,
            OcspResponseStatus::BadProducedAt,
            OcspResponseStatus::NoMatchingResponse,
            OcspResponseStatus::InvalidDate,
            OcspResponseStatus::ParseResponseError,
            OcspResponseStatus::ParseResponseDataError,
            OcspResponseStatus::UnhandledCriticalExtension,
        ] {
            assert_eq!(
                response_status_from_mojom(response_status_to_mojom(status)),
                status
            );
        }
    }

    #[test]
    fn result_round_trips() {
        let result = OcspVerifyResult {
            response_status: OcspResponseStatus::Provided,
            revocation_status: OcspRevocationStatus::Revoked,
        };
        let back = ocsp_verify_result_from_mojom(ocsp_verify_result_to_mojom(&result));
        assert_eq!(back, result);
    }
}
