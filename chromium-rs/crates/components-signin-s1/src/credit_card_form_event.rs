// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/browser/client_side_detection/credit_card_form_event.h` and `.cc`.
//!
//! `FromReferringAppInfo` is only compiled for Android, so it is not ported.
//! `LogEvent` and `LogDedupedEvent` take the histograms that they record to.

use chromium_base::metrics::Histograms;

/// `SiteVisit`: whether the site was visited before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SiteVisit {
    Unknown = 0,
    New = 1,
    Repeat = 2,
}

impl SiteVisit {
    /// `kSiteVisitMaxValue`.
    pub const MAX_VALUE: SiteVisit = SiteVisit::Repeat;
}

/// `ReferringApp`: which app, if any, sent the user to the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ReferringApp {
    NoReferringApp = 0,
    OtherApp = 1,
    Chrome = 2,
    SmsApp = 3,
}

impl ReferringApp {
    /// `kReferringAppMaxValue`.
    pub const MAX_VALUE: ReferringApp = ReferringApp::SmsApp;
}

/// `FieldDetectionHeuristic`: how the form fields were detected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FieldDetectionHeuristic {
    NoDetectionHeuristic = 0,
    AutofillLocal = 1,
    AutofillServer = 2,
}

impl FieldDetectionHeuristic {
    /// `kFieldDetectionHeuristicMaxValue`.
    pub const MAX_VALUE: FieldDetectionHeuristic = FieldDetectionHeuristic::AutofillServer;
}

/// `CreditCardFormEvent`: one event, as the number of the histogram bucket. The
/// value is `100 * site visit + 10 * referring app + heuristic`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CreditCardFormEvent(pub i32);

impl CreditCardFormEvent {
    /// `kCreditCardFormEventMinValue`.
    pub const MIN_VALUE: CreditCardFormEvent = CreditCardFormEvent(0);

    pub const UNKNOWN_SITE_VISIT_NO_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(0);
    pub const UNKNOWN_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(1);
    pub const UNKNOWN_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(2);
    pub const UNKNOWN_SITE_VISIT_OTHER_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(10);
    pub const UNKNOWN_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(11);
    pub const UNKNOWN_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC:
        CreditCardFormEvent = CreditCardFormEvent(12);
    pub const UNKNOWN_SITE_VISIT_CHROME_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(20);
    pub const UNKNOWN_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC:
        CreditCardFormEvent = CreditCardFormEvent(21);
    pub const UNKNOWN_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC:
        CreditCardFormEvent = CreditCardFormEvent(22);
    pub const UNKNOWN_SITE_VISIT_SMS_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(30);
    pub const UNKNOWN_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(31);
    pub const UNKNOWN_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(32);
    pub const NEW_SITE_VISIT_NO_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(100);
    pub const NEW_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(101);
    pub const NEW_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(102);
    pub const NEW_SITE_VISIT_OTHER_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(110);
    pub const NEW_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(111);
    pub const NEW_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(112);
    pub const NEW_SITE_VISIT_CHROME_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(120);
    pub const NEW_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(121);
    pub const NEW_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(122);
    pub const NEW_SITE_VISIT_SMS_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(130);
    pub const NEW_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(131);
    pub const NEW_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(132);
    pub const REPEAT_SITE_VISIT_NO_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(200);
    pub const REPEAT_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(201);
    pub const REPEAT_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(202);
    pub const REPEAT_SITE_VISIT_OTHER_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(210);
    pub const REPEAT_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(211);
    pub const REPEAT_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(212);
    pub const REPEAT_SITE_VISIT_CHROME_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(220);
    pub const REPEAT_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(221);
    pub const REPEAT_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC:
        CreditCardFormEvent = CreditCardFormEvent(222);
    pub const REPEAT_SITE_VISIT_SMS_REFERRING_APP_NO_DETECTION_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(230);
    pub const REPEAT_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(231);
    pub const REPEAT_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC: CreditCardFormEvent =
        CreditCardFormEvent(232);

    /// `kCreditCardFormEventMaxValue`.
    pub const MAX_VALUE: CreditCardFormEvent =
        CreditCardFormEvent::REPEAT_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC;
}

/// `GetCreditCardFormEvent`: the event for the three parts.
pub fn get_credit_card_form_event(
    site_visit: SiteVisit,
    referring_app: ReferringApp,
    heuristic: FieldDetectionHeuristic,
) -> CreditCardFormEvent {
    let ordinal = 100 * site_visit as i32 + 10 * referring_app as i32 + heuristic as i32;
    debug_assert!(ordinal <= CreditCardFormEvent::MAX_VALUE.0);
    CreditCardFormEvent(ordinal)
}

/// `LogEvent`: records the event in `SBClientPhishing.CreditCardFormEvent3` and
/// in the same histogram with `event_name` appended.
pub fn log_event(
    histograms: &Histograms,
    site_visit: SiteVisit,
    referring_app: ReferringApp,
    field_heuristic: FieldDetectionHeuristic,
    event_name: &str,
) {
    let event = get_credit_card_form_event(site_visit, referring_app, field_heuristic);
    histograms.record("SBClientPhishing.CreditCardFormEvent3", i64::from(event.0));
    histograms.record(
        &format!("SBClientPhishing.CreditCardFormEvent3.{event_name}"),
        i64::from(event.0),
    );
}

/// `LogDedupedEvent`: records the event in `SBClientPhishing.CreditCardFormDedupedEvent`
/// and in the same histogram with `event_name` appended.
pub fn log_deduped_event(
    histograms: &Histograms,
    site_visit: SiteVisit,
    referring_app: ReferringApp,
    field_heuristic: FieldDetectionHeuristic,
    event_name: &str,
) {
    let event = get_credit_card_form_event(site_visit, referring_app, field_heuristic);
    histograms.record(
        "SBClientPhishing.CreditCardFormDedupedEvent",
        i64::from(event.0),
    );
    histograms.record(
        &format!("SBClientPhishing.CreditCardFormDedupedEvent.{event_name}"),
        i64::from(event.0),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows of the C++ test table: site visit, referring app, heuristic and
    /// the expected event.
    const GET_CREDIT_CARD_FORM_EVENT_TEST_CASES: [(
        SiteVisit,
        ReferringApp,
        FieldDetectionHeuristic,
        CreditCardFormEvent,
    ); 36] = [
        (
            SiteVisit::Unknown,
            ReferringApp::NoReferringApp,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_NO_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::Unknown,
            ReferringApp::NoReferringApp,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::Unknown,
            ReferringApp::NoReferringApp,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
        (
            SiteVisit::Unknown,
            ReferringApp::OtherApp,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_OTHER_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::Unknown,
            ReferringApp::OtherApp,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::Unknown,
            ReferringApp::OtherApp,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
        (
            SiteVisit::Unknown,
            ReferringApp::Chrome,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_CHROME_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::Unknown,
            ReferringApp::Chrome,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::Unknown,
            ReferringApp::Chrome,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
        (
            SiteVisit::Unknown,
            ReferringApp::SmsApp,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_SMS_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::Unknown,
            ReferringApp::SmsApp,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::Unknown,
            ReferringApp::SmsApp,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::UNKNOWN_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::NoReferringApp,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::NEW_SITE_VISIT_NO_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::NoReferringApp,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::NEW_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::NoReferringApp,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::NEW_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::OtherApp,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::NEW_SITE_VISIT_OTHER_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::OtherApp,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::NEW_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::OtherApp,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::NEW_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::Chrome,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::NEW_SITE_VISIT_CHROME_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::Chrome,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::NEW_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::Chrome,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::NEW_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::SmsApp,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::NEW_SITE_VISIT_SMS_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::SmsApp,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::NEW_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::New,
            ReferringApp::SmsApp,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::NEW_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::NoReferringApp,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::REPEAT_SITE_VISIT_NO_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::NoReferringApp,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::REPEAT_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::NoReferringApp,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::REPEAT_SITE_VISIT_NO_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::OtherApp,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::REPEAT_SITE_VISIT_OTHER_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::OtherApp,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::REPEAT_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::OtherApp,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::REPEAT_SITE_VISIT_OTHER_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::Chrome,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::REPEAT_SITE_VISIT_CHROME_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::Chrome,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::REPEAT_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::Chrome,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::REPEAT_SITE_VISIT_CHROME_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::SmsApp,
            FieldDetectionHeuristic::NoDetectionHeuristic,
            CreditCardFormEvent::REPEAT_SITE_VISIT_SMS_REFERRING_APP_NO_DETECTION_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::SmsApp,
            FieldDetectionHeuristic::AutofillLocal,
            CreditCardFormEvent::REPEAT_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_LOCAL_HEURISTIC,
        ),
        (
            SiteVisit::Repeat,
            ReferringApp::SmsApp,
            FieldDetectionHeuristic::AutofillServer,
            CreditCardFormEvent::REPEAT_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC,
        ),
    ];

    /// The event names that the C++ test uses for each (site, app, heuristic).
    const LOG_EVENT_NAMES: [&str; 2] = ["OnAfterFocusOnFormField", "OnFieldTypesDetermined"];

    #[test]
    fn max_values() {
        assert_eq!(SiteVisit::MAX_VALUE, SiteVisit::Repeat);
        assert_eq!(ReferringApp::MAX_VALUE, ReferringApp::SmsApp);
        assert_eq!(
            FieldDetectionHeuristic::MAX_VALUE,
            FieldDetectionHeuristic::AutofillServer
        );
        assert_eq!(
            CreditCardFormEvent::MAX_VALUE,
            CreditCardFormEvent::REPEAT_SITE_VISIT_SMS_REFERRING_APP_AUTOFILL_SERVER_HEURISTIC
        );
    }

    #[test]
    fn get_expected_event() {
        for (site_visit, referring_app, heuristic, expected_event) in
            GET_CREDIT_CARD_FORM_EVENT_TEST_CASES
        {
            let event = get_credit_card_form_event(site_visit, referring_app, heuristic);
            assert_eq!(event, expected_event);
        }
    }

    #[test]
    fn log_event_logs_expected_histogram() {
        for (site_visit, referring_app, field_heuristic, expected_event) in
            GET_CREDIT_CARD_FORM_EVENT_TEST_CASES
        {
            for event_name in LOG_EVENT_NAMES {
                let histograms = Histograms::default();
                let suffixed_histogram =
                    format!("SBClientPhishing.CreditCardFormEvent3.{event_name}");
                assert_eq!(0, histograms.total("SBClientPhishing.CreditCardFormEvent3"));
                assert_eq!(0, histograms.total(&suffixed_histogram));
                log_event(
                    &histograms,
                    site_visit,
                    referring_app,
                    field_heuristic,
                    event_name,
                );
                assert_eq!(
                    1,
                    histograms.count(
                        "SBClientPhishing.CreditCardFormEvent3",
                        i64::from(expected_event.0)
                    )
                );
                assert_eq!(
                    1,
                    histograms.count(&suffixed_histogram, i64::from(expected_event.0))
                );
            }
        }
    }

    #[test]
    fn log_deduped_event_logs_expected_histogram() {
        for (site_visit, referring_app, field_heuristic, expected_event) in
            GET_CREDIT_CARD_FORM_EVENT_TEST_CASES
        {
            for event_name in LOG_EVENT_NAMES {
                let histograms = Histograms::default();
                let suffixed_histogram =
                    format!("SBClientPhishing.CreditCardFormDedupedEvent.{event_name}");
                assert_eq!(
                    0,
                    histograms.total("SBClientPhishing.CreditCardFormDedupedEvent")
                );
                assert_eq!(0, histograms.total(&suffixed_histogram));
                log_deduped_event(
                    &histograms,
                    site_visit,
                    referring_app,
                    field_heuristic,
                    event_name,
                );
                assert_eq!(
                    1,
                    histograms.count(
                        "SBClientPhishing.CreditCardFormDedupedEvent",
                        i64::from(expected_event.0)
                    )
                );
                assert_eq!(
                    1,
                    histograms.count(&suffixed_histogram, i64::from(expected_event.0))
                );
            }
        }
    }
}
