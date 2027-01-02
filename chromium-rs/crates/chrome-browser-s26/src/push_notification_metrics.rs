// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/push_notification/metrics/push_notification_metrics.{h,cc}`.
//!
//! The histograms are recorded into the `Histograms` that the caller passes in.
//! Times are recorded in milliseconds, and booleans as 0 or 1, as in C++.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

const TOTAL_TOKEN_RETRIEVAL_TIME: &str = "PushNotification.ChromeOS.GCM.Token.RetrievalTime";
const TOTAL_SUCCESSFUL_REGISTRATION_RESPONSE_TIME: &str =
    "PushNotification.ChromeOS.MultiLoginUpdateApi.ResponseTime.Success";
const TOTAL_FAILED_REGISTRATION_RESPONSE_TIME: &str =
    "PushNotification.ChromeOS.MultiLoginUpdateApi.ResponseTime.Failure";
const GCM_TOKEN_RETRIEVAL_RESULT: &str = "PushNotification.ChromeOS.GCM.Token.RetrievalResult";
const OAUTH_TOKEN_RETRIEVAL_RESULT: &str = "PushNotification.ChromeOS.OAuth.Token.RetrievalResult";
const SERVICE_REGISTRATION_RESULT: &str = "PushNotification.ChromeOS.Registration.Result";

/// `RecordPushNotificationServiceTimeToRetrieveToken`: `UmaHistogramTimes`.
pub fn record_push_notification_service_time_to_retrieve_token(
    histograms: &Histograms,
    total_retrieval_time: TimeDelta,
) {
    histograms.record(TOTAL_TOKEN_RETRIEVAL_TIME, total_retrieval_time.in_millis());
}

/// `RecordPushNotificationServiceTimeToReceiveRegistrationSuccessResponse`.
pub fn record_push_notification_service_time_to_receive_registration_success_response(
    histograms: &Histograms,
    registration_response_time: TimeDelta,
) {
    histograms.record(
        TOTAL_SUCCESSFUL_REGISTRATION_RESPONSE_TIME,
        registration_response_time.in_millis(),
    );
}

/// `RecordPushNotificationServiceTimeToReceiveRegistrationFailureResponse`.
pub fn record_push_notification_service_time_to_receive_registration_failure_response(
    histograms: &Histograms,
    registration_response_time: TimeDelta,
) {
    histograms.record(
        TOTAL_FAILED_REGISTRATION_RESPONSE_TIME,
        registration_response_time.in_millis(),
    );
}

/// `RecordPushNotificationGcmTokenRetrievalResult`: `UmaHistogramBoolean`.
pub fn record_push_notification_gcm_token_retrieval_result(histograms: &Histograms, success: bool) {
    histograms.record(GCM_TOKEN_RETRIEVAL_RESULT, i64::from(success));
}

/// `RecordPushNotificationOAuthTokenRetrievalResult`: `UmaHistogramBoolean`.
pub fn record_push_notification_oauth_token_retrieval_result(
    histograms: &Histograms,
    success: bool,
) {
    histograms.record(OAUTH_TOKEN_RETRIEVAL_RESULT, i64::from(success));
}

/// `RecordPushNotificationServiceRegistrationResult`: `UmaHistogramBoolean`.
pub fn record_push_notification_service_registration_result(
    histograms: &Histograms,
    success: bool,
) {
    histograms.record(SERVICE_REGISTRATION_RESULT, i64::from(success));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_times_in_milliseconds_and_booleans_as_numbers() {
        let histograms = Histograms::default();
        record_push_notification_service_time_to_retrieve_token(
            &histograms,
            TimeDelta::from_millis(250),
        );
        assert_eq!(histograms.samples(TOTAL_TOKEN_RETRIEVAL_TIME), vec![250]);
        record_push_notification_gcm_token_retrieval_result(&histograms, true);
        record_push_notification_oauth_token_retrieval_result(&histograms, false);
        record_push_notification_service_registration_result(&histograms, true);
        assert_eq!(histograms.samples(GCM_TOKEN_RETRIEVAL_RESULT), vec![1]);
        assert_eq!(histograms.samples(OAUTH_TOKEN_RETRIEVAL_RESULT), vec![0]);
        assert_eq!(histograms.samples(SERVICE_REGISTRATION_RESULT), vec![1]);
    }
}
