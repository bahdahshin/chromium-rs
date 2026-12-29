// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/browser/signin_internals_util.{h,cc}`.
//!
//! The C++ `TIMED_FIELDS_END` is a marker, not a field. Here it is the
//! constant [`TIMED_FIELDS_END`], and the enum has no variant for it, so the
//! C++ `NOTREACHED` for it cannot be reached.

/// `kSigninPrefPrefix`: the preference prefix of the signin and token values.
pub const SIGNIN_PREF_PREFIX: &str = "google.services.signin.";

/// `UntimedSigninStatusField`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UntimedSigninStatusField {
    /// `ACCOUNT_ID`.
    AccountId,
    /// `GAIA_ID`.
    GaiaId,
    /// `USERNAME`.
    Username,
}

/// `TimedSigninStatusField`, without the `TIMED_FIELDS_END` marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimedSigninStatusField {
    /// `AUTHENTICATION_RESULT_RECEIVED`, which is `TIMED_FIELDS_BEGIN`.
    AuthenticationResultReceived = 0,
    /// `REFRESH_TOKEN_RECEIVED`.
    RefreshTokenReceived = 1,
    /// `LAST_REFRESH_TOKEN_ACCOUNT_ID`.
    LastRefreshTokenAccountId = 2,
    /// `LAST_SIGNIN_ACCESS_POINT`.
    LastSigninAccessPoint = 3,
    /// `LAST_SIGNOUT_SOURCE`.
    LastSignoutSource = 4,
}

/// `TIMED_FIELDS_BEGIN`: the first timed field.
pub const TIMED_FIELDS_BEGIN: TimedSigninStatusField =
    TimedSigninStatusField::AuthenticationResultReceived;

/// `TIMED_FIELDS_END`: the number of timed fields.
pub const TIMED_FIELDS_END: usize = 5;

/// A field whose name is a preference name, as `SigninStatusFieldToString`
/// gives it. The name is the C++ enumerator name, with the prefix.
pub trait SigninStatusFieldName {
    /// The C++ name of the enumerator.
    fn enumerator_name(&self) -> &'static str;
}

impl SigninStatusFieldName for UntimedSigninStatusField {
    fn enumerator_name(&self) -> &'static str {
        match self {
            UntimedSigninStatusField::AccountId => "ACCOUNT_ID",
            UntimedSigninStatusField::GaiaId => "GAIA_ID",
            UntimedSigninStatusField::Username => "USERNAME",
        }
    }
}

impl SigninStatusFieldName for TimedSigninStatusField {
    fn enumerator_name(&self) -> &'static str {
        match self {
            TimedSigninStatusField::AuthenticationResultReceived => {
                "AUTHENTICATION_RESULT_RECEIVED"
            }
            TimedSigninStatusField::RefreshTokenReceived => "REFRESH_TOKEN_RECEIVED",
            TimedSigninStatusField::LastRefreshTokenAccountId => "LAST_REFRESH_TOKEN_ACCOUNT_ID",
            TimedSigninStatusField::LastSigninAccessPoint => "LAST_SIGNIN_ACCESS_POINT",
            TimedSigninStatusField::LastSignoutSource => "LAST_SIGNOUT_SOURCE",
        }
    }
}

/// `SigninStatusFieldToString`, for either kind of field: the preference
/// prefix followed by the enumerator name.
pub fn signin_status_field_to_string<F: SigninStatusFieldName>(field: F) -> String {
    format!("{}{}", SIGNIN_PREF_PREFIX, field.enumerator_name())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untimed_field_names() {
        assert_eq!(
            signin_status_field_to_string(UntimedSigninStatusField::AccountId),
            "google.services.signin.ACCOUNT_ID"
        );
        assert_eq!(
            signin_status_field_to_string(UntimedSigninStatusField::GaiaId),
            "google.services.signin.GAIA_ID"
        );
        assert_eq!(
            signin_status_field_to_string(UntimedSigninStatusField::Username),
            "google.services.signin.USERNAME"
        );
    }

    #[test]
    fn timed_field_names() {
        assert_eq!(
            signin_status_field_to_string(TimedSigninStatusField::AuthenticationResultReceived),
            "google.services.signin.AUTHENTICATION_RESULT_RECEIVED"
        );
        assert_eq!(
            signin_status_field_to_string(TimedSigninStatusField::RefreshTokenReceived),
            "google.services.signin.REFRESH_TOKEN_RECEIVED"
        );
        assert_eq!(
            signin_status_field_to_string(TimedSigninStatusField::LastRefreshTokenAccountId),
            "google.services.signin.LAST_REFRESH_TOKEN_ACCOUNT_ID"
        );
        assert_eq!(
            signin_status_field_to_string(TimedSigninStatusField::LastSigninAccessPoint),
            "google.services.signin.LAST_SIGNIN_ACCESS_POINT"
        );
        assert_eq!(
            signin_status_field_to_string(TimedSigninStatusField::LastSignoutSource),
            "google.services.signin.LAST_SIGNOUT_SOURCE"
        );
    }

    #[test]
    fn timed_fields_span_the_enum() {
        assert_eq!(TIMED_FIELDS_BEGIN as usize, 0);
        assert_eq!(TIMED_FIELDS_END, 5);
    }
}
