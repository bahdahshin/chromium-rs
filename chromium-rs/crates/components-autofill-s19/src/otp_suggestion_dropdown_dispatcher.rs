// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/integrators/one_time_tokens/otp_suggestion_dropdown_dispatcher.h`
//! and `.cc`: the tab-scoped helper that triggers proactive OTP suggestions,
//! defers them while the tab cannot show a popup, and deduplicates OTPs.

use std::collections::BTreeMap;

use components_autofill_s3::unique_ids::FieldGlobalId;
use components_search_engines_s1::otp_types::{OtpCandidate, OtpTarget, OtpTokenIdentity};

/// `FieldRecord`: the deduplication and pending state of one field.
#[derive(Clone, Debug, Default, PartialEq)]
struct FieldRecord {
    /// The newest identity offered or shown on the field.
    last_offered_identity: Option<OtpTokenIdentity>,
    /// A deferred trigger, with the identity that it was recorded for.
    pending_trigger: Option<(OtpTarget, OtpTokenIdentity)>,
}

impl FieldRecord {
    /// `FieldRecord::IsSuppressedByDeduplication(identity)`: the identity is
    /// not strictly newer than the last offered OTP.
    fn is_suppressed_by_deduplication(&self, identity: &OtpTokenIdentity) -> bool {
        self.last_offered_identity
            .as_ref()
            .is_some_and(|last| !identity.is_strictly_newer_than(last))
    }
}

/// `OtpSuggestionDropdownDispatcher`: a tab-scoped dispatcher for proactive OTP
/// triggers.
///
/// The C++ `base::flat_map` is a `BTreeMap` here. Both iterate in key order,
/// which the retry order depends on.
#[derive(Debug, Default)]
pub struct OtpSuggestionDropdownDispatcher {
    records_by_field: BTreeMap<FieldGlobalId, FieldRecord>,
}

impl OtpSuggestionDropdownDispatcher {
    /// The constructor. The dispatcher starts without any state.
    pub fn new() -> Self {
        Self::default()
    }

    /// `TriggerProactive()`: triggers a proactive suggestion for `target` with
    /// `candidate` if a strictly newer OTP has arrived.
    ///
    /// If `can_show_on_screen_now` is false, records `target` as pending to be
    /// retried when the tab becomes active. Returns true if `trigger_callback`
    /// was invoked and succeeded. The deduplication state is only recorded in
    /// that case.
    pub fn trigger_proactive<F>(
        &mut self,
        target: &OtpTarget,
        candidate: &OtpCandidate,
        can_show_on_screen_now: bool,
        trigger_callback: F,
    ) -> bool
    where
        F: FnOnce(&OtpTarget) -> bool,
    {
        if candidate.token.value().is_empty() || candidate.consumed {
            return false;
        }

        if self.is_suppressed_by_deduplication(target.field, &candidate.identity) {
            return false;
        }

        if !can_show_on_screen_now {
            let record = self.records_by_field.entry(target.field).or_default();
            let replace = match &record.pending_trigger {
                None => true,
                Some((_, pending_identity)) => {
                    candidate.identity == *pending_identity
                        || candidate.identity.is_strictly_newer_than(pending_identity)
                }
            };
            if replace {
                record.pending_trigger = Some((target.clone(), candidate.identity.clone()));
            }
            return false;
        }

        if !trigger_callback(target) {
            return false;
        }

        self.record_shown(target.field, &candidate.identity);
        true
    }

    /// `RetryPendingTriggers()`: extracts all pending targets and invokes
    /// `retry_callback` for each one, in the order of the fields.
    ///
    /// The C++ callback may call back into the dispatcher, so it receives the
    /// dispatcher as well. The fields are listed before the first callback
    /// runs, and each one is looked up again before its callback runs, so a
    /// callback that clears a later field cancels its retry.
    pub fn retry_pending_triggers<F>(&mut self, mut retry_callback: F)
    where
        F: FnMut(&mut Self, &OtpTarget),
    {
        let pending_fields: Vec<FieldGlobalId> = self
            .records_by_field
            .iter()
            .filter(|(_, record)| record.pending_trigger.is_some())
            .map(|(field, _)| *field)
            .collect();

        for field in pending_fields {
            let Some(record) = self.records_by_field.get_mut(&field) else {
                continue;
            };
            let Some((target, _)) = record.pending_trigger.take() else {
                continue;
            };
            if record.last_offered_identity.is_none() {
                self.records_by_field.remove(&field);
            }
            retry_callback(self, &target);
        }
    }

    /// `HasPendingTrigger()`: whether `field` has a deferred proactive trigger.
    pub fn has_pending_trigger(&self, field: FieldGlobalId) -> bool {
        self.records_by_field
            .get(&field)
            .is_some_and(|record| record.pending_trigger.is_some())
    }

    /// `IsSuppressedByDeduplication()`: whether `identity` is suppressed on
    /// `field`, because it is not strictly newer than the last offered OTP.
    pub fn is_suppressed_by_deduplication(
        &self,
        field: FieldGlobalId,
        identity: &OtpTokenIdentity,
    ) -> bool {
        self.records_by_field
            .get(&field)
            .is_some_and(|record| record.is_suppressed_by_deduplication(identity))
    }

    /// `RecordShown()`: records that `identity` was displayed in an OTP
    /// suggestion popup for `field`.
    pub fn record_shown(&mut self, field: FieldGlobalId, identity: &OtpTokenIdentity) {
        if identity.value.is_empty() {
            return;
        }
        let record = self.records_by_field.entry(field).or_default();
        let is_newer = record
            .last_offered_identity
            .as_ref()
            .is_none_or(|last| identity.is_strictly_newer_than(last));
        if is_newer {
            record.last_offered_identity = Some(identity.clone());
        }
        let drop_pending = record
            .pending_trigger
            .as_ref()
            .is_some_and(|(_, pending_identity)| {
                record.is_suppressed_by_deduplication(pending_identity)
            });
        if drop_pending {
            record.pending_trigger = None;
        }
    }

    /// `ClearField()`: clears the pending and deduplication state of `field`.
    pub fn clear_field(&mut self, field: FieldGlobalId) {
        self.records_by_field.remove(&field);
    }

    /// `ClearAll()`: clears all pending and deduplication state.
    pub fn clear_all(&mut self) {
        self.records_by_field.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicU64, Ordering};

    use chromium_base::time::{Time, TimeDelta, TimeTicks};
    use chromium_base::token::{SystemRandom, UnguessableToken};
    use components_autofill_s3::unique_ids::{
        FieldRendererId, FormGlobalId, FormRendererId, LocalFrameToken,
    };
    use components_feature_engagement_s1::one_time_token::OneTimeToken;
    use components_feature_engagement_s1::one_time_token_type::OneTimeTokenType;
    use components_search_engines_s1::otp_types::{OtpCandidate, OtpTarget};
    use url_parse_s1::gurl;
    use url_parse_s1::Url;
    use url_s3::origin::Origin;

    use super::*;

    /// A counter for renderer ids. Each id is different, and never zero.
    static NEXT_RENDERER_ID: AtomicU64 = AtomicU64::new(1);

    fn next_renderer_id() -> u64 {
        NEXT_RENDERER_ID.fetch_add(1, Ordering::Relaxed)
    }

    /// `test::MakeLocalFrameToken()`.
    fn make_local_frame_token() -> LocalFrameToken {
        LocalFrameToken::from_unguessable(UnguessableToken::create(&SystemRandom))
    }

    /// `test::MakeFormGlobalId()`.
    fn make_form_global_id() -> FormGlobalId {
        FormGlobalId {
            frame_token: make_local_frame_token(),
            renderer_id: FormRendererId::new(next_renderer_id()),
        }
    }

    /// `test::MakeFieldGlobalId()`.
    fn make_field_global_id() -> FieldGlobalId {
        FieldGlobalId {
            frame_token: make_local_frame_token(),
            renderer_id: FieldRendererId::new(next_renderer_id()),
        }
    }

    /// `url::Origin::Create(GURL("https://example.test"))`.
    fn example_origin() -> Origin {
        Origin::create(&Url::default(), &gurl("https://example.test"))
    }

    /// `MakeTarget()`: a target with a new frame and new field ids.
    fn make_target() -> OtpTarget {
        let frame = make_local_frame_token();
        OtpTarget::new(
            example_origin(),
            frame,
            make_form_global_id(),
            make_field_global_id(),
            frame,
        )
    }

    fn at(seconds: i64) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_secs(seconds))
    }

    fn email_at(seconds: i64) -> Time {
        Time::from_origin(TimeDelta::from_secs(seconds))
    }

    /// `MakeSmsCandidate(target, value, arrival)`.
    fn make_sms_candidate(target: &OtpTarget, value: &str, arrival: TimeTicks) -> OtpCandidate {
        OtpCandidate::new(
            OneTimeToken::new(
                OneTimeTokenType::SmsOtp,
                value.as_bytes().to_vec(),
                arrival,
                None,
                None,
            ),
            target.origin.clone(),
            target.frame,
        )
    }

    /// `MakeGmailCandidate(target, value, email_received_timestamp, arrival)`.
    fn make_gmail_candidate(
        target: &OtpTarget,
        value: &str,
        email_received_timestamp: Time,
        arrival: TimeTicks,
    ) -> OtpCandidate {
        OtpCandidate::new(
            OneTimeToken::new(
                OneTimeTokenType::Gmail,
                value.as_bytes().to_vec(),
                arrival,
                Some(b"otp@example.test".to_vec()),
                Some(email_received_timestamp),
            ),
            target.origin.clone(),
            target.frame,
        )
    }

    /// A trigger callback that records each target and returns `result`.
    struct RecordingTrigger {
        result: bool,
        calls: RefCell<Vec<OtpTarget>>,
    }

    impl RecordingTrigger {
        fn new(result: bool) -> Self {
            Self {
                result,
                calls: RefCell::new(Vec::new()),
            }
        }

        fn call(&self, target: &OtpTarget) -> bool {
            self.calls.borrow_mut().push(target.clone());
            self.result
        }

        fn count(&self) -> usize {
            self.calls.borrow().len()
        }
    }

    #[test]
    fn trigger_proactive_deduplication_and_callback_result() {
        let mut dispatcher = OtpSuggestionDropdownDispatcher::new();
        let target = make_target();
        let t0 = at(100);

        let empty = make_sms_candidate(&target, "", t0);
        let mut consumed = make_sms_candidate(&target, "123456", t0);
        consumed.consumed = true;

        let never = RecordingTrigger::new(true);
        assert!(!dispatcher.trigger_proactive(&target, &empty, true, |t| never.call(t)));
        assert!(!dispatcher.trigger_proactive(&target, &consumed, true, |t| never.call(t)));
        assert!(!dispatcher.trigger_proactive(&target, &empty, false, |t| never.call(t)));
        assert!(!dispatcher.trigger_proactive(&target, &consumed, false, |t| never.call(t)));
        assert_eq!(never.count(), 0);
        assert!(!dispatcher.has_pending_trigger(target.field));

        // If the trigger callback returns false, deduplication state is not
        // recorded, so the same candidate can be triggered again.
        let c1 = make_sms_candidate(&target, "123456", t0);
        let rejecting = RecordingTrigger::new(false);
        assert!(!dispatcher.trigger_proactive(&target, &c1, true, |t| rejecting.call(t)));
        assert_eq!(rejecting.count(), 1);
        let accepting = RecordingTrigger::new(true);
        assert!(dispatcher.trigger_proactive(&target, &c1, true, |t| accepting.call(t)));
        assert_eq!(accepting.count(), 1);

        // Older or equal-timestamp OTPs are suppressed, both when visible and
        // when hidden. A strictly newer OTP, even with the same value, is
        // allowed.
        let c1_dup = make_sms_candidate(&target, "123456", t0 + TimeDelta::from_secs(5));
        let c_same_time = make_sms_candidate(&target, "654321", t0);
        let never = RecordingTrigger::new(true);
        assert!(!dispatcher.trigger_proactive(&target, &c_same_time, true, |t| never.call(t)));
        assert!(!dispatcher.trigger_proactive(&target, &c_same_time, false, |t| never.call(t)));
        assert_eq!(never.count(), 0);
        assert!(!dispatcher.has_pending_trigger(target.field));

        let accepting = RecordingTrigger::new(true);
        assert!(dispatcher.trigger_proactive(&target, &c1_dup, true, |t| accepting.call(t)));
        assert_eq!(accepting.count(), 1);
    }

    #[test]
    fn deferred_pending_triggers_and_record_shown() {
        let mut dispatcher = OtpSuggestionDropdownDispatcher::new();
        let target = make_target();
        let t0 = at(100);
        let c1 = make_sms_candidate(&target, "123456", t0);
        let c2_newer = make_sms_candidate(&target, "654321", t0 + TimeDelta::from_secs(10));
        let c3_newest = make_sms_candidate(&target, "999999", t0 + TimeDelta::from_secs(20));

        // When `can_show_on_screen_now` is false, a pending trigger is recorded
        // without running the trigger callback.
        let never = RecordingTrigger::new(true);
        assert!(!dispatcher.has_pending_trigger(target.field));
        assert!(!dispatcher.trigger_proactive(&target, &c1, false, |t| never.call(t)));
        assert_eq!(never.count(), 0);
        assert!(dispatcher.has_pending_trigger(target.field));

        // `retry_pending_triggers()` extracts the pending target and invokes
        // the retry callback, which can call `trigger_proactive()` again.
        let mut triggered = false;
        let retry_trigger = RecordingTrigger::new(true);
        dispatcher.retry_pending_triggers(|dispatcher, retried| {
            assert_eq!(*retried, target);
            assert!(!dispatcher.has_pending_trigger(retried.field));
            triggered = dispatcher.trigger_proactive(retried, &c1, true, |t| retry_trigger.call(t));
        });
        assert!(triggered);
        assert_eq!(retry_trigger.count(), 1);
        assert!(!dispatcher.has_pending_trigger(target.field));

        // While hidden, the pending trigger moves forward to newer candidates
        // and ignores older ones. `record_shown()` with an empty or older
        // identity keeps the pending trigger of `c2_newer`.
        let c_mid1 = make_sms_candidate(&target, "777777", t0 + TimeDelta::from_secs(3));
        let c_mid2 = make_sms_candidate(&target, "888888", t0 + TimeDelta::from_secs(7));
        assert!(!dispatcher.trigger_proactive(&target, &c_mid1, false, |t| never.call(t)));
        assert!(!dispatcher.trigger_proactive(&target, &c2_newer, false, |t| never.call(t)));
        assert!(!dispatcher.trigger_proactive(&target, &c_mid2, false, |t| never.call(t)));
        assert_eq!(never.count(), 0);
        assert!(dispatcher.has_pending_trigger(target.field));

        let empty_identity =
            make_sms_candidate(&target, "", t0 + TimeDelta::from_secs(30)).identity;
        dispatcher.record_shown(target.field, &empty_identity);
        dispatcher.record_shown(target.field, &c_mid2.identity);
        assert!(dispatcher.has_pending_trigger(target.field));

        // `record_shown()` for `c2_newer` clears the pending trigger.
        dispatcher.record_shown(target.field, &c2_newer.identity);
        assert!(!dispatcher.has_pending_trigger(target.field));

        // A late `record_shown()` with the older `c1` does not move the last
        // offered identity back from `c2_newer` to `c1`.
        dispatcher.record_shown(target.field, &c1.identity);
        assert!(!dispatcher.trigger_proactive(&target, &c2_newer, true, |t| never.call(t)));
        assert_eq!(never.count(), 0);

        // Defer `c3_newest` while hidden. A visible attempt whose callback
        // fails keeps the pending trigger. When the callback succeeds, the
        // pending trigger is cleared.
        assert!(!dispatcher.trigger_proactive(&target, &c3_newest, false, |t| never.call(t)));
        assert!(dispatcher.has_pending_trigger(target.field));

        let rejecting = RecordingTrigger::new(false);
        assert!(!dispatcher.trigger_proactive(&target, &c3_newest, true, |t| rejecting.call(t)));
        assert_eq!(rejecting.count(), 1);
        assert!(dispatcher.has_pending_trigger(target.field));

        let accepting = RecordingTrigger::new(true);
        assert!(dispatcher.trigger_proactive(&target, &c3_newest, true, |t| accepting.call(t)));
        assert_eq!(accepting.count(), 1);
        assert!(!dispatcher.has_pending_trigger(target.field));
    }

    #[test]
    fn gmail_candidates_server_timestamp_precedence() {
        let mut dispatcher = OtpSuggestionDropdownDispatcher::new();
        let target = make_target();
        let email_t0 = email_at(1000);
        let arrival_t0 = at(100);

        let g1 = make_gmail_candidate(&target, "111111", email_t0, arrival_t0);
        let accepting = RecordingTrigger::new(true);
        assert!(dispatcher.trigger_proactive(&target, &g1, true, |t| accepting.call(t)));
        assert_eq!(accepting.count(), 1);

        // An older email that reached the device later is suppressed.
        let g_older_email = make_gmail_candidate(
            &target,
            "222222",
            email_t0 - TimeDelta::from_secs(5),
            arrival_t0 + TimeDelta::from_secs(10),
        );
        let never = RecordingTrigger::new(true);
        assert!(!dispatcher.trigger_proactive(&target, &g_older_email, true, |t| never.call(t)));
        assert_eq!(never.count(), 0);

        // A strictly newer email timestamp is accepted, even with the same OTP
        // value and the same on-device arrival time.
        let g2_newer = make_gmail_candidate(
            &target,
            "111111",
            email_t0 + TimeDelta::from_secs(10),
            arrival_t0,
        );
        let accepting = RecordingTrigger::new(true);
        assert!(dispatcher.trigger_proactive(&target, &g2_newer, true, |t| accepting.call(t)));
        assert_eq!(accepting.count(), 1);
    }

    #[test]
    fn clear_field_and_clear_all() {
        let mut dispatcher = OtpSuggestionDropdownDispatcher::new();
        let target1 = make_target();
        let target2 = make_target();
        let t0 = at(100);
        let c1 = make_sms_candidate(&target1, "111111", t0);
        let c2 = make_sms_candidate(&target2, "222222", t0);

        dispatcher.record_shown(target1.field, &c1.identity);
        dispatcher.record_shown(target2.field, &c2.identity);
        let never = RecordingTrigger::new(true);
        let c1_mid = make_sms_candidate(&target1, "333333", t0 + TimeDelta::from_secs(5));
        assert!(!dispatcher.trigger_proactive(&target1, &c1_mid, false, |t| never.call(t)));
        assert!(dispatcher.has_pending_trigger(target1.field));

        dispatcher.clear_field(target1.field);
        assert!(!dispatcher.has_pending_trigger(target1.field));
        let accepting = RecordingTrigger::new(true);
        assert!(dispatcher.trigger_proactive(&target1, &c1, true, |t| accepting.call(t)));
        assert_eq!(accepting.count(), 1);
        assert!(!dispatcher.trigger_proactive(&target2, &c2, true, |t| never.call(t)));
        assert_eq!(never.count(), 0);

        dispatcher.clear_all();
        let accepting = RecordingTrigger::new(true);
        assert!(dispatcher.trigger_proactive(&target2, &c2, true, |t| accepting.call(t)));
        assert_eq!(accepting.count(), 1);

        // A `clear_field()` during `retry_pending_triggers()` cancels the
        // queued field before its callback runs.
        let c1_next = make_sms_candidate(&target1, "444444", t0 + TimeDelta::from_secs(10));
        let c2_next = make_sms_candidate(&target2, "555555", t0 + TimeDelta::from_secs(10));
        assert!(!dispatcher.trigger_proactive(&target1, &c1_next, false, |t| never.call(t)));
        assert!(!dispatcher.trigger_proactive(&target2, &c2_next, false, |t| never.call(t)));
        let mut retry_calls = 0;
        dispatcher.retry_pending_triggers(|dispatcher, retried| {
            retry_calls += 1;
            let other = if retried.field == target1.field {
                target2.field
            } else {
                target1.field
            };
            dispatcher.clear_field(other);
        });
        assert_eq!(retry_calls, 1);
        assert!(!dispatcher.has_pending_trigger(target1.field));
        assert!(!dispatcher.has_pending_trigger(target2.field));

        assert!(!dispatcher.trigger_proactive(&target1, &c1_next, false, |t| never.call(t)));
        assert!(!dispatcher.trigger_proactive(&target2, &c2_next, false, |t| never.call(t)));
        let mut retry_calls = 0;
        dispatcher.retry_pending_triggers(|dispatcher, _| {
            retry_calls += 1;
            dispatcher.clear_all();
        });
        assert_eq!(retry_calls, 1);
        assert!(!dispatcher.has_pending_trigger(target1.field));
        assert!(!dispatcher.has_pending_trigger(target2.field));
    }

    #[test]
    fn is_suppressed_by_deduplication() {
        let mut dispatcher = OtpSuggestionDropdownDispatcher::new();
        let target = make_target();
        let other_target = make_target();
        let t0 = at(100);
        let c1 = make_sms_candidate(&target, "123456", t0);
        let c_same_time = make_sms_candidate(&target, "654321", t0);
        let c_older = make_sms_candidate(&target, "654321", t0 - TimeDelta::from_secs(5));
        let c1_resent = make_sms_candidate(&target, "123456", t0 + TimeDelta::from_secs(5));

        assert!(!dispatcher.is_suppressed_by_deduplication(target.field, &c1.identity));

        dispatcher.record_shown(target.field, &c1.identity);
        assert!(dispatcher.is_suppressed_by_deduplication(target.field, &c1.identity));
        assert!(dispatcher.is_suppressed_by_deduplication(target.field, &c_same_time.identity));
        assert!(dispatcher.is_suppressed_by_deduplication(target.field, &c_older.identity));
        // A resend of the same code is a newer message and is not suppressed.
        assert!(!dispatcher.is_suppressed_by_deduplication(target.field, &c1_resent.identity));
        assert!(!dispatcher.is_suppressed_by_deduplication(other_target.field, &c1.identity));

        // The query records nothing, so `c1_resent` can still be triggered.
        let accepting = RecordingTrigger::new(true);
        assert!(dispatcher.trigger_proactive(&target, &c1_resent, true, |t| accepting.call(t)));
        assert_eq!(accepting.count(), 1);
        assert!(dispatcher.is_suppressed_by_deduplication(target.field, &c1_resent.identity));
    }
}
