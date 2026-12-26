// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_status_code.{h,cc}` and the table in
//! `net/http/http_status_code_list.h`.
//!
//! The C++ `HttpStatusCode` is an unscoped enum that code also casts from
//! plain integers. Here it is a newtype over `i32`, so any integer is a valid
//! value, as in C++. The known codes are associated constants with the C++
//! names, for example `HttpStatusCode::HTTP_OK`.

/// An HTTP status code. Any `i32` is allowed, as with the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HttpStatusCode(pub i32);

/// The reason phrase used when a code is not known. The C++ default argument
/// of `GetHttpReasonPhrase()`.
pub const UNKNOWN_STATUS_CODE_REASON: &str = "Unknown Status Code";

impl From<i32> for HttpStatusCode {
    fn from(code: i32) -> Self {
        HttpStatusCode(code)
    }
}

impl From<HttpStatusCode> for i32 {
    fn from(code: HttpStatusCode) -> Self {
        code.0
    }
}

/// Table of the codes in `http_status_code_list.h`, in the same order, as
/// `(code, reason phrase, label)`.
const STATUS_CODE_TABLE: &[(i32, &str, &str)] = &[
    (100, "Continue", "CONTINUE"),
    (101, "Switching Protocols", "SWITCHING_PROTOCOLS"),
    (102, "Processing", "PROCESSING"),
    (103, "Early Hints", "EARLY_HINTS"),
    (200, "OK", "OK"),
    (201, "Created", "CREATED"),
    (202, "Accepted", "ACCEPTED"),
    (
        203,
        "Non-Authoritative Information",
        "NON_AUTHORITATIVE_INFORMATION",
    ),
    (204, "No Content", "NO_CONTENT"),
    (205, "Reset Content", "RESET_CONTENT"),
    (206, "Partial Content", "PARTIAL_CONTENT"),
    (207, "Multi-Status", "MULTI_STATUS"),
    (208, "Already Reported", "ALREADY_REPORTED"),
    (226, "IM Used", "IM_USED"),
    (300, "Multiple Choices", "MULTIPLE_CHOICES"),
    (301, "Moved Permanently", "MOVED_PERMANENTLY"),
    (302, "Found", "FOUND"),
    (303, "See Other", "SEE_OTHER"),
    (304, "Not Modified", "NOT_MODIFIED"),
    (305, "Use Proxy", "USE_PROXY"),
    (307, "Temporary Redirect", "TEMPORARY_REDIRECT"),
    (308, "Permanent Redirect", "PERMANENT_REDIRECT"),
    (400, "Bad Request", "BAD_REQUEST"),
    (401, "Unauthorized", "UNAUTHORIZED"),
    (402, "Payment Required", "PAYMENT_REQUIRED"),
    (403, "Forbidden", "FORBIDDEN"),
    (404, "Not Found", "NOT_FOUND"),
    (405, "Method Not Allowed", "METHOD_NOT_ALLOWED"),
    (406, "Not Acceptable", "NOT_ACCEPTABLE"),
    (
        407,
        "Proxy Authentication Required",
        "PROXY_AUTHENTICATION_REQUIRED",
    ),
    (408, "Request Timeout", "REQUEST_TIMEOUT"),
    (409, "Conflict", "CONFLICT"),
    (410, "Gone", "GONE"),
    (411, "Length Required", "LENGTH_REQUIRED"),
    (412, "Precondition Failed", "PRECONDITION_FAILED"),
    (413, "Request Entity Too Large", "REQUEST_ENTITY_TOO_LARGE"),
    (414, "Request-URI Too Long", "REQUEST_URI_TOO_LONG"),
    (415, "Unsupported Media Type", "UNSUPPORTED_MEDIA_TYPE"),
    (
        416,
        "Requested Range Not Satisfiable",
        "REQUESTED_RANGE_NOT_SATISFIABLE",
    ),
    (417, "Expectation Failed", "EXPECTATION_FAILED"),
    (418, "Invalid XPrivet Token", "INVALID_XPRIVET_TOKEN"),
    (421, "Misdirected Request", "MISDIRECTED_REQUEST"),
    (422, "Unprocessable Content", "UNPROCESSABLE_CONTENT"),
    (423, "Locked", "LOCKED"),
    (424, "Failed Dependency", "FAILED_DEPENDENCY"),
    (425, "Too Early", "TOO_EARLY"),
    (426, "Upgrade Required", "UPGRADE_REQUIRED"),
    (428, "Precondition Required", "PRECONDITION_REQUIRED"),
    (429, "Too Many Requests", "TOO_MANY_REQUESTS"),
    (
        431,
        "Request Header Fields Too Large",
        "REQUEST_HEADER_FIELDS_TOO_LARGE",
    ),
    (
        451,
        "Unavailable For Legal Reasons",
        "UNAVAILABLE_FOR_LEGAL_REASONS",
    ),
    (500, "Internal Server Error", "INTERNAL_SERVER_ERROR"),
    (501, "Not Implemented", "NOT_IMPLEMENTED"),
    (502, "Bad Gateway", "BAD_GATEWAY"),
    (503, "Service Unavailable", "SERVICE_UNAVAILABLE"),
    (504, "Gateway Timeout", "GATEWAY_TIMEOUT"),
    (505, "HTTP Version Not Supported", "VERSION_NOT_SUPPORTED"),
    (506, "Variant Also Negotiates", "VARIANT_ALSO_NEGOTIATES"),
    (507, "Insufficient Storage", "INSUFFICIENT_STORAGE"),
    (508, "Loop Detected", "LOOP_DETECTED"),
    (510, "Not Extended (Obsoleted)", "NOT_EXTENDED_OBSOLETED"),
    (
        511,
        "Network Authentication Required",
        "NETWORK_AUTHENTICATION_REQUIRED",
    ),
    (600, "HTTP Status Code Max", "STATUS_CODE_MAX"),
];

macro_rules! status_codes {
    ($(($label:ident, $code:expr)),* $(,)?) => {
        impl HttpStatusCode {
            $(
                #[doc = concat!("The status code `", stringify!($code), "`.")]
                pub const $label: HttpStatusCode = HttpStatusCode($code);
            )*
        }
    };
}

status_codes!(
    (HTTP_CONTINUE, 100),
    (HTTP_SWITCHING_PROTOCOLS, 101),
    (HTTP_PROCESSING, 102),
    (HTTP_EARLY_HINTS, 103),
    (HTTP_OK, 200),
    (HTTP_CREATED, 201),
    (HTTP_ACCEPTED, 202),
    (HTTP_NON_AUTHORITATIVE_INFORMATION, 203),
    (HTTP_NO_CONTENT, 204),
    (HTTP_RESET_CONTENT, 205),
    (HTTP_PARTIAL_CONTENT, 206),
    (HTTP_MULTI_STATUS, 207),
    (HTTP_ALREADY_REPORTED, 208),
    (HTTP_IM_USED, 226),
    (HTTP_MULTIPLE_CHOICES, 300),
    (HTTP_MOVED_PERMANENTLY, 301),
    (HTTP_FOUND, 302),
    (HTTP_SEE_OTHER, 303),
    (HTTP_NOT_MODIFIED, 304),
    (HTTP_USE_PROXY, 305),
    (HTTP_TEMPORARY_REDIRECT, 307),
    (HTTP_PERMANENT_REDIRECT, 308),
    (HTTP_BAD_REQUEST, 400),
    (HTTP_UNAUTHORIZED, 401),
    (HTTP_PAYMENT_REQUIRED, 402),
    (HTTP_FORBIDDEN, 403),
    (HTTP_NOT_FOUND, 404),
    (HTTP_METHOD_NOT_ALLOWED, 405),
    (HTTP_NOT_ACCEPTABLE, 406),
    (HTTP_PROXY_AUTHENTICATION_REQUIRED, 407),
    (HTTP_REQUEST_TIMEOUT, 408),
    (HTTP_CONFLICT, 409),
    (HTTP_GONE, 410),
    (HTTP_LENGTH_REQUIRED, 411),
    (HTTP_PRECONDITION_FAILED, 412),
    (HTTP_REQUEST_ENTITY_TOO_LARGE, 413),
    (HTTP_REQUEST_URI_TOO_LONG, 414),
    (HTTP_UNSUPPORTED_MEDIA_TYPE, 415),
    (HTTP_REQUESTED_RANGE_NOT_SATISFIABLE, 416),
    (HTTP_EXPECTATION_FAILED, 417),
    (HTTP_INVALID_XPRIVET_TOKEN, 418),
    (HTTP_MISDIRECTED_REQUEST, 421),
    (HTTP_UNPROCESSABLE_CONTENT, 422),
    (HTTP_LOCKED, 423),
    (HTTP_FAILED_DEPENDENCY, 424),
    (HTTP_TOO_EARLY, 425),
    (HTTP_UPGRADE_REQUIRED, 426),
    (HTTP_PRECONDITION_REQUIRED, 428),
    (HTTP_TOO_MANY_REQUESTS, 429),
    (HTTP_REQUEST_HEADER_FIELDS_TOO_LARGE, 431),
    (HTTP_UNAVAILABLE_FOR_LEGAL_REASONS, 451),
    (HTTP_INTERNAL_SERVER_ERROR, 500),
    (HTTP_NOT_IMPLEMENTED, 501),
    (HTTP_BAD_GATEWAY, 502),
    (HTTP_SERVICE_UNAVAILABLE, 503),
    (HTTP_GATEWAY_TIMEOUT, 504),
    (HTTP_VERSION_NOT_SUPPORTED, 505),
    (HTTP_VARIANT_ALSO_NEGOTIATES, 506),
    (HTTP_INSUFFICIENT_STORAGE, 507),
    (HTTP_LOOP_DETECTED, 508),
    (HTTP_NOT_EXTENDED_OBSOLETED, 510),
    (HTTP_NETWORK_AUTHENTICATION_REQUIRED, 511),
    (HTTP_STATUS_CODE_MAX, 600),
);

/// Returns the reason phrase for `code`, or `default_value` if the code is
/// not in the table. Same as the C++ `GetHttpReasonPhrase()`. The C++
/// overload for `int` is the same function with `code.into()`.
pub fn get_http_reason_phrase(code: HttpStatusCode, default_value: &str) -> &str {
    for &(value, reason, _) in STATUS_CODE_TABLE {
        if value == code.0 {
            return reason;
        }
    }
    default_value
}

/// Returns the status code enum value for `response_code`, or `None` if it is
/// not in the IANA registry table. Same as the C++
/// `TryToGetHttpStatusCode()`.
pub fn try_to_get_http_status_code(response_code: i32) -> Option<HttpStatusCode> {
    STATUS_CODE_TABLE
        .iter()
        .find(|(value, _, _)| *value == response_code)
        .map(|(value, _, _)| HttpStatusCode(*value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_phrases() {
        let default = "Overridden Default";
        assert_eq!(
            get_http_reason_phrase(HttpStatusCode::HTTP_OK, UNKNOWN_STATUS_CODE_REASON),
            "OK"
        );
        assert_eq!(
            get_http_reason_phrase(HttpStatusCode::HTTP_OK, default),
            "OK"
        );
        assert_eq!(
            get_http_reason_phrase(200.into(), UNKNOWN_STATUS_CODE_REASON),
            "OK"
        );
        assert_eq!(get_http_reason_phrase(200.into(), default), "OK");
        assert_eq!(
            get_http_reason_phrase(HttpStatusCode::HTTP_NOT_FOUND, default),
            "Not Found"
        );
        assert_eq!(get_http_reason_phrase(404.into(), default), "Not Found");
        assert_eq!(
            get_http_reason_phrase(599.into(), UNKNOWN_STATUS_CODE_REASON),
            "Unknown Status Code"
        );
        assert_eq!(
            get_http_reason_phrase(599.into(), default),
            "Overridden Default"
        );
        assert_eq!(
            get_http_reason_phrase(1.into(), UNKNOWN_STATUS_CODE_REASON),
            "Unknown Status Code"
        );
        assert_eq!(
            get_http_reason_phrase(12345.into(), UNKNOWN_STATUS_CODE_REASON),
            "Unknown Status Code"
        );
        assert_eq!(
            get_http_reason_phrase((-1).into(), UNKNOWN_STATUS_CODE_REASON),
            "Unknown Status Code"
        );
        assert_eq!(
            get_http_reason_phrase((-1).into(), default),
            "Overridden Default"
        );
    }

    #[test]
    fn status_code_lookup() {
        assert_eq!(
            try_to_get_http_status_code(200),
            Some(HttpStatusCode::HTTP_OK)
        );
        assert_eq!(
            try_to_get_http_status_code(404),
            Some(HttpStatusCode::HTTP_NOT_FOUND)
        );
        assert_eq!(
            try_to_get_http_status_code(511),
            Some(HttpStatusCode::HTTP_NETWORK_AUTHENTICATION_REQUIRED)
        );
        assert_eq!(try_to_get_http_status_code(599), None);
        assert_eq!(try_to_get_http_status_code(1), None);
        assert_eq!(try_to_get_http_status_code(-1), None);
        // The table's last entry is a histogram bucket, not a real status
        // code, but the C++ switch includes it.
        assert_eq!(
            try_to_get_http_status_code(600),
            Some(HttpStatusCode::HTTP_STATUS_CODE_MAX)
        );
    }
}
