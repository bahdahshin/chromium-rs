// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/client_certificates/core/upload_client_error.{h,cc}`.

/// `client_certificates::UploadClientError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum UploadClientError {
    Unknown = 0,
    InvalidKeyParameter = 1,
    SignatureCreationFailed = 2,
    MissingDMToken = 3,
    MissingUploadUrl = 4,
    InvalidUploadUrl = 5,
}

/// `kMaxValue` of `UploadClientError`.
pub const UPLOAD_CLIENT_ERROR_MAX_VALUE: UploadClientError = UploadClientError::InvalidUploadUrl;

/// `client_certificates::HttpCodeOrClientError`: an HTTP code or an error.
pub type HttpCodeOrClientError = Result<i32, UploadClientError>;

/// `client_certificates::UploadClientErrorOr`.
pub type UploadClientErrorOr<T> = Result<T, UploadClientError>;

/// `client_certificates::UploadClientErrorToString`.
pub fn upload_client_error_to_string(error: UploadClientError) -> &'static str {
    match error {
        UploadClientError::Unknown => "Unknown",
        UploadClientError::InvalidKeyParameter => "InvalidKeyParameter",
        UploadClientError::SignatureCreationFailed => "SignatureCreationFailed",
        UploadClientError::MissingDMToken => "MissingDMToken",
        UploadClientError::MissingUploadUrl => "MissingUploadURL",
        UploadClientError::InvalidUploadUrl => "InvalidUploadURL",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_matches_cpp() {
        assert_eq!(
            "Unknown",
            upload_client_error_to_string(UploadClientError::Unknown)
        );
        assert_eq!(
            "InvalidKeyParameter",
            upload_client_error_to_string(UploadClientError::InvalidKeyParameter)
        );
        assert_eq!(
            "SignatureCreationFailed",
            upload_client_error_to_string(UploadClientError::SignatureCreationFailed)
        );
        assert_eq!(
            "MissingDMToken",
            upload_client_error_to_string(UploadClientError::MissingDMToken)
        );
        assert_eq!(
            "MissingUploadURL",
            upload_client_error_to_string(UploadClientError::MissingUploadUrl)
        );
        assert_eq!(
            "InvalidUploadURL",
            upload_client_error_to_string(UploadClientError::InvalidUploadUrl)
        );
    }
}
