// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/tachyon_response.{h,cc}`.
//!
//! The C++ class has three constructors. They are [`TachyonResponse::from_status`],
//! [`TachyonResponse::from_rpc_code`] and [`TachyonResponse::from_net_result`].

use net_base_s2::net_error_list::{ERR_HTTP_RESPONSE_CODE_FAILURE, OK};
use net_http_s1::http_status_code::HttpStatusCode;

/// `TachyonResponse::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    HttpError,
    NetworkError,
    InternalError,
    AuthError,
    Timeout,
}

/// `babelorca::TachyonResponse`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TachyonResponse {
    status: Status,
    response_body: Vec<u8>,
    error_message: String,
}

/// `network::IsSuccessfulStatus()` from `services/network/public/cpp/header_util.h`.
/// That header is in no crate, and this function is one comparison, so it is
/// written out here. It is true for the 2xx codes.
fn is_successful_status(status: i32) -> bool {
    (200..300).contains(&status)
}

impl TachyonResponse {
    /// `TachyonResponse(Status status)`. The body and the error message are empty.
    pub fn from_status(status: Status) -> Self {
        Self {
            status,
            response_body: Vec::new(),
            error_message: String::new(),
        }
    }

    /// `TachyonResponse(int rpc_code, const std::string& error_message)`.
    /// Code 0 is OK, code 16 is unauthenticated, and every other code is an HTTP
    /// error.
    pub fn from_rpc_code(rpc_code: i32, error_message: &str) -> Self {
        const K_OK_CODE: i32 = 0;
        const K_UNAUTHENTICATED_CODE: i32 = 16;
        let status = match rpc_code {
            K_OK_CODE => Status::Ok,
            K_UNAUTHENTICATED_CODE => Status::AuthError,
            _ => Status::HttpError,
        };
        Self {
            status,
            response_body: Vec::new(),
            error_message: error_message.to_owned(),
        }
    }

    /// `TachyonResponse(int net_error, std::optional<int> http_status_code,
    /// std::optional<std::string> response_body)`.
    ///
    /// `response_body` is `None` when the C++ passes `std::nullopt`. It is kept
    /// only for a successful status, as in the C++.
    pub fn from_net_result(
        net_error: i32,
        http_status_code: Option<i32>,
        response_body: Option<Vec<u8>>,
    ) -> Self {
        let mut response = Self::from_status(Status::Ok);
        if net_error != OK && net_error != ERR_HTTP_RESPONSE_CODE_FAILURE {
            response.status = Status::NetworkError;
            return response;
        }
        let Some(code) = http_status_code else {
            response.status = Status::InternalError;
            return response;
        };
        if code == HttpStatusCode::HTTP_UNAUTHORIZED.0 {
            response.status = Status::AuthError;
            return response;
        }
        if !is_successful_status(code) {
            response.status = Status::HttpError;
            return response;
        }
        response.response_body = response_body.unwrap_or_default();
        response.status = Status::Ok;
        response
    }

    /// `ok()`: true when the status is `Status::Ok`.
    pub fn ok(&self) -> bool {
        self.status == Status::Ok
    }

    /// `status()`.
    pub fn status(&self) -> Status {
        self.status
    }

    /// `response_body()`. Empty when there is no response body. The C++ body is a
    /// `std::string` that can hold any bytes, such as an encoded proto message.
    pub fn response_body(&self) -> &[u8] {
        &self.response_body
    }

    /// `error_message()`. Empty when there is no error message.
    pub fn error_message(&self) -> &str {
        &self.error_message
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::ERR_TOO_MANY_RETRIES;

    #[derive(Debug)]
    struct TestCase {
        net_error: i32,
        http_status_code: Option<i32>,
        response_body: &'static [u8],
        expected_status: Status,
    }

    #[test]
    fn internal_error_status() {
        let response = TachyonResponse::from_status(Status::InternalError);
        assert!(!response.ok());
        assert_eq!(response.status(), Status::InternalError);
        assert!(response.error_message().is_empty());
        assert!(response.response_body().is_empty());
    }

    #[test]
    fn ok_rpc_code() {
        let response = TachyonResponse::from_rpc_code(0, "");
        assert!(response.ok());
        assert_eq!(response.status(), Status::Ok);
        assert!(response.error_message().is_empty());
        assert!(response.response_body().is_empty());
    }

    #[test]
    fn auth_error_rpc_code() {
        let response = TachyonResponse::from_rpc_code(16, "auth error");
        assert!(!response.ok());
        assert_eq!(response.status(), Status::AuthError);
        assert_eq!(response.error_message(), "auth error");
        assert!(response.response_body().is_empty());
    }

    #[test]
    fn other_rpc_code() {
        let response = TachyonResponse::from_rpc_code(8, "resource exhausted");
        assert!(!response.ok());
        assert_eq!(response.status(), Status::HttpError);
        assert_eq!(response.error_message(), "resource exhausted");
        assert!(response.response_body().is_empty());
    }

    #[test]
    fn http_header() {
        let cases = [
            TestCase {
                net_error: ERR_TOO_MANY_RETRIES,
                http_status_code: None,
                response_body: b"",
                expected_status: Status::NetworkError,
            },
            TestCase {
                net_error: OK,
                http_status_code: None,
                response_body: b"",
                expected_status: Status::InternalError,
            },
            TestCase {
                net_error: ERR_HTTP_RESPONSE_CODE_FAILURE,
                http_status_code: Some(HttpStatusCode::HTTP_UNAUTHORIZED.0),
                response_body: b"",
                expected_status: Status::AuthError,
            },
            TestCase {
                net_error: ERR_HTTP_RESPONSE_CODE_FAILURE,
                http_status_code: Some(HttpStatusCode::HTTP_PRECONDITION_FAILED.0),
                response_body: b"",
                expected_status: Status::HttpError,
            },
            TestCase {
                net_error: ERR_HTTP_RESPONSE_CODE_FAILURE,
                http_status_code: Some(HttpStatusCode::HTTP_OK.0),
                response_body: b"response",
                expected_status: Status::Ok,
            },
        ];
        for case in &cases {
            // The C++ passes every body as a value, even an empty one.
            let response = TachyonResponse::from_net_result(
                case.net_error,
                case.http_status_code,
                Some(case.response_body.to_owned()),
            );
            assert_eq!(response.status(), case.expected_status, "{case:?}");
            assert_eq!(response.response_body(), case.response_body, "{case:?}");
            assert!(response.error_message().is_empty(), "{case:?}");
        }
    }

    #[test]
    fn non_2xx_codes_are_http_errors() {
        // The C++ range is [200, 300). 299 is OK and 300 is an error.
        let ok = TachyonResponse::from_net_result(OK, Some(299), Some(b"b".to_vec()));
        assert_eq!(ok.status(), Status::Ok);
        let redirect = TachyonResponse::from_net_result(OK, Some(300), Some(b"b".to_vec()));
        assert_eq!(redirect.status(), Status::HttpError);
        assert!(redirect.response_body().is_empty());
    }
}
