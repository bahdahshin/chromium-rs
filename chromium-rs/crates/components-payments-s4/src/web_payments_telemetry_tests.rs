// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `web_payments_telemetry`. The C++ tests read the histograms with
//! `HistogramTester` and the UKM entries with `TestAutoSetUkmRecorder`. Here the
//! [`Histograms`] and [`FakeUkmRecorder`] do that.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use chromium_base::metrics_hashes::hash_metric_name;
use chromium_base::observers::ObserverList;
use chromium_base::strings::base64url_encode;
use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_recorder::{Observer, UkmRecorder};
use url_s2::gurl::GURL;

use super::*;

const SOURCE_ID: SourceId = 1;

/// `ukm::TestAutoSetUkmRecorder`: keeps the entries that are recorded.
#[derive(Default)]
struct FakeUkmRecorder {
    observers: ObserverList<dyn Observer>,
    entries: RefCell<Vec<UkmEntry>>,
}

impl FakeUkmRecorder {
    /// `GetEntriesByName(name)`: the source ID and metrics of each entry of the event.
    fn entries_by_name(&self, name: &str) -> Vec<(SourceId, BTreeMap<u64, i64>)> {
        let hash = hash_metric_name(name);
        self.entries
            .borrow()
            .iter()
            .filter(|entry| entry.event_hash == hash)
            .map(|entry| (entry.source_id, entry.metrics.clone()))
            .collect()
    }
}

impl UkmRecorder for FakeUkmRecorder {
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    fn add_entry(&self, entry: Box<UkmEntry>) {
        self.entries.borrow_mut().push(*entry);
    }

    fn record_web_dx_features(&self, _: SourceId, _: &BTreeSet<i32>, _: usize) {}

    fn update_source_url(&self, _: SourceId, _: &GURL) {}

    fn update_app_url(
        &self,
        _: SourceId,
        _: &GURL,
        _: services_network_s8::metrics::public::cpp::ukm_recorder::AppType,
    ) {
    }

    fn record_navigation(&self, _: SourceId, _: &services_tracing_s4::ukm_source::NavigationData) {}

    fn mark_source_for_deletion(&self, _: SourceId) {}
}

/// `Base64UrlEncode(input, OMIT_PADDING)`.
fn base64url_encode_string(input: &str) -> String {
    base64url_encode(input.as_bytes(), false)
}

/// `CreateCResJson`.
fn create_cres_json(trans_status: &str) -> String {
    format!(r#"{{"transStatus":"{trans_status}"}}"#)
}

/// The histograms and the UKM recorder of one test.
#[derive(Default)]
struct Fixture {
    histograms: Histograms,
    recorder: FakeUkmRecorder,
}

impl Fixture {
    fn record(&self, form_data: &[u8]) -> bool {
        record_three_d_secure_telemetry_from_form_data(
            form_data,
            SOURCE_ID,
            &self.histograms,
            &self.recorder,
        )
    }

    /// `ExpectUniqueSample`: one sample, with this value.
    fn expect_unique_sample(&self, name: &str, value: i64) {
        assert_eq!(1, self.histograms.total(name));
        assert_eq!(1, self.histograms.count(name, value));
    }

    fn expect_total_count(&self, name: &str, count: usize) {
        assert_eq!(count, self.histograms.total(name));
    }

    fn challenge_request_entries(&self) -> Vec<(SourceId, BTreeMap<u64, i64>)> {
        self.recorder.entries_by_name(CHALLENGE_REQUEST_EVENT)
    }

    fn challenge_response_entries(&self) -> Vec<(SourceId, BTreeMap<u64, i64>)> {
        self.recorder.entries_by_name(CHALLENGE_RESPONSE_EVENT)
    }
}

/// `ExpectEntryMetric`.
fn expect_entry_metric(metrics: &BTreeMap<u64, i64>, metric_name: &str, value: i64) {
    assert_eq!(
        Some(&value),
        metrics.get(&hash_metric_name(metric_name)),
        "{metric_name}"
    );
}

#[test]
fn unrelated_form_data() {
    let fixture = Fixture::default();
    assert!(!fixture.record(b"username=foo&password=bar"));
    fixture.expect_total_count(CHALLENGE_REQUEST_HISTOGRAM, 0);
    fixture.expect_total_count(CHALLENGE_RESPONSE_HISTOGRAM, 0);
    assert!(fixture.challenge_request_entries().is_empty());
    assert!(fixture.challenge_response_entries().is_empty());
}

#[test]
fn challenge_request_telemetry() {
    let fixture = Fixture::default();
    assert!(fixture.record(b"creq=sample_challenge_request"));
    fixture.expect_unique_sample(CHALLENGE_REQUEST_HISTOGRAM, 1);
    fixture.expect_total_count(CHALLENGE_RESPONSE_HISTOGRAM, 0);

    let entries = fixture.challenge_request_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].0, SOURCE_ID);
    expect_entry_metric(&entries[0].1, CHALLENGE_REQUEST_METRIC, 1);
    assert!(fixture.challenge_response_entries().is_empty());
}

#[test]
fn challenge_response_telemetry_valid_statuses() {
    use ThreeDSecureTransactionStatus as Status;
    let test_cases = [
        ("Y", Status::Success),
        ("N", Status::Denied),
        ("U", Status::CouldNotBePerformed),
        ("A", Status::AttemptsProcessingPerformed),
        ("C", Status::ChallengeRequired),
        ("D", Status::ChallengeRequiredDecoupled),
        ("R", Status::Rejected),
        ("I", Status::InformationalOnly),
        ("S", Status::ChallengeUsingSpc),
        ("y", Status::Success),
        ("n", Status::Denied),
        ("u", Status::CouldNotBePerformed),
        ("a", Status::AttemptsProcessingPerformed),
        ("c", Status::ChallengeRequired),
        ("d", Status::ChallengeRequiredDecoupled),
        ("r", Status::Rejected),
        ("i", Status::InformationalOnly),
        ("s", Status::ChallengeUsingSpc),
    ];
    for (status_char, expected_status) in test_cases {
        let fixture = Fixture::default();
        let form_data = format!(
            "cres={}",
            base64url_encode_string(&create_cres_json(status_char))
        );
        assert!(fixture.record(form_data.as_bytes()));
        fixture.expect_unique_sample(CHALLENGE_RESPONSE_HISTOGRAM, expected_status as i64);
        fixture.expect_total_count(CHALLENGE_REQUEST_HISTOGRAM, 0);

        let entries = fixture.challenge_response_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, SOURCE_ID);
        expect_entry_metric(
            &entries[0].1,
            CHALLENGE_RESPONSE_METRIC,
            expected_status as i64,
        );
        assert!(fixture.challenge_request_entries().is_empty());
    }
}

#[test]
fn challenge_response_telemetry_case_insensitive_transaction_status_key() {
    for key in ["transstatus", "TRANSSTATUS", "TransStatus"] {
        let fixture = Fixture::default();
        let json = format!(r#"{{"{key}":"Y"}}"#);
        let form_data = format!("cres={}", base64url_encode_string(&json));
        fixture.record(form_data.as_bytes());
        fixture.expect_unique_sample(
            CHALLENGE_RESPONSE_HISTOGRAM,
            ThreeDSecureTransactionStatus::Success as i64,
        );
    }
}

#[test]
fn case_insensitive_form_data_keys() {
    for key in ["CREQ", "CReq", "creq"] {
        let fixture = Fixture::default();
        fixture.record(format!("{key}=sample_challenge_request").as_bytes());
        fixture.expect_unique_sample(CHALLENGE_REQUEST_HISTOGRAM, 1);
    }
    for key in ["CRES", "CRes", "cres"] {
        let fixture = Fixture::default();
        let form_data = format!("{key}={}", base64url_encode_string(&create_cres_json("Y")));
        fixture.record(form_data.as_bytes());
        fixture.expect_unique_sample(
            CHALLENGE_RESPONSE_HISTOGRAM,
            ThreeDSecureTransactionStatus::Success as i64,
        );
    }
}

#[test]
fn challenge_response_telemetry_unknown_statuses() {
    let invalid_jsons = [
        create_cres_json("X"),                   // Unrecognized status character
        create_cres_json(""),                    // Empty status
        create_cres_json("YY"),                  // Multi-character status
        r#"{"otherField":"value"}"#.to_string(), // Missing transStatus
        r#"{"transStatus":123}"#.to_string(),    // Non-string transStatus
        r#"{"transStatus":true}"#.to_string(),   // Boolean transStatus
        "not_a_valid_json_string".to_string(),   // Invalid JSON
    ];
    for json in invalid_jsons {
        let fixture = Fixture::default();
        let form_data = format!("cres={}", base64url_encode_string(&json));
        assert!(fixture.record(form_data.as_bytes()));
        fixture.expect_unique_sample(
            CHALLENGE_RESPONSE_HISTOGRAM,
            ThreeDSecureTransactionStatus::Unknown as i64,
        );
        fixture.expect_total_count(CHALLENGE_REQUEST_HISTOGRAM, 0);

        let entries = fixture.challenge_response_entries();
        assert_eq!(entries.len(), 1);
        expect_entry_metric(
            &entries[0].1,
            CHALLENGE_RESPONSE_METRIC,
            ThreeDSecureTransactionStatus::Unknown as i64,
        );
        assert!(fixture.challenge_request_entries().is_empty());
    }
}

#[test]
fn challenge_response_telemetry_encrypted_jwe() {
    let fixture = Fixture::default();
    // RFC 7516 JSON Web Encryption (JWE) compact serialization string:
    // BASE64URL(Protected Header).BASE64URL(Encrypted Key).BASE64URL(IV).
    // BASE64URL(Ciphertext).BASE64URL(Authentication Tag)
    let jwe = concat!(
        "eyJhbGciOiJSU0ExXzUiLCJlbmMiOiJBMTI4Q0JDLUhTMjU2In0.",
        "UGhIOguFailaqAn0_JHAkWGqqDaioIGPBAEBPqsuTO4TXdzUAvnCxfndoAqudaZWYemmE00D",
        "a_z4GQ0_gevmUhBpKt_xwwAiExoDZWoiK0gyTFsPXWGxCpElSRS8uvPTOG42XuBpLOCAcNc",
        "pq7uLqtuSTFaQO59bVDiGDQu_ly2OOVC38nJLgy1hyGQDxacWm8smLXyhnxxx0IKndihQiA",
        "mRmVMwGMXhz945mlPdkZ87X6li4BOFcT5qP036znVV03cvHiKTiN75qqbYHyKnYkhFlvMQ",
        "J59tATzx87Pn9lPlVOECQeaTdHodTfZuoOH88MgU10PWCf252WVGYFs6UUCBKjg.",
        "AxY8DCtDaGlsbGljb3RoZQ.",
        "KDlTtXchhZTGufMYmOYGS4HffxPSnvxxo63n2YsTyUQ.",
        "7AEfFlyCLHHZmrientbOTw",
    );
    let form_data = format!("cres={jwe}");
    assert!(fixture.record(form_data.as_bytes()));
    fixture.expect_unique_sample(
        CHALLENGE_RESPONSE_HISTOGRAM,
        ThreeDSecureTransactionStatus::JsonEncrypted as i64,
    );
    fixture.expect_total_count(CHALLENGE_REQUEST_HISTOGRAM, 0);

    let entries = fixture.challenge_response_entries();
    assert_eq!(entries.len(), 1);
    expect_entry_metric(
        &entries[0].1,
        CHALLENGE_RESPONSE_METRIC,
        ThreeDSecureTransactionStatus::JsonEncrypted as i64,
    );
    assert!(fixture.challenge_request_entries().is_empty());
}

#[test]
fn challenge_response_telemetry_invalid_base64_without_dots() {
    let fixture = Fixture::default();
    assert!(fixture.record(b"cres=invalid!char#without%dots"));
    fixture.expect_unique_sample(
        CHALLENGE_RESPONSE_HISTOGRAM,
        ThreeDSecureTransactionStatus::Unknown as i64,
    );
    fixture.expect_total_count(CHALLENGE_REQUEST_HISTOGRAM, 0);

    let entries = fixture.challenge_response_entries();
    assert_eq!(entries.len(), 1);
    expect_entry_metric(
        &entries[0].1,
        CHALLENGE_RESPONSE_METRIC,
        ThreeDSecureTransactionStatus::Unknown as i64,
    );
    assert!(fixture.challenge_request_entries().is_empty());
}

#[test]
fn challenge_response_telemetry_percent_encoded_padding() {
    let fixture = Fixture::default();
    // {"transStatus":"Y"} Base64Url-encoded with padding is
    // eyJ0cmFuc1N0YXR1cyI6IlkifQ== Standard form submissions encode '=' as '%3D'.
    assert!(fixture.record(b"cres=eyJ0cmFuc1N0YXR1cyI6IlkifQ%3D%3D"));
    fixture.expect_unique_sample(
        CHALLENGE_RESPONSE_HISTOGRAM,
        ThreeDSecureTransactionStatus::Success as i64,
    );
    fixture.expect_total_count(CHALLENGE_REQUEST_HISTOGRAM, 0);

    let entries = fixture.challenge_response_entries();
    assert_eq!(entries.len(), 1);
    expect_entry_metric(
        &entries[0].1,
        CHALLENGE_RESPONSE_METRIC,
        ThreeDSecureTransactionStatus::Success as i64,
    );
    assert!(fixture.challenge_request_entries().is_empty());
}

/// The two `FUZZ_TEST` harnesses of the C++ file call the function with the
/// form data and with a `cres` value, and check only that it returns. Here a
/// fixed set of odd inputs runs through both forms.
#[test]
fn fuzz_harness_inputs_do_not_panic() {
    let inputs: [&[u8]; 12] = [
        b"",
        b"%",
        b"%zz",
        b"cres",
        b"CREQ=",
        b"cres=%FF%FE",
        b"\xff\xfe\xfd",
        b"a=b&cReq",
        b"cres=.....",
        b"cres=eyJ9.",
        b"creq=%00&cres=%00",
        "cres=\u{e9}\u{1f600}".as_bytes(),
    ];
    for input in inputs {
        let fixture = Fixture::default();
        fixture.record(input);
        let mut form_data = b"cres=".to_vec();
        form_data.extend_from_slice(input);
        fixture.record(&form_data);
    }
}

#[test]
fn statuses_have_the_enum_values() {
    assert_eq!(
        THREE_D_SECURE_TRANSACTION_STATUS_MAX_VALUE as i64,
        ThreeDSecureTransactionStatus::ChallengeUsingSpc as i64
    );
    assert_eq!(ThreeDSecureTransactionStatus::Unknown as i64, 0);
    assert_eq!(ThreeDSecureTransactionStatus::JsonEncrypted as i64, 1);
}
