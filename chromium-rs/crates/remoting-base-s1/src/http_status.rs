// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Status of an HTTP request. Ports `remoting/base/http_status.{h,cc}`.

use std::sync::OnceLock;

use chromium_proto::remoting::base::protobuf_http_client_messages::Status as ProtobufStatus;
use net_base_s2::net_error_list::{
    ERR_CONNECTION_TIMED_OUT, ERR_INVALID_ARGUMENT, ERR_INVALID_AUTH_CREDENTIALS,
    ERR_INVALID_RESPONSE, ERR_MISSING_AUTH_CREDENTIALS, ERR_NOT_IMPLEMENTED, ERR_TIMED_OUT,
    OK as NET_OK,
};
use net_base_s2::net_errors::error_to_string;
use net_http_s1::http_status_code::{
    get_http_reason_phrase, HttpStatusCode, UNKNOWN_STATUS_CODE_REASON,
};

/// `HttpStatus`: the result of an HTTP request, with the same codes as gRPC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpStatus {
    error_code: Code,
    error_message: String,
    response_body: String,
}

/// `HttpStatus::Code`. The values are those of gRPC. This is a number with
/// named constants, so that values the port does not list are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Code(pub i32);

impl Code {
    pub const OK: Code = Code(0);
    pub const CANCELLED: Code = Code(1);
    pub const UNKNOWN: Code = Code(2);
    pub const INVALID_ARGUMENT: Code = Code(3);
    pub const DEADLINE_EXCEEDED: Code = Code(4);
    pub const NOT_FOUND: Code = Code(5);
    pub const ALREADY_EXISTS: Code = Code(6);
    pub const PERMISSION_DENIED: Code = Code(7);
    pub const RESOURCE_EXHAUSTED: Code = Code(8);
    pub const FAILED_PRECONDITION: Code = Code(9);
    pub const ABORTED: Code = Code(10);
    pub const OUT_OF_RANGE: Code = Code(11);
    pub const UNIMPLEMENTED: Code = Code(12);
    pub const INTERNAL: Code = Code(13);
    pub const UNAVAILABLE: Code = Code(14);
    pub const DATA_LOSS: Code = Code(15);
    pub const UNAUTHENTICATED: Code = Code(16);
    pub const NETWORK_ERROR: Code = Code(17);
    /// `kMinValue`.
    pub const MIN_VALUE: Code = Code::OK;
    /// `kMaxValue`.
    pub const MAX_VALUE: Code = Code::NETWORK_ERROR;
}

/// Maps an HTTP status code to the client code (a `DCHECK` in C++ that the
/// code is positive).
fn http_status_code_to_client_code(http_status_code: HttpStatusCode) -> Code {
    debug_assert!(0 < http_status_code.0);
    match http_status_code {
        HttpStatusCode::HTTP_OK => Code::OK,
        HttpStatusCode::HTTP_BAD_REQUEST => Code::INVALID_ARGUMENT,
        HttpStatusCode::HTTP_GATEWAY_TIMEOUT | HttpStatusCode::HTTP_REQUEST_TIMEOUT => {
            Code::DEADLINE_EXCEEDED
        }
        HttpStatusCode::HTTP_NOT_FOUND => Code::NOT_FOUND,
        HttpStatusCode::HTTP_CONFLICT => Code::ALREADY_EXISTS,
        HttpStatusCode::HTTP_FORBIDDEN => Code::PERMISSION_DENIED,
        HttpStatusCode::HTTP_UNAUTHORIZED => Code::UNAUTHENTICATED,
        HttpStatusCode::HTTP_TOO_MANY_REQUESTS => Code::RESOURCE_EXHAUSTED,
        HttpStatusCode::HTTP_PRECONDITION_FAILED => Code::FAILED_PRECONDITION,
        HttpStatusCode::HTTP_NOT_IMPLEMENTED => Code::UNIMPLEMENTED,
        HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR => Code::INTERNAL,
        HttpStatusCode::HTTP_SERVICE_UNAVAILABLE => Code::UNAVAILABLE,
        _ => Code::UNKNOWN,
    }
}

/// Maps a network error to the client code (a `DCHECK` in C++ that the error
/// is negative and is not `ERR_HTTP_RESPONSE_CODE_FAILURE`).
fn net_error_to_client_code(net_error: i32) -> Code {
    debug_assert!(0 > net_error);
    debug_assert!(
        net_error != net_base_s2::net_error_list::ERR_HTTP_RESPONSE_CODE_FAILURE,
        "Use the HttpStatusCode overload"
    );
    // See: net/base/net_error_list.h
    if (-199..=-100).contains(&net_error) {
        return Code::NETWORK_ERROR;
    }
    match net_error {
        NET_OK => Code::OK,
        ERR_INVALID_ARGUMENT => Code::INVALID_ARGUMENT,
        ERR_CONNECTION_TIMED_OUT | ERR_TIMED_OUT => Code::DEADLINE_EXCEEDED,
        ERR_INVALID_AUTH_CREDENTIALS => Code::PERMISSION_DENIED,
        ERR_MISSING_AUTH_CREDENTIALS => Code::UNAUTHENTICATED,
        ERR_NOT_IMPLEMENTED => Code::UNIMPLEMENTED,
        ERR_INVALID_RESPONSE => Code::INTERNAL,
        _ => Code::UNKNOWN,
    }
}

impl HttpStatus {
    /// The predefined OK instance (`HttpStatus::OK()`).
    pub fn ok_instance() -> &'static HttpStatus {
        static OK_STATUS: OnceLock<HttpStatus> = OnceLock::new();
        OK_STATUS.get_or_init(|| HttpStatus::new(Code::OK, "OK".to_string()))
    }

    /// From an HTTP status code. The message names the reason and the code.
    pub fn from_http_status_code(http_status_code: HttpStatusCode) -> Self {
        Self {
            error_code: http_status_code_to_client_code(http_status_code),
            error_message: format!(
                "{} (HTTP status code: {})",
                get_http_reason_phrase(http_status_code, UNKNOWN_STATUS_CODE_REASON),
                http_status_code.0
            ),
            response_body: String::new(),
        }
    }

    /// From a network error.
    pub fn from_net_error(net_error: i32) -> Self {
        Self {
            error_code: net_error_to_client_code(net_error),
            error_message: error_to_string(net_error),
            response_body: String::new(),
        }
    }

    /// From a protobuf status message.
    pub fn from_protobuf_status(status: &ProtobufStatus) -> Self {
        Self {
            error_code: Code(status.code),
            error_message: status.message.clone(),
            response_body: String::new(),
        }
    }

    /// From a code and a message.
    pub fn new(code: Code, error_message: String) -> Self {
        Self {
            error_code: code,
            error_message,
            response_body: String::new(),
        }
    }

    /// From a protobuf status message and the response body.
    pub fn from_protobuf_status_with_body(status: &ProtobufStatus, response_body: &str) -> Self {
        Self {
            error_code: Code(status.code),
            error_message: status.message.clone(),
            response_body: response_body.to_string(),
        }
    }

    /// From an HTTP status code and the response body. The message is only the
    /// reason phrase.
    pub fn from_http_status_code_with_body(
        http_status_code: HttpStatusCode,
        response_body: &str,
    ) -> Self {
        Self {
            error_code: http_status_code_to_client_code(http_status_code),
            error_message: get_http_reason_phrase(http_status_code, UNKNOWN_STATUS_CODE_REASON)
                .to_string(),
            response_body: response_body.to_string(),
        }
    }

    /// Whether the request succeeded.
    pub fn ok(&self) -> bool {
        self.error_code == Code::OK
    }

    /// The error code of this instance.
    pub fn error_code(&self) -> Code {
        self.error_code
    }

    /// The message that describes the error.
    pub fn error_message(&self) -> &str {
        &self.error_message
    }

    /// The body of the response. Only set when the request allows HTTP error
    /// results.
    pub fn response_body(&self) -> &str {
        &self.response_body
    }
}
