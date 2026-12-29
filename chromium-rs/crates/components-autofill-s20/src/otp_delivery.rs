// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/integrators/one_time_tokens/otp_delivery.h`
//! and `.cc`.

use std::cell::Cell;
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};
use components_feature_engagement_s1::one_time_token_type::OneTimeTokenType;
use components_search_engines_s1::otp_types::{
    DeliveryState, OtpCandidate, OtpTarget, OtpTokenIdentity,
};

thread_local! {
    /// The time that tests have moved forward, as `FastForwardBy` does for the
    /// mock clock of the C++ tests.
    static FAST_FORWARD: Cell<TimeDelta> = const { Cell::new(TimeDelta::ZERO) };
}

/// `base::TimeTicks::Now()`. The origin is a fixed point in the process, one
/// second before the first call, so that no tick is the null value.
fn ticks_now() -> TimeTicks {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = ORIGIN.get_or_init(Instant::now);
    let elapsed = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX);
    let forwarded = FAST_FORWARD.with(Cell::get);
    TimeTicks::from_origin(TimeDelta::from_secs(1) + TimeDelta::from_micros(elapsed) + forwarded)
}

/// `task_environment.FastForwardBy(delta)`: moves this thread's clock forward.
#[cfg(test)]
fn fast_forward_by(delta: TimeDelta) {
    FAST_FORWARD.with(|forwarded| forwarded.set(forwarded.get() + delta));
}

/// The anonymous `IsExpired(candidate)`: the token arrived no time, or it is
/// older than the cache duration of its identity.
fn is_expired(candidate: &OtpCandidate, now: TimeTicks) -> bool {
    let arrival = candidate.token.on_device_arrival_time();
    arrival.is_null() || now - arrival > candidate.identity.cache_duration()
}

/// `OtpDelivery`: the explicit data state per target OTP field, owned by
/// `OtpCoordinator`. It holds the newest verified OTP candidate and enforces the
/// monotonic newest-wins guarantee across async hops. Screen states (pending,
/// shown, dismissed) are owned by `OtpSuggestionDropdownDispatcher`.
#[derive(Clone, Debug, PartialEq)]
pub struct OtpDelivery {
    target: OtpTarget,
    newest_verified: Option<OtpCandidate>,
    field_gone: bool,
    blocked_by_phishing: bool,
}

impl OtpDelivery {
    /// `OtpDelivery(target)`.
    pub fn new(target: OtpTarget) -> Self {
        Self {
            target,
            newest_verified: None,
            field_gone: false,
            blocked_by_phishing: false,
        }
    }

    /// `target()`.
    pub fn target(&self) -> &OtpTarget {
        &self.target
    }

    /// `GetState()`.
    pub fn get_state(&self) -> DeliveryState {
        if self.field_gone {
            return DeliveryState::FieldGone;
        }
        if self.has_available_candidate() {
            DeliveryState::Available
        } else {
            DeliveryState::Listening
        }
    }

    /// `GetNewestIdentity()`.
    pub fn get_newest_identity(&self) -> Option<OtpTokenIdentity> {
        self.newest_verified
            .as_ref()
            .map(|newest| newest.identity.clone())
    }

    /// `CanAccept(candidate)`: whether this delivery state accepts `candidate`.
    /// It must not be consumed or expired, its origin must match, the field must
    /// still be active, the delivery must not be blocked by phishing, and the
    /// candidate must be strictly newer than `newest_verified_`.
    pub fn can_accept(&self, candidate: &OtpCandidate) -> bool {
        let now = ticks_now();
        if self.field_gone
            || self.blocked_by_phishing
            || candidate.consumed
            || candidate.token.value().is_empty()
            || is_expired(candidate, now)
        {
            return false;
        }
        if candidate.token.type_() == OneTimeTokenType::Gmail {
            if candidate.verified_origin.opaque() || candidate.verified_origin != self.target.origin
            {
                return false;
            }
        } else if !candidate.verified_origin.opaque()
            && candidate.verified_origin != self.target.origin
        {
            return false;
        }
        match &self.newest_verified {
            Some(newest) => candidate.identity.is_strictly_newer_than(&newest.identity),
            None => true,
        }
    }

    /// `Offer(candidate)`: accepts `candidate` only if `CanAccept()` is true.
    pub fn offer(&mut self, candidate: OtpCandidate) -> bool {
        if !self.can_accept(&candidate) {
            return false;
        }
        self.newest_verified = Some(candidate);
        true
    }

    /// `GetAvailableCandidate()`: a copy of the newest candidate, if it is
    /// available.
    pub fn get_available_candidate(&self) -> Option<OtpCandidate> {
        if !self.has_available_candidate() {
            return None;
        }
        self.newest_verified.clone()
    }

    /// `HasAvailableCandidate()`.
    pub fn has_available_candidate(&self) -> bool {
        let now = ticks_now();
        !self.field_gone
            && !self.blocked_by_phishing
            && self
                .newest_verified
                .as_ref()
                .is_some_and(|newest| !newest.consumed && !is_expired(newest, now))
    }

    /// `MarkConsumed()`: marks the newest candidate consumed, and returns its
    /// identity.
    pub fn mark_consumed(&mut self) -> Option<OtpTokenIdentity> {
        let newest = self.newest_verified.as_mut()?;
        newest.consumed = true;
        Some(newest.identity.clone())
    }

    /// `MarkFieldGone()`.
    pub fn mark_field_gone(&mut self) {
        self.newest_verified = None;
        self.field_gone = true;
    }

    /// `BlockOnPhishing()`.
    pub fn block_on_phishing(&mut self) {
        self.newest_verified = None;
        self.blocked_by_phishing = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use components_autofill_s3::unique_ids::{FieldGlobalId, FormGlobalId, FormRendererId};
    use components_autofill_s3::unique_ids::{FieldRendererId, LocalFrameToken};
    use components_feature_engagement_s1::one_time_token::OneTimeToken;
    use components_feature_engagement_s1::one_time_token_type::OneTimeTokenType;
    use components_search_engines_s1::otp_types::CACHE_DURATION_FOR_OLD_TOKENS;
    use url_parse_s1::{gurl, Url};
    use url_s3::origin::Origin;

    /// The `MakeTarget` of the tests.
    fn make_target(origin: &str) -> OtpTarget {
        let frame = LocalFrameToken::empty();
        OtpTarget::new(
            Origin::create(&Url::default(), &gurl(origin)),
            frame,
            FormGlobalId {
                frame_token: LocalFrameToken::empty(),
                renderer_id: FormRendererId::new(2),
            },
            FieldGlobalId {
                frame_token: LocalFrameToken::empty(),
                renderer_id: FieldRendererId::new(3),
            },
            frame,
        )
    }

    /// A Gmail candidate for `target`, which arrives now.
    fn make_gmail_candidate(
        target: &OtpTarget,
        value: &str,
        email_timestamp: Time,
    ) -> OtpCandidate {
        OtpCandidate::new(
            OneTimeToken::new(
                OneTimeTokenType::Gmail,
                value.as_bytes().to_vec(),
                ticks_now(),
                Some(b"otp@example.test".to_vec()),
                Some(email_timestamp),
            ),
            target.origin.clone(),
            target.frame,
        )
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Start {
        Listening,
        AvailableAtT1,
        ConsumedAtT1,
        PhishingAtT1,
        ExpiredAtT1,
        FieldGone,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Action {
        OfferOlderT0,
        OfferNewerT2,
        MarkConsumed,
        BlockOnPhishing,
        ExpireCache,
        MarkFieldGone,
    }

    struct TransitionCase {
        name: &'static str,
        start: Start,
        action: Action,
        action_succeeds: bool,
        expected_state: DeliveryState,
        expected_available: Option<&'static str>,
        expected_identity: Option<&'static str>,
    }

    #[test]
    fn transitions() {
        use Action::*;
        use Start::*;
        let cases = [
            TransitionCase {
                name: "Listening_OfferSucceeds",
                start: Listening,
                action: OfferNewerT2,
                action_succeeds: true,
                expected_state: DeliveryState::Available,
                expected_available: Some("222222"),
                expected_identity: Some("222222"),
            },
            TransitionCase {
                name: "Available_OutOfOrderOlderCheckRejected",
                start: AvailableAtT1,
                action: OfferOlderT0,
                action_succeeds: false,
                expected_state: DeliveryState::Available,
                expected_available: Some("111111"),
                expected_identity: Some("111111"),
            },
            TransitionCase {
                name: "Available_NewerResendReplacesCandidate",
                start: AvailableAtT1,
                action: OfferNewerT2,
                action_succeeds: true,
                expected_state: DeliveryState::Available,
                expected_available: Some("222222"),
                expected_identity: Some("222222"),
            },
            TransitionCase {
                name: "Available_MarkConsumedTransitionsToListening",
                start: AvailableAtT1,
                action: MarkConsumed,
                action_succeeds: true,
                expected_state: DeliveryState::Listening,
                expected_available: None,
                expected_identity: Some("111111"),
            },
            TransitionCase {
                name: "Expired_MarkConsumedStillReturnsIdentity",
                start: ExpiredAtT1,
                action: MarkConsumed,
                action_succeeds: true,
                expected_state: DeliveryState::Listening,
                expected_available: None,
                expected_identity: Some("111111"),
            },
            TransitionCase {
                name: "Consumed_OlderCandidateRejected",
                start: ConsumedAtT1,
                action: OfferOlderT0,
                action_succeeds: false,
                expected_state: DeliveryState::Listening,
                expected_available: None,
                expected_identity: Some("111111"),
            },
            TransitionCase {
                name: "Consumed_NewerResendAccepted",
                start: ConsumedAtT1,
                action: OfferNewerT2,
                action_succeeds: true,
                expected_state: DeliveryState::Available,
                expected_available: Some("222222"),
                expected_identity: Some("222222"),
            },
            TransitionCase {
                name: "Available_BlockOnPhishingRevokesCandidate",
                start: AvailableAtT1,
                action: BlockOnPhishing,
                action_succeeds: true,
                expected_state: DeliveryState::Listening,
                expected_available: None,
                expected_identity: None,
            },
            TransitionCase {
                name: "Phishing_OlderCandidateRejected",
                start: PhishingAtT1,
                action: OfferOlderT0,
                action_succeeds: false,
                expected_state: DeliveryState::Listening,
                expected_available: None,
                expected_identity: None,
            },
            TransitionCase {
                name: "Phishing_NewerCandidateRejected",
                start: PhishingAtT1,
                action: OfferNewerT2,
                action_succeeds: false,
                expected_state: DeliveryState::Listening,
                expected_available: None,
                expected_identity: None,
            },
            TransitionCase {
                name: "Available_ExpireCacheTransitionsToListening",
                start: AvailableAtT1,
                action: ExpireCache,
                action_succeeds: true,
                expected_state: DeliveryState::Listening,
                expected_available: None,
                expected_identity: Some("111111"),
            },
            TransitionCase {
                name: "Available_MarkFieldGoneIsTerminal",
                start: AvailableAtT1,
                action: MarkFieldGone,
                action_succeeds: true,
                expected_state: DeliveryState::FieldGone,
                expected_available: None,
                expected_identity: None,
            },
            TransitionCase {
                name: "FieldGone_OfferNewerRejected",
                start: FieldGone,
                action: OfferNewerT2,
                action_succeeds: false,
                expected_state: DeliveryState::FieldGone,
                expected_available: None,
                expected_identity: None,
            },
            TransitionCase {
                name: "FieldGone_MarkConsumedNoOp",
                start: FieldGone,
                action: MarkConsumed,
                action_succeeds: false,
                expected_state: DeliveryState::FieldGone,
                expected_available: None,
                expected_identity: None,
            },
            TransitionCase {
                name: "FieldGone_BlockOnPhishingKeepsFieldGone",
                start: FieldGone,
                action: BlockOnPhishing,
                action_succeeds: true,
                expected_state: DeliveryState::FieldGone,
                expected_available: None,
                expected_identity: None,
            },
        ];

        for tc in cases {
            let target = make_target("https://example.test");
            let mut delivery = OtpDelivery::new(target.clone());
            let t0 = Time::from_time_t(1000);
            let t1 = t0 + chromium_base::time::TimeDelta::from_secs(10);
            let t2 = t0 + chromium_base::time::TimeDelta::from_secs(20);
            if tc.start != Listening {
                assert!(
                    delivery.offer(make_gmail_candidate(&target, "111111", t1)),
                    "{}",
                    tc.name
                );
            }
            match tc.start {
                Listening | AvailableAtT1 => {}
                ConsumedAtT1 => assert!(delivery.mark_consumed().is_some(), "{}", tc.name),
                PhishingAtT1 => delivery.block_on_phishing(),
                ExpiredAtT1 => {
                    fast_forward_by(CACHE_DURATION_FOR_OLD_TOKENS + TimeDelta::from_secs(1))
                }
                FieldGone => delivery.mark_field_gone(),
            }
            match tc.action {
                OfferOlderT0 => {
                    let older = make_gmail_candidate(&target, "000000", t0);
                    assert_eq!(
                        delivery.can_accept(&older),
                        tc.action_succeeds,
                        "{}",
                        tc.name
                    );
                    assert_eq!(delivery.offer(older), tc.action_succeeds, "{}", tc.name);
                }
                OfferNewerT2 => {
                    let newer = make_gmail_candidate(&target, "222222", t2);
                    assert_eq!(
                        delivery.can_accept(&newer),
                        tc.action_succeeds,
                        "{}",
                        tc.name
                    );
                    assert_eq!(delivery.offer(newer), tc.action_succeeds, "{}", tc.name);
                }
                MarkConsumed => {
                    let consumed = delivery.mark_consumed();
                    assert_eq!(consumed.is_some(), tc.action_succeeds, "{}", tc.name);
                    if tc.action_succeeds {
                        assert_eq!(
                            consumed.map(|identity| identity.value),
                            Some(b"111111".to_vec())
                        );
                    }
                }
                BlockOnPhishing => delivery.block_on_phishing(),
                ExpireCache => {
                    fast_forward_by(CACHE_DURATION_FOR_OLD_TOKENS + TimeDelta::from_secs(1))
                }
                MarkFieldGone => delivery.mark_field_gone(),
            }
            assert_eq!(delivery.get_state(), tc.expected_state, "{}", tc.name);
            let available = delivery.get_available_candidate();
            assert_eq!(
                available.is_some(),
                tc.expected_available.is_some(),
                "{}",
                tc.name
            );
            if let Some(value) = tc.expected_available {
                assert_eq!(
                    available.map(|c| c.token.value().to_vec()),
                    Some(value.as_bytes().to_vec()),
                    "{}",
                    tc.name
                );
            }
            let identity = delivery.get_newest_identity();
            assert_eq!(
                identity.is_some(),
                tc.expected_identity.is_some(),
                "{}",
                tc.name
            );
            if let Some(value) = tc.expected_identity {
                assert_eq!(
                    identity.map(|i| i.value),
                    Some(value.as_bytes().to_vec()),
                    "{}",
                    tc.name
                );
            }
        }
    }

    #[test]
    fn candidate_validation_rules() {
        let target = make_target("https://example.test");
        let mut delivery = OtpDelivery::new(target.clone());
        let t0 = Time::from_time_t(1000);
        let other_origin = Origin::create(&Url::default(), &gurl("https://other.test"));

        let mut consumed = make_gmail_candidate(&target, "111111", t0);
        consumed.consumed = true;
        let expired = make_gmail_candidate(&target, "111111", t0);
        fast_forward_by(CACHE_DURATION_FOR_OLD_TOKENS + TimeDelta::from_secs(1));

        let rejected = vec![
            consumed,
            make_gmail_candidate(&target, "", t0),
            OtpCandidate::new(
                OneTimeToken::new(
                    OneTimeTokenType::Gmail,
                    b"111111".to_vec(),
                    TimeTicks::default(),
                    Some(b"otp@example.test".to_vec()),
                    None,
                ),
                target.origin.clone(),
                target.frame,
            ),
            expired,
            OtpCandidate::new(
                OneTimeToken::new(
                    OneTimeTokenType::Gmail,
                    b"111111".to_vec(),
                    ticks_now(),
                    Some(b"otp@example.test".to_vec()),
                    None,
                ),
                Origin::default(),
                target.frame,
            ),
            OtpCandidate::new(
                OneTimeToken::new(
                    OneTimeTokenType::Gmail,
                    b"222222".to_vec(),
                    ticks_now(),
                    Some(b"otp@other.test".to_vec()),
                    None,
                ),
                other_origin.clone(),
                target.frame,
            ),
            OtpCandidate::new(
                OneTimeToken::new(
                    OneTimeTokenType::SmsOtp,
                    b"333333".to_vec(),
                    ticks_now(),
                    None,
                    None,
                ),
                other_origin,
                target.frame,
            ),
        ];
        for candidate in &rejected {
            assert!(!delivery.can_accept(candidate));
            assert!(!delivery.offer(candidate.clone()));
        }

        let unbound_sms = OtpCandidate::new(
            OneTimeToken::new(
                OneTimeTokenType::SmsOtp,
                b"444444".to_vec(),
                ticks_now(),
                None,
                None,
            ),
            Origin::default(),
            target.frame,
        );
        assert!(delivery.can_accept(&unbound_sms));
        assert!(delivery.offer(unbound_sms));
    }
}
