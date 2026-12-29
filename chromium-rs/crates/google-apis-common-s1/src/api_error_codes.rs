// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/common/api_error_codes.{h,cc}`.

/// `google_apis::ApiErrorCode`.
///
/// C++ has an unscoped enum, and the code is also an HTTP status that the
/// server can send, so any `int` is a valid value. This is a newtype with the
/// enumerators as associated constants. Values that are not listed are kept as
/// they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ApiErrorCode(pub i32);

impl ApiErrorCode {
    // 200-599: HTTP error codes.
    pub const HTTP_SUCCESS: Self = Self(200);
    pub const HTTP_CREATED: Self = Self(201);
    pub const HTTP_NO_CONTENT: Self = Self(204);
    pub const HTTP_FOUND: Self = Self(302);
    pub const HTTP_NOT_MODIFIED: Self = Self(304);
    pub const HTTP_RESUME_INCOMPLETE: Self = Self(308);
    pub const HTTP_BAD_REQUEST: Self = Self(400);
    pub const HTTP_UNAUTHORIZED: Self = Self(401);
    pub const HTTP_FORBIDDEN: Self = Self(403);
    pub const HTTP_NOT_FOUND: Self = Self(404);
    pub const HTTP_CONFLICT: Self = Self(409);
    pub const HTTP_GONE: Self = Self(410);
    pub const HTTP_LENGTH_REQUIRED: Self = Self(411);
    pub const HTTP_PRECONDITION: Self = Self(412);
    pub const HTTP_INTERNAL_SERVER_ERROR: Self = Self(500);
    pub const HTTP_NOT_IMPLEMENTED: Self = Self(501);
    pub const HTTP_BAD_GATEWAY: Self = Self(502);
    pub const HTTP_SERVICE_UNAVAILABLE: Self = Self(503);

    // 900-999: common API error codes.
    pub const NO_CONNECTION: Self = Self(900);
    pub const NOT_READY: Self = Self(901);
    pub const OTHER_ERROR: Self = Self(902);
    pub const CANCELLED: Self = Self(903);
    pub const PARSE_ERROR: Self = Self(904);

    // 1000-1999: Drive API error codes.
    pub const DRIVE_FILE_ERROR: Self = Self(1000);
    pub const DRIVE_NO_SPACE: Self = Self(1001);
    pub const DRIVE_RESPONSE_TOO_LARGE: Self = Self(1002);

    // 2000-2099: YouTube Music error codes.
    pub const YOUTUBE_MUSIC_UPDATE_REQUIRED: Self = Self(2000);

    /// `kMaxValue`, needed in order to log this in UMA.
    pub const MAX_VALUE: Self = Self::YOUTUBE_MUSIC_UPDATE_REQUIRED;
}

/// `ApiErrorCodeToString`. An unlisted value gives `UNKNOWN_ERROR_<n>`.
pub fn api_error_code_to_string(error: ApiErrorCode) -> String {
    let name = match error {
        ApiErrorCode::HTTP_SUCCESS => "HTTP_SUCCESS",
        ApiErrorCode::HTTP_CREATED => "HTTP_CREATED",
        ApiErrorCode::HTTP_NO_CONTENT => "HTTP_NO_CONTENT",
        ApiErrorCode::HTTP_FOUND => "HTTP_FOUND",
        ApiErrorCode::HTTP_NOT_MODIFIED => "HTTP_NOT_MODIFIED",
        ApiErrorCode::HTTP_RESUME_INCOMPLETE => "HTTP_RESUME_INCOMPLETE",
        ApiErrorCode::HTTP_BAD_REQUEST => "HTTP_BAD_REQUEST",
        ApiErrorCode::HTTP_UNAUTHORIZED => "HTTP_UNAUTHORIZED",
        ApiErrorCode::HTTP_FORBIDDEN => "HTTP_FORBIDDEN",
        ApiErrorCode::HTTP_NOT_FOUND => "HTTP_NOT_FOUND",
        ApiErrorCode::HTTP_CONFLICT => "HTTP_CONFLICT",
        ApiErrorCode::HTTP_GONE => "HTTP_GONE",
        ApiErrorCode::HTTP_LENGTH_REQUIRED => "HTTP_LENGTH_REQUIRED",
        ApiErrorCode::HTTP_PRECONDITION => "HTTP_PRECONDITION",
        ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR => "HTTP_INTERNAL_SERVER_ERROR",
        ApiErrorCode::HTTP_NOT_IMPLEMENTED => "HTTP_NOT_IMPLEMENTED",
        ApiErrorCode::HTTP_BAD_GATEWAY => "HTTP_BAD_GATEWAY",
        ApiErrorCode::HTTP_SERVICE_UNAVAILABLE => "HTTP_SERVICE_UNAVAILABLE",
        ApiErrorCode::NO_CONNECTION => "NO_CONNECTION",
        ApiErrorCode::NOT_READY => "NOT_READY",
        ApiErrorCode::OTHER_ERROR => "OTHER_ERROR",
        ApiErrorCode::CANCELLED => "CANCELLED",
        ApiErrorCode::PARSE_ERROR => "PARSE_ERROR",
        ApiErrorCode::DRIVE_FILE_ERROR => "DRIVE_FILE_ERROR",
        ApiErrorCode::DRIVE_NO_SPACE => "DRIVE_NO_SPACE",
        ApiErrorCode::DRIVE_RESPONSE_TOO_LARGE => "DRIVE_RESPONSE_TOO_LARGE",
        ApiErrorCode::YOUTUBE_MUSIC_UPDATE_REQUIRED => "YOUTUBE_MUSIC_UPDATE_REQUIRED",
        _ => return format!("UNKNOWN_ERROR_{}", error.0),
    };
    name.to_string()
}

/// `IsSuccessfulDriveApiErrorCode`: any 2xx code.
pub fn is_successful_drive_api_error_code(error: ApiErrorCode) -> bool {
    (200..=299).contains(&error.0)
}

/// `IsSuccessfulCalendarApiErrorCode`: only 200.
pub fn is_successful_calendar_api_error_code(error: ApiErrorCode) -> bool {
    error.0 == 200
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listed_codes_have_their_names() {
        assert_eq!(
            api_error_code_to_string(ApiErrorCode::HTTP_SUCCESS),
            "HTTP_SUCCESS"
        );
        assert_eq!(
            api_error_code_to_string(ApiErrorCode::YOUTUBE_MUSIC_UPDATE_REQUIRED),
            "YOUTUBE_MUSIC_UPDATE_REQUIRED"
        );
        assert_eq!(
            api_error_code_to_string(ApiErrorCode::PARSE_ERROR),
            "PARSE_ERROR"
        );
    }

    #[test]
    fn unlisted_codes_keep_their_number() {
        assert_eq!(
            api_error_code_to_string(ApiErrorCode(418)),
            "UNKNOWN_ERROR_418"
        );
        assert_eq!(
            api_error_code_to_string(ApiErrorCode(-1)),
            "UNKNOWN_ERROR_-1"
        );
        assert_eq!(api_error_code_to_string(ApiErrorCode(0)), "UNKNOWN_ERROR_0");
    }

    #[test]
    fn max_value_is_the_last_code() {
        assert_eq!(
            ApiErrorCode::MAX_VALUE,
            ApiErrorCode::YOUTUBE_MUSIC_UPDATE_REQUIRED
        );
    }

    #[test]
    fn drive_success_is_any_2xx() {
        assert!(is_successful_drive_api_error_code(
            ApiErrorCode::HTTP_SUCCESS
        ));
        assert!(is_successful_drive_api_error_code(ApiErrorCode(299)));
        assert!(is_successful_drive_api_error_code(ApiErrorCode(204)));
        assert!(!is_successful_drive_api_error_code(ApiErrorCode(199)));
        assert!(!is_successful_drive_api_error_code(ApiErrorCode(300)));
        assert!(!is_successful_drive_api_error_code(
            ApiErrorCode::HTTP_NOT_FOUND
        ));
    }

    #[test]
    fn calendar_success_is_only_200() {
        assert!(is_successful_calendar_api_error_code(
            ApiErrorCode::HTTP_SUCCESS
        ));
        assert!(!is_successful_calendar_api_error_code(
            ApiErrorCode::HTTP_CREATED
        ));
        assert!(!is_successful_calendar_api_error_code(ApiErrorCode(201)));
    }
}
