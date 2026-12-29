// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Types of the one-time password integrator, from
//! `components/autofill/core/browser/integrators/one_time_tokens/otp_types.h`
//! and `.cc`.
//!
//! The C++ `std::string` values are `Vec<u8>`, since an OTP comes from an SMS
//! or an email and can hold any bytes. `LocalFrameToken` and the global IDs are
//! the `components-autofill-s3` types. `url::Origin` is `url-s3`.

use chromium_base::time::{Time, TimeDelta, TimeTicks};
use components_autofill_s3::unique_ids::{FieldGlobalId, FormGlobalId, LocalFrameToken};
use components_feature_engagement_s1::one_time_token::OneTimeToken;
use components_feature_engagement_s1::one_time_token_type::OneTimeTokenType;
use url_s3::origin::Origin;

/// `kGmailOtpCacheDuration`: three minutes.
pub const GMAIL_OTP_CACHE_DURATION: TimeDelta = TimeDelta::from_minutes(3);

/// `one_time_tokens::kCacheDurationForOldTokens`, from
/// `components/one_time_tokens/core/browser/sms_otp_service.h`. That header is
/// not ported, so the value is copied from it: three minutes.
pub const CACHE_DURATION_FOR_OLD_TOKENS: TimeDelta = TimeDelta::from_minutes(3);

/// `OtpTarget`: the field that an OTP is filled into.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OtpTarget {
    /// The origin of the frame hosting the field. It can be opaque, and opaque
    /// targets never receive Gmail OTPs.
    pub origin: Origin,
    /// The frame hosting the field. It is used for PhishGuard and for the
    /// delivery check.
    pub frame: LocalFrameToken,
    /// The form that owns the field.
    pub form: FormGlobalId,
    /// The target OTP field.
    pub field: FieldGlobalId,
    /// The frame whose `BrowserAutofillManager` owns the flattened form.
    pub form_owner: LocalFrameToken,
}

impl OtpTarget {
    /// `OtpTarget(origin, frame, form, field, form_owner)`.
    pub fn new(
        origin: Origin,
        frame: LocalFrameToken,
        form: FormGlobalId,
        field: FieldGlobalId,
        form_owner: LocalFrameToken,
    ) -> Self {
        Self {
            origin,
            frame,
            form,
            field,
            form_owner,
        }
    }
}

/// `OtpTokenIdentity`: the identity of a token, used to order tokens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OtpTokenIdentity {
    /// The token value.
    pub value: Vec<u8>,
    /// The sender. Only Gmail OTPs have one.
    pub sender: Option<Vec<u8>>,
    /// The server-side email receipt time, which orders Gmail OTPs.
    pub email_received_timestamp: Option<Time>,
    /// The on-device arrival time, which orders SMS OTPs and is the fallback.
    pub on_device_arrival: TimeTicks,
}

impl OtpTokenIdentity {
    /// `OtpTokenIdentity(value, sender, email_received_timestamp,
    /// on_device_arrival)`.
    pub fn new(
        value: Vec<u8>,
        sender: Option<Vec<u8>>,
        email_received_timestamp: Option<Time>,
        on_device_arrival: TimeTicks,
    ) -> Self {
        Self {
            value,
            sender,
            email_received_timestamp,
            on_device_arrival,
        }
    }

    /// `OtpTokenIdentity::FromOneTimeToken()`.
    pub fn from_one_time_token(token: &OneTimeToken) -> Self {
        Self::new(
            token.value().to_vec(),
            token.sender_address().map(<[u8]>::to_vec),
            token.email_received_timestamp(),
            token.on_device_arrival_time(),
        )
    }

    /// `IsStrictlyNewerThan(other)`: whether this token reached the server or
    /// the device later than `other`. A tie is not newer.
    pub fn is_strictly_newer_than(&self, other: &OtpTokenIdentity) -> bool {
        // Two Gmail OTPs: the email that reached the server later wins.
        if let (Some(mine), Some(theirs)) = (
            self.email_received_timestamp,
            other.email_received_timestamp,
        ) {
            if mine != theirs {
                return mine > theirs;
            }
        }
        // SMS against Gmail, SMS against SMS, or equal email times: the token
        // that reached the device later wins.
        self.on_device_arrival > other.on_device_arrival
    }

    /// `CacheDuration()`: the cache time of this token. Gmail OTPs have one.
    pub fn cache_duration(&self) -> TimeDelta {
        if self.sender.is_some() {
            GMAIL_OTP_CACHE_DURATION
        } else {
            CACHE_DURATION_FOR_OLD_TOKENS
        }
    }
}

/// `OtpCandidate`: a token that was verified for a frame and origin.
#[derive(Clone, Debug, PartialEq)]
pub struct OtpCandidate {
    /// The identity. It is computed from `token` when the candidate is built.
    pub identity: OtpTokenIdentity,
    /// The token.
    pub token: OneTimeToken,
    /// The origin that the token was verified for.
    pub verified_origin: Origin,
    /// The frame that the token was verified for.
    pub verified_frame: LocalFrameToken,
    /// True once the OTP has been filled or its form submitted.
    pub consumed: bool,
}

impl OtpCandidate {
    /// `OtpCandidate(token, verified_origin, verified_frame)`.
    pub fn new(
        token: OneTimeToken,
        verified_origin: Origin,
        verified_frame: LocalFrameToken,
    ) -> Self {
        Self {
            identity: OtpTokenIdentity::from_one_time_token(&token),
            token,
            verified_origin,
            verified_frame,
            consumed: false,
        }
    }
}

/// `OtpSuggestionData`: the data of an OTP suggestion.
#[derive(Clone, Debug, PartialEq)]
pub struct OtpSuggestionData {
    /// The token.
    pub token: OneTimeToken,
}

impl OtpSuggestionData {
    /// `OtpSuggestionData(token)`.
    pub fn new(token: OneTimeToken) -> Self {
        Self { token }
    }

    /// `value()`: the token value.
    pub fn value(&self) -> &[u8] {
        self.token.value()
    }

    /// `source()`: the type of the token.
    pub fn source(&self) -> OneTimeTokenType {
        self.token.type_()
    }

    /// `sender_for_display()`: the sender, if the token has one.
    pub fn sender_for_display(&self) -> Option<&[u8]> {
        self.token.sender_address()
    }
}

/// `OneTimeTokensPhishGuardVerdict`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OneTimeTokensPhishGuardVerdict {
    /// `kUnknown`.
    #[default]
    Unknown = 0,
    /// `kPhishing`.
    Phishing = 1,
    /// `kNotPhishing`.
    NotPhishing = 2,
    /// `kTimedOut`.
    TimedOut = 3,
    /// The check ended without a verdict, for example on a network error.
    CheckFailed = 4,
}

impl OneTimeTokensPhishGuardVerdict {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::CheckFailed;
}

/// `OneTimeTokensPhishGuardVerdictToStringView()`.
pub fn one_time_tokens_phish_guard_verdict_to_string_view(
    verdict: OneTimeTokensPhishGuardVerdict,
) -> &'static str {
    match verdict {
        OneTimeTokensPhishGuardVerdict::Unknown => "kUnknown",
        OneTimeTokensPhishGuardVerdict::Phishing => "kPhishing",
        OneTimeTokensPhishGuardVerdict::NotPhishing => "kNotPhishing",
        OneTimeTokensPhishGuardVerdict::TimedOut => "kTimedOut",
        OneTimeTokensPhishGuardVerdict::CheckFailed => "kCheckFailed",
    }
}

/// `DeliveryState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeliveryState {
    /// `kListening`.
    #[default]
    Listening,
    /// `kAvailable`.
    Available,
    /// `kFieldGone`.
    FieldGone,
}

/// `OtpProactiveTriggerOutcome`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OtpProactiveTriggerOutcome {
    /// `kSuppressed`.
    #[default]
    Suppressed = 0,
    /// `kTriggeredAndSuggestionsShown`.
    TriggeredAndSuggestionsShown = 1,
}

impl OtpProactiveTriggerOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TriggeredAndSuggestionsShown;
}

/// `OtpProactiveTriggerSuppressionReason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OtpProactiveTriggerSuppressionReason {
    /// `kAlreadyOfferedOrOlderToken`.
    #[default]
    AlreadyOfferedOrOlderToken = 0,
    /// `kNonOtpFieldFocused`.
    NonOtpFieldFocused = 1,
    /// `kTypedInputPresent`.
    TypedInputPresent = 2,
    /// `kDifferentOtpFieldFocused`.
    DifferentOtpFieldFocused = 3,
    /// `kProactiveUnfocusedOnAndroid`.
    ProactiveUnfocusedOnAndroid = 4,
    /// `kKeyboardNotVisibleOnAndroid`.
    KeyboardNotVisibleOnAndroid = 5,
    /// `kTargetFieldMissing`.
    TargetFieldMissing = 6,
    /// Currently never recorded: `OtpCoordinator` passes `frame_active = true`
    /// because `IsTargetActiveAndEligible()` already excludes inactive frames.
    FrameInactive = 7,
    /// The document started using WebOTP after the SMS candidate was verified.
    WebOtpBlocked = 8,
    /// The user turned off Gmail OTP filling after the candidate was verified.
    UserNotOptedIn = 9,
}

impl OtpProactiveTriggerSuppressionReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UserNotOptedIn;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{arrival_at, time_at};

    #[test]
    fn is_strictly_newer_than_email_received_timestamp_takes_precedence() {
        let t0 = time_at(1000);
        let t1 = t0 + TimeDelta::from_secs(10);
        let arrival0 = arrival_at(100);
        let arrival1 = arrival0 + TimeDelta::from_secs(5);
        let older = OtpTokenIdentity::new(
            b"111111".to_vec(),
            Some(b"a@example.test".to_vec()),
            Some(t0),
            arrival1,
        );
        let newer = OtpTokenIdentity::new(
            b"222222".to_vec(),
            Some(b"a@example.test".to_vec()),
            Some(t1),
            arrival0,
        );
        assert!(newer.is_strictly_newer_than(&older));
        assert!(!older.is_strictly_newer_than(&newer));
    }

    #[test]
    fn is_strictly_newer_than_falls_back_to_on_device_arrival() {
        let t0 = time_at(1000);
        let arrival0 = arrival_at(100);
        let arrival1 = arrival0 + TimeDelta::from_secs(5);
        let sms_older = OtpTokenIdentity::new(b"111111".to_vec(), None, None, arrival0);
        let sms_newer = OtpTokenIdentity::new(b"111111".to_vec(), None, None, arrival1);
        assert!(sms_newer.is_strictly_newer_than(&sms_older));
        assert!(!sms_older.is_strictly_newer_than(&sms_newer));

        // SMS against Gmail compares on-device arrival time.
        let gmail_older = OtpTokenIdentity::new(
            b"222222".to_vec(),
            Some(b"a@example.test".to_vec()),
            Some(t0),
            arrival0,
        );
        assert!(sms_newer.is_strictly_newer_than(&gmail_older));
        assert!(!gmail_older.is_strictly_newer_than(&sms_newer));

        // An exact tie in on-device arrival is not strictly newer.
        let same_time_same_val = OtpTokenIdentity::new(b"111111".to_vec(), None, None, arrival0);
        let same_time_diff_val = OtpTokenIdentity::new(b"222222".to_vec(), None, None, arrival0);
        assert!(!same_time_same_val.is_strictly_newer_than(&sms_older));
        assert!(!same_time_diff_val.is_strictly_newer_than(&sms_older));
    }

    #[test]
    fn cache_duration_depends_on_sender() {
        let sms = OtpTokenIdentity::new(b"111111".to_vec(), None, None, arrival_at(0));
        let gmail = OtpTokenIdentity::new(
            b"111111".to_vec(),
            Some(b"a@example.test".to_vec()),
            None,
            arrival_at(0),
        );
        assert_eq!(sms.cache_duration(), TimeDelta::from_minutes(3));
        assert_eq!(gmail.cache_duration(), GMAIL_OTP_CACHE_DURATION);
    }

    #[test]
    fn phish_guard_verdict_strings() {
        use OneTimeTokensPhishGuardVerdict as V;
        assert_eq!(
            one_time_tokens_phish_guard_verdict_to_string_view(V::Unknown),
            "kUnknown"
        );
        assert_eq!(
            one_time_tokens_phish_guard_verdict_to_string_view(V::Phishing),
            "kPhishing"
        );
        assert_eq!(
            one_time_tokens_phish_guard_verdict_to_string_view(V::NotPhishing),
            "kNotPhishing"
        );
        assert_eq!(
            one_time_tokens_phish_guard_verdict_to_string_view(V::TimedOut),
            "kTimedOut"
        );
        assert_eq!(
            one_time_tokens_phish_guard_verdict_to_string_view(V::CheckFailed),
            "kCheckFailed"
        );
        assert_eq!(V::MAX_VALUE, V::CheckFailed);
    }
}
