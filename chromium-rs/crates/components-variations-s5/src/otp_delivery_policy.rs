// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/integrators/one_time_tokens/otp_delivery_policy.{h,cc}`.
//!
//! The policy is a stateless table of checks. Each check gives a decision and
//! a reason, and the first failing check is the reason that is returned.

use components_feature_engagement_s1::one_time_token_type::OneTimeTokenType;
use components_search_engines_s1::otp_types::OneTimeTokensPhishGuardVerdict;

/// When a candidate OTP is evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Whether a newly arrived candidate may enter the verified `OtpDelivery`
    /// cache.
    Verification,
    /// Whether a verified candidate may trigger suggestions in the renderer.
    ProactiveTrigger,
}

/// Why OTP delivery is skipped. `None` means that it is allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    None,
    UserNotOptedIn,
    OriginMismatch,
    WebOtpBlocked,
    InsecureContext,
    PhishingVerdict,
    PhishGuardTimedOut,
    PhishGuardCheckFailed,
    TargetFieldMissing,
    FrameInactive,
    NonOtpFieldFocused,
    TypedInputPresent,
    ProactiveUnfocusedOnAndroid,
    KeyboardNotVisibleOnAndroid,
}

/// The facts that the policy checks. The defaults fail closed: an omitted field
/// blocks OTP delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Input {
    pub source: OneTimeTokenType,
    pub stage: Stage,
    pub user_opted_into_gmail: bool,
    /// True only when the candidate's verified origin is non-opaque and matches
    /// the target field's origin.
    pub origin_matches: bool,
    pub web_otp_used: bool,
    /// True only when the page context is secure and the target origin uses a
    /// cryptographic scheme.
    pub is_context_secure: bool,
    pub target_field_exists: bool,
    pub frame_active: bool,
    pub has_non_otp_focus_anywhere: bool,
    pub any_otp_field_has_typed_input: bool,
    pub is_android: bool,
    pub is_otp_field_focused: bool,
    pub is_keyboard_visible: bool,
    pub phish_guard_verdict: OneTimeTokensPhishGuardVerdict,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            source: OneTimeTokenType::Gmail,
            stage: Stage::ProactiveTrigger,
            user_opted_into_gmail: false,
            origin_matches: false,
            web_otp_used: true,
            is_context_secure: false,
            target_field_exists: false,
            frame_active: false,
            has_non_otp_focus_anywhere: true,
            any_otp_field_has_typed_input: true,
            is_android: true,
            is_otp_field_focused: false,
            is_keyboard_visible: false,
            phish_guard_verdict: OneTimeTokensPhishGuardVerdict::Phishing,
        }
    }
}

/// The result of [`OtpDeliveryPolicy::evaluate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    pub allowed: bool,
    pub reason: SkipReason,
}

/// Stateless policy that centralizes the security and UX checks of OTP
/// delivery.
pub struct OtpDeliveryPolicy;

impl OtpDeliveryPolicy {
    /// Evaluates `input` against the delivery policy table.
    pub fn evaluate(input: &Input) -> Decision {
        let denied = |reason| Decision {
            allowed: false,
            reason,
        };
        match input.source {
            OneTimeTokenType::Gmail => {
                if !input.user_opted_into_gmail {
                    return denied(SkipReason::UserNotOptedIn);
                }
                if !input.origin_matches {
                    return denied(SkipReason::OriginMismatch);
                }
            }
            OneTimeTokenType::SmsOtp => {
                // WebOTP blocking applies to SMS only. Whether it should also
                // apply to Gmail OTPs is still open.
                if input.web_otp_used {
                    return denied(SkipReason::WebOtpBlocked);
                }
            }
        }

        if !input.is_context_secure {
            return denied(SkipReason::InsecureContext);
        }

        match input.phish_guard_verdict {
            OneTimeTokensPhishGuardVerdict::Phishing => return denied(SkipReason::PhishingVerdict),
            OneTimeTokensPhishGuardVerdict::TimedOut => {
                return denied(SkipReason::PhishGuardTimedOut)
            }
            OneTimeTokensPhishGuardVerdict::CheckFailed => {
                return denied(SkipReason::PhishGuardCheckFailed)
            }
            OneTimeTokensPhishGuardVerdict::Unknown
            | OneTimeTokensPhishGuardVerdict::NotPhishing => {}
        }

        match input.stage {
            Stage::Verification => Decision {
                allowed: true,
                reason: SkipReason::None,
            },
            Stage::ProactiveTrigger => {
                // Tab visibility and window focus are handled downstream by the
                // suggestion dispatcher, so that a trigger that arrives while a
                // tab is in the background can be shown when the user returns.
                if input.has_non_otp_focus_anywhere {
                    return denied(SkipReason::NonOtpFieldFocused);
                }
                if !input.target_field_exists {
                    return denied(SkipReason::TargetFieldMissing);
                }
                if !input.frame_active {
                    return denied(SkipReason::FrameInactive);
                }
                if input.any_otp_field_has_typed_input {
                    return denied(SkipReason::TypedInputPresent);
                }
                if input.is_android {
                    if !input.is_otp_field_focused {
                        return denied(SkipReason::ProactiveUnfocusedOnAndroid);
                    }
                    if !input.is_keyboard_visible {
                        return denied(SkipReason::KeyboardNotVisibleOnAndroid);
                    }
                }
                Decision {
                    allowed: true,
                    reason: SkipReason::None,
                }
            }
        }
    }

    /// A description of `reason` for logging to chrome://autofill-internals.
    pub fn skip_reason_to_string_view(reason: SkipReason) -> &'static str {
        match reason {
            SkipReason::None => "Allowed.",
            SkipReason::UserNotOptedIn => "Reason: User has not opted into Gmail OTP filling.",
            SkipReason::OriginMismatch => {
                "Reason: Verified origin does not match target field origin."
            }
            SkipReason::WebOtpBlocked => "Reason: OTP delivery is blocked due to the WebOTP API.",
            SkipReason::InsecureContext => "Reason: Page context or target origin is not secure.",
            SkipReason::PhishingVerdict => "Reason: PhishGuard verdict is phishing.",
            SkipReason::PhishGuardTimedOut => "Reason: PhishGuard check timed out.",
            SkipReason::PhishGuardCheckFailed => "Reason: PhishGuard check failed.",
            SkipReason::TargetFieldMissing => {
                "Reason: Target OTP field is missing or frame has changed."
            }
            SkipReason::FrameInactive => "Reason: Target frame is inactive.",
            SkipReason::NonOtpFieldFocused => "Reason: A non-OTP form field currently has focus.",
            SkipReason::TypedInputPresent => "Reason: User has already typed into an OTP field.",
            SkipReason::ProactiveUnfocusedOnAndroid => {
                "Reason: Proactive trigger on Android requires an OTP field to be \
                 focused so the Keyboard Accessory does not pop up unexpectedly."
            }
            SkipReason::KeyboardNotVisibleOnAndroid => {
                "Reason: Proactive trigger on Android requires the soft keyboard \
                 to be visible."
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A baseline input where every gate passes, so that a test case can flip
    /// the condition under test.
    fn make_allowed_input(source: OneTimeTokenType, stage: Stage) -> Input {
        Input {
            source,
            stage,
            user_opted_into_gmail: true,
            origin_matches: true,
            web_otp_used: false,
            is_context_secure: true,
            target_field_exists: true,
            frame_active: true,
            has_non_otp_focus_anywhere: false,
            any_otp_field_has_typed_input: false,
            is_android: false,
            is_otp_field_focused: true,
            is_keyboard_visible: true,
            phish_guard_verdict: OneTimeTokensPhishGuardVerdict::NotPhishing,
        }
    }

    fn allowed() -> Decision {
        Decision {
            allowed: true,
            reason: SkipReason::None,
        }
    }

    fn denied(reason: SkipReason) -> Decision {
        Decision {
            allowed: false,
            reason,
        }
    }

    /// The cases of the C++ table, with the same names, inputs and results.
    fn policy_cases() -> Vec<(&'static str, Input, Decision)> {
        use OneTimeTokenType::{Gmail, SmsOtp};
        use OneTimeTokensPhishGuardVerdict as V;
        use Stage::{ProactiveTrigger, Verification};

        let with = |source, stage, f: fn(&mut Input)| {
            let mut input = make_allowed_input(source, stage);
            f(&mut input);
            input
        };

        vec![
            (
                "SmsVerificationAllowedWithMinimalRequiredFields",
                Input {
                    source: SmsOtp,
                    stage: Verification,
                    web_otp_used: false,
                    is_context_secure: true,
                    phish_guard_verdict: V::Unknown,
                    ..Input::default()
                },
                allowed(),
            ),
            (
                "SmsVerificationIgnoresNonMatchingOrigin",
                Input {
                    source: SmsOtp,
                    stage: Verification,
                    origin_matches: false,
                    web_otp_used: false,
                    is_context_secure: true,
                    phish_guard_verdict: V::NotPhishing,
                    ..Input::default()
                },
                allowed(),
            ),
            (
                "GmailVerificationAllowedWithConsentAndMatchingOrigin",
                Input {
                    source: Gmail,
                    stage: Verification,
                    user_opted_into_gmail: true,
                    origin_matches: true,
                    is_context_secure: true,
                    phish_guard_verdict: V::NotPhishing,
                    ..Input::default()
                },
                allowed(),
            ),
            (
                "SmsProactiveDesktopUnfocusedAllowed",
                Input {
                    source: SmsOtp,
                    stage: ProactiveTrigger,
                    web_otp_used: false,
                    is_context_secure: true,
                    target_field_exists: true,
                    frame_active: true,
                    has_non_otp_focus_anywhere: false,
                    any_otp_field_has_typed_input: false,
                    is_android: false,
                    is_otp_field_focused: false,
                    is_keyboard_visible: false,
                    phish_guard_verdict: V::NotPhishing,
                    ..Input::default()
                },
                allowed(),
            ),
            (
                "GmailProactiveDesktopUnfocusedAllowed",
                Input {
                    source: Gmail,
                    stage: ProactiveTrigger,
                    user_opted_into_gmail: true,
                    origin_matches: true,
                    is_context_secure: true,
                    target_field_exists: true,
                    frame_active: true,
                    has_non_otp_focus_anywhere: false,
                    any_otp_field_has_typed_input: false,
                    is_android: false,
                    is_otp_field_focused: false,
                    is_keyboard_visible: false,
                    phish_guard_verdict: V::NotPhishing,
                    ..Input::default()
                },
                allowed(),
            ),
            (
                "AndroidProactiveFocusedWithKeyboardAllowed",
                Input {
                    source: Gmail,
                    stage: ProactiveTrigger,
                    user_opted_into_gmail: true,
                    origin_matches: true,
                    is_context_secure: true,
                    target_field_exists: true,
                    frame_active: true,
                    has_non_otp_focus_anywhere: false,
                    any_otp_field_has_typed_input: false,
                    is_android: true,
                    is_otp_field_focused: true,
                    is_keyboard_visible: true,
                    phish_guard_verdict: V::NotPhishing,
                    ..Input::default()
                },
                allowed(),
            ),
            (
                "GmailVerificationBlockedWithoutConsent",
                with(Gmail, Verification, |i| i.user_opted_into_gmail = false),
                denied(SkipReason::UserNotOptedIn),
            ),
            (
                "GmailProactiveBlockedWithoutConsent",
                with(Gmail, ProactiveTrigger, |i| i.user_opted_into_gmail = false),
                denied(SkipReason::UserNotOptedIn),
            ),
            (
                "GmailVerificationBlockedOnOriginMismatch",
                with(Gmail, Verification, |i| i.origin_matches = false),
                denied(SkipReason::OriginMismatch),
            ),
            (
                "GmailProactiveBlockedOnOriginMismatch",
                with(Gmail, ProactiveTrigger, |i| i.origin_matches = false),
                denied(SkipReason::OriginMismatch),
            ),
            (
                "SmsVerificationBlockedByWebOtp",
                with(SmsOtp, Verification, |i| i.web_otp_used = true),
                denied(SkipReason::WebOtpBlocked),
            ),
            (
                "SmsProactiveBlockedByWebOtp",
                with(SmsOtp, ProactiveTrigger, |i| i.web_otp_used = true),
                denied(SkipReason::WebOtpBlocked),
            ),
            (
                "GmailAllowedWhenWebOtpUsed",
                with(Gmail, Verification, |i| i.web_otp_used = true),
                allowed(),
            ),
            (
                "PhishingBlocksSmsVerification",
                with(SmsOtp, Verification, |i| {
                    i.phish_guard_verdict = V::Phishing
                }),
                denied(SkipReason::PhishingVerdict),
            ),
            (
                "PhishingBlocksSmsProactive",
                with(SmsOtp, ProactiveTrigger, |i| {
                    i.phish_guard_verdict = V::Phishing
                }),
                denied(SkipReason::PhishingVerdict),
            ),
            (
                "PhishingBlocksGmailVerification",
                with(Gmail, Verification, |i| i.phish_guard_verdict = V::Phishing),
                denied(SkipReason::PhishingVerdict),
            ),
            (
                "PhishingBlocksGmailProactive",
                with(Gmail, ProactiveTrigger, |i| {
                    i.phish_guard_verdict = V::Phishing
                }),
                denied(SkipReason::PhishingVerdict),
            ),
            (
                "PhishGuardTimeoutBlocksVerification",
                Input {
                    source: SmsOtp,
                    stage: Verification,
                    web_otp_used: false,
                    is_context_secure: true,
                    phish_guard_verdict: V::TimedOut,
                    ..Input::default()
                },
                denied(SkipReason::PhishGuardTimedOut),
            ),
            (
                "PhishGuardCheckFailureBlocksVerification",
                Input {
                    source: SmsOtp,
                    stage: Verification,
                    web_otp_used: false,
                    is_context_secure: true,
                    phish_guard_verdict: V::CheckFailed,
                    ..Input::default()
                },
                denied(SkipReason::PhishGuardCheckFailed),
            ),
            (
                "InsecureContextBlocksSmsVerification",
                with(SmsOtp, Verification, |i| i.is_context_secure = false),
                denied(SkipReason::InsecureContext),
            ),
            (
                "InsecureContextBlocksGmailProactive",
                with(Gmail, ProactiveTrigger, |i| i.is_context_secure = false),
                denied(SkipReason::InsecureContext),
            ),
            (
                "ProactiveBlockedWhenNonOtpFieldFocused",
                with(Gmail, ProactiveTrigger, |i| {
                    i.has_non_otp_focus_anywhere = true
                }),
                denied(SkipReason::NonOtpFieldFocused),
            ),
            (
                "VerificationIgnoresNonOtpFieldFocused",
                with(Gmail, Verification, |i| i.has_non_otp_focus_anywhere = true),
                allowed(),
            ),
            (
                "ProactiveBlockedWhenTargetFieldMissing",
                with(Gmail, ProactiveTrigger, |i| i.target_field_exists = false),
                denied(SkipReason::TargetFieldMissing),
            ),
            (
                "VerificationIgnoresTargetFieldMissing",
                with(Gmail, Verification, |i| i.target_field_exists = false),
                allowed(),
            ),
            (
                "ProactiveBlockedWhenFrameInactive",
                with(Gmail, ProactiveTrigger, |i| i.frame_active = false),
                denied(SkipReason::FrameInactive),
            ),
            (
                "VerificationIgnoresFrameInactive",
                with(Gmail, Verification, |i| i.frame_active = false),
                allowed(),
            ),
            (
                "ProactiveBlockedWhenOtpFieldHasTypedInput",
                with(Gmail, ProactiveTrigger, |i| {
                    i.any_otp_field_has_typed_input = true
                }),
                denied(SkipReason::TypedInputPresent),
            ),
            (
                "VerificationIgnoresOtpFieldTypedInput",
                with(Gmail, Verification, |i| {
                    i.any_otp_field_has_typed_input = true
                }),
                allowed(),
            ),
            (
                "AndroidProactiveBlockedWhenOtpFieldUnfocused",
                with(Gmail, ProactiveTrigger, |i| {
                    i.is_android = true;
                    i.is_otp_field_focused = false;
                    i.is_keyboard_visible = true;
                }),
                denied(SkipReason::ProactiveUnfocusedOnAndroid),
            ),
            (
                "AndroidProactiveBlockedWhenKeyboardHidden",
                with(Gmail, ProactiveTrigger, |i| {
                    i.is_android = true;
                    i.is_otp_field_focused = true;
                    i.is_keyboard_visible = false;
                }),
                denied(SkipReason::KeyboardNotVisibleOnAndroid),
            ),
            (
                "AndroidVerificationIgnoresUnfocusedAndHiddenKeyboard",
                with(Gmail, Verification, |i| {
                    i.is_android = true;
                    i.is_otp_field_focused = false;
                    i.is_keyboard_visible = false;
                }),
                allowed(),
            ),
            (
                "PrecedenceUserNotOptedInBeforeOriginMismatch",
                with(Gmail, ProactiveTrigger, |i| {
                    i.user_opted_into_gmail = false;
                    i.origin_matches = false;
                    i.phish_guard_verdict = V::Phishing;
                }),
                denied(SkipReason::UserNotOptedIn),
            ),
            (
                "PrecedenceOriginMismatchBeforePhishing",
                with(Gmail, ProactiveTrigger, |i| {
                    i.origin_matches = false;
                    i.phish_guard_verdict = V::Phishing;
                }),
                denied(SkipReason::OriginMismatch),
            ),
            (
                "PrecedenceWebOtpBlockedBeforePhishing",
                with(SmsOtp, ProactiveTrigger, |i| {
                    i.web_otp_used = true;
                    i.phish_guard_verdict = V::Phishing;
                }),
                denied(SkipReason::WebOtpBlocked),
            ),
            (
                "PrecedenceInsecureContextBeforePhishing",
                with(SmsOtp, Verification, |i| {
                    i.is_context_secure = false;
                    i.phish_guard_verdict = V::Phishing;
                }),
                denied(SkipReason::InsecureContext),
            ),
            (
                "PrecedencePhishingBeforeProactiveChecks",
                with(SmsOtp, ProactiveTrigger, |i| {
                    i.target_field_exists = false;
                    i.has_non_otp_focus_anywhere = true;
                    i.phish_guard_verdict = V::Phishing;
                }),
                denied(SkipReason::PhishingVerdict),
            ),
            (
                "PrecedenceNonOtpFieldFocusedBeforeTargetFieldMissing",
                with(SmsOtp, ProactiveTrigger, |i| {
                    i.target_field_exists = false;
                    i.frame_active = false;
                    i.has_non_otp_focus_anywhere = true;
                }),
                denied(SkipReason::NonOtpFieldFocused),
            ),
            (
                "PrecedenceTargetFieldMissingBeforeFrameInactive",
                with(SmsOtp, ProactiveTrigger, |i| {
                    i.target_field_exists = false;
                    i.frame_active = false;
                }),
                denied(SkipReason::TargetFieldMissing),
            ),
            (
                "PrecedenceFrameInactiveBeforeTypedInput",
                with(SmsOtp, ProactiveTrigger, |i| {
                    i.frame_active = false;
                    i.any_otp_field_has_typed_input = true;
                }),
                denied(SkipReason::FrameInactive),
            ),
            (
                "PrecedenceTypedInputBeforeAndroidUnfocused",
                with(SmsOtp, ProactiveTrigger, |i| {
                    i.any_otp_field_has_typed_input = true;
                    i.is_android = true;
                    i.is_otp_field_focused = false;
                }),
                denied(SkipReason::TypedInputPresent),
            ),
            (
                "PrecedenceAndroidUnfocusedBeforeKeyboardHidden",
                with(SmsOtp, ProactiveTrigger, |i| {
                    i.is_android = true;
                    i.is_otp_field_focused = false;
                    i.is_keyboard_visible = false;
                }),
                denied(SkipReason::ProactiveUnfocusedOnAndroid),
            ),
        ]
    }

    #[test]
    fn evaluate_matches_the_policy_table() {
        for (name, input, expected) in policy_cases() {
            let decision = OtpDeliveryPolicy::evaluate(&input);
            assert_eq!(decision, expected, "{name}");
            assert!(
                !OtpDeliveryPolicy::skip_reason_to_string_view(decision.reason).is_empty(),
                "{name}"
            );
        }
    }

    #[test]
    fn omitted_fields_fail_closed() {
        assert!(!OtpDeliveryPolicy::evaluate(&Input::default()).allowed);

        // Minimal SMS verification requires an explicit source, stage,
        // web_otp_used, is_context_secure and phish_guard_verdict.
        assert_eq!(
            OtpDeliveryPolicy::evaluate(&Input {
                source: OneTimeTokenType::SmsOtp,
                stage: Stage::Verification,
                web_otp_used: false,
                is_context_secure: true,
                phish_guard_verdict: OneTimeTokensPhishGuardVerdict::Unknown,
                ..Input::default()
            }),
            allowed()
        );

        // Omitting `web_otp_used` fails closed with `WebOtpBlocked`.
        assert_eq!(
            OtpDeliveryPolicy::evaluate(&Input {
                source: OneTimeTokenType::SmsOtp,
                stage: Stage::Verification,
                is_context_secure: true,
                phish_guard_verdict: OneTimeTokensPhishGuardVerdict::Unknown,
                ..Input::default()
            }),
            denied(SkipReason::WebOtpBlocked)
        );

        // Omitting `is_context_secure` fails closed with `InsecureContext`.
        assert_eq!(
            OtpDeliveryPolicy::evaluate(&Input {
                source: OneTimeTokenType::SmsOtp,
                stage: Stage::Verification,
                web_otp_used: false,
                phish_guard_verdict: OneTimeTokensPhishGuardVerdict::Unknown,
                ..Input::default()
            }),
            denied(SkipReason::InsecureContext)
        );

        // Omitting `phish_guard_verdict` fails closed with `PhishingVerdict`.
        assert_eq!(
            OtpDeliveryPolicy::evaluate(&Input {
                source: OneTimeTokenType::SmsOtp,
                stage: Stage::Verification,
                web_otp_used: false,
                is_context_secure: true,
                ..Input::default()
            }),
            denied(SkipReason::PhishingVerdict)
        );

        // Omitting `stage` runs the proactive checks, which fail closed.
        assert!(
            !OtpDeliveryPolicy::evaluate(&Input {
                source: OneTimeTokenType::SmsOtp,
                web_otp_used: false,
                is_context_secure: true,
                phish_guard_verdict: OneTimeTokensPhishGuardVerdict::NotPhishing,
                ..Input::default()
            })
            .allowed
        );

        // Minimal Gmail verification requires `user_opted_into_gmail`,
        // `origin_matches` and `is_context_secure`. Omitting any fails closed.
        assert_eq!(
            OtpDeliveryPolicy::evaluate(&Input {
                source: OneTimeTokenType::Gmail,
                stage: Stage::Verification,
                origin_matches: true,
                is_context_secure: true,
                phish_guard_verdict: OneTimeTokensPhishGuardVerdict::NotPhishing,
                ..Input::default()
            }),
            denied(SkipReason::UserNotOptedIn)
        );
        assert_eq!(
            OtpDeliveryPolicy::evaluate(&Input {
                source: OneTimeTokenType::Gmail,
                stage: Stage::Verification,
                user_opted_into_gmail: true,
                is_context_secure: true,
                phish_guard_verdict: OneTimeTokensPhishGuardVerdict::NotPhishing,
                ..Input::default()
            }),
            denied(SkipReason::OriginMismatch)
        );
        assert_eq!(
            OtpDeliveryPolicy::evaluate(&Input {
                source: OneTimeTokenType::Gmail,
                stage: Stage::Verification,
                user_opted_into_gmail: true,
                origin_matches: true,
                phish_guard_verdict: OneTimeTokensPhishGuardVerdict::NotPhishing,
                ..Input::default()
            }),
            denied(SkipReason::InsecureContext)
        );

        // On desktop, an omitted `is_android` enforces the Android focus and
        // keyboard gates, because `is_android` defaults to true.
        assert_eq!(
            OtpDeliveryPolicy::evaluate(&Input {
                source: OneTimeTokenType::SmsOtp,
                stage: Stage::ProactiveTrigger,
                web_otp_used: false,
                is_context_secure: true,
                target_field_exists: true,
                frame_active: true,
                has_non_otp_focus_anywhere: false,
                any_otp_field_has_typed_input: false,
                phish_guard_verdict: OneTimeTokensPhishGuardVerdict::NotPhishing,
                ..Input::default()
            }),
            denied(SkipReason::ProactiveUnfocusedOnAndroid)
        );
    }
}
