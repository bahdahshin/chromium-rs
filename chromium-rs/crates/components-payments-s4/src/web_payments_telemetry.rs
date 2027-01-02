// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/web_payments_telemetry.{h,cc}`.
//!
//! The C++ functions read `UmaHistogram*` and `ukm::UkmRecorder::Get()`. Here
//! the histograms are passed in as [`Histograms`], and the UKM recorder as a
//! `&dyn UkmRecorder`.

use chromium_base::escape::{unescape_binary_url_component, unescape_rule};
use chromium_base::metrics::Histograms;
use chromium_base::strings::{base64url_decode, Base64UrlDecodePolicy};
use chromium_base::value::Value;
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder::UkmRecorder;
use url_4::component::Component;
use url_parse_s1::url_parse::extract_query_key_value;

/// `payments::ThreeDSecureTransactionStatus`. The values are persisted to logs,
/// so they must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreeDSecureTransactionStatus {
    Unknown = 0,
    JsonEncrypted = 1,
    Success = 2,
    Denied = 3,
    CouldNotBePerformed = 4,
    AttemptsProcessingPerformed = 5,
    ChallengeRequired = 6,
    ChallengeRequiredDecoupled = 7,
    Rejected = 8,
    InformationalOnly = 9,
    ChallengeUsingSpc = 10,
}

/// `ThreeDSecureTransactionStatus::kMaxValue`.
pub const THREE_D_SECURE_TRANSACTION_STATUS_MAX_VALUE: ThreeDSecureTransactionStatus =
    ThreeDSecureTransactionStatus::ChallengeUsingSpc;

const CHALLENGE_REQUEST_HISTOGRAM: &str = "Payments.ThreeDSecure.ChallengeRequest";
const CHALLENGE_RESPONSE_HISTOGRAM: &str = "Payments.ThreeDSecure.ChallengeResponse";

/// The UKM event names, which are also the histogram names.
const CHALLENGE_REQUEST_EVENT: &str = "Payments.ThreeDSecure.ChallengeRequest";
const CHALLENGE_RESPONSE_EVENT: &str = "Payments.ThreeDSecure.ChallengeResponse";
/// The UKM metric names.
const CHALLENGE_REQUEST_METRIC: &str = "ChallengeRequest";
const CHALLENGE_RESPONSE_METRIC: &str = "ChallengeResponse";

const CHALLENGE_REQUEST_KEY: &[u8] = b"cReq";
const CHALLENGE_RESPONSE_KEY: &[u8] = b"cRes";
const TRANSACTION_STATUS_KEY: &str = "transStatus";

/// `GetThreeDSecureTransactionStatus`. `trans_status` is one character.
fn get_three_d_secure_transaction_status(trans_status: &[u8]) -> ThreeDSecureTransactionStatus {
    use ThreeDSecureTransactionStatus as Status;
    // TransStatus should always be a single character.
    let [character] = trans_status else {
        return Status::Unknown;
    };
    match character.to_ascii_uppercase() {
        b'Y' => Status::Success,
        b'N' => Status::Denied,
        b'U' => Status::CouldNotBePerformed,
        b'A' => Status::AttemptsProcessingPerformed,
        b'C' => Status::ChallengeRequired,
        b'D' => Status::ChallengeRequiredDecoupled,
        b'R' => Status::Rejected,
        b'I' => Status::InformationalOnly,
        b'S' => Status::ChallengeUsingSpc,
        _ => Status::Unknown,
    }
}

/// `ParseChallengeResponse`: the status of a `cRes` value.
fn parse_challenge_response(cres_val: &[u8]) -> ThreeDSecureTransactionStatus {
    let unescaped_cres = unescape_binary_url_component(cres_val, unescape_rule::NORMAL);

    let decoded_json = std::str::from_utf8(&unescaped_cres)
        .ok()
        .and_then(|text| base64url_decode(text, Base64UrlDecodePolicy::IgnorePadding));
    let Some(decoded_json) = decoded_json else {
        // The `cres` value could be formatted as JWE (JSON Web Encryption)
        // which is distinguishable from the other formats by the presence
        // of periods in the string. In this case, we won't be able to parse
        // it, so we record it as encrypted JSON.
        return if unescaped_cres.contains(&b'.') {
            ThreeDSecureTransactionStatus::JsonEncrypted
        } else {
            ThreeDSecureTransactionStatus::Unknown
        };
    };

    let Some(json) = std::str::from_utf8(&decoded_json).ok() else {
        return ThreeDSecureTransactionStatus::Unknown;
    };
    let Some(Value::Dict(dict)) = Value::from_json(json) else {
        return ThreeDSecureTransactionStatus::Unknown;
    };
    for (key, value) in &dict {
        if key.eq_ignore_ascii_case(TRANSACTION_STATUS_KEY) {
            if let Some(status) = value.as_str() {
                return get_three_d_secure_transaction_status(status.as_bytes());
            }
        }
    }
    ThreeDSecureTransactionStatus::Unknown
}

/// `RecordThreeDSecureTelemetryFromFormData`. Records the first `cReq` or
/// `cRes` key of the form data, matched case-insensitively. The histograms and
/// the UKM entries are recorded. Returns whether one was recorded.
pub fn record_three_d_secure_telemetry_from_form_data(
    form_data: &[u8],
    source_id: SourceId,
    histograms: &Histograms,
    recorder: &dyn UkmRecorder,
) -> bool {
    let mut query = Component::new(0, form_data.len() as i32);
    while let Some((key, value)) = extract_query_key_value(form_data, &mut query) {
        let key_view = key.as_view_on(form_data).unwrap_or_default();
        if key_view.eq_ignore_ascii_case(CHALLENGE_REQUEST_KEY) {
            histograms.record(CHALLENGE_REQUEST_HISTOGRAM, 1);
            let mut builder = UkmEntryBuilder::new(source_id, CHALLENGE_REQUEST_EVENT);
            builder.set_metric(CHALLENGE_REQUEST_METRIC, 1);
            builder.record(Some(recorder));
            return true;
        }
        if key_view.eq_ignore_ascii_case(CHALLENGE_RESPONSE_KEY) {
            let value_view = value.as_view_on(form_data).unwrap_or_default();
            let result = parse_challenge_response(value_view);
            histograms.record(CHALLENGE_RESPONSE_HISTOGRAM, result as i64);
            let mut builder = UkmEntryBuilder::new(source_id, CHALLENGE_RESPONSE_EVENT);
            builder.set_metric(CHALLENGE_RESPONSE_METRIC, result as i64);
            builder.record(Some(recorder));
            return true;
        }
    }
    false
}

#[cfg(test)]
#[path = "web_payments_telemetry_tests.rs"]
mod tests;
