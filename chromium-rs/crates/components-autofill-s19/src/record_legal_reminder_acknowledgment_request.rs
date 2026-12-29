// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/record_legal_reminder_acknowledgment_request.h`
//! and `.cc`: the request that records the user's acknowledgment after the
//! Wallet reminder notice is shown.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, PaymentsRequest,
};
use components_autofill_s12::payments_request_details::RecordLegalReminderAcknowledgmentRequestDetails;

/// The URL path of the request.
const RECORD_LEGAL_REMINDER_ACKNOWLEDGMENT_REQUEST_PATH: &str =
    "payments/apis/chromepaymentsservice/recordlegalreminderacknowledgment";

/// `OnceCallback<void(PaymentsRpcResult)>`.
pub type RecordLegalReminderAcknowledgmentCallback = Box<dyn FnOnce(PaymentsRpcResult)>;

/// `RecordLegalReminderAcknowledgmentRequest`.
pub struct RecordLegalReminderAcknowledgmentRequest {
    request_details: RecordLegalReminderAcknowledgmentRequestDetails,
    chrome_major_version: i32,
    callback: Option<RecordLegalReminderAcknowledgmentCallback>,
}

impl RecordLegalReminderAcknowledgmentRequest {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        request_details: RecordLegalReminderAcknowledgmentRequestDetails,
        chrome_major_version: i32,
        callback: RecordLegalReminderAcknowledgmentCallback,
    ) -> Self {
        Self {
            request_details,
            chrome_major_version,
            callback: Some(callback),
        }
    }
}

impl PaymentsRequest for RecordLegalReminderAcknowledgmentRequest {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        RECORD_LEGAL_REMINDER_ACKNOWLEDGMENT_REQUEST_PATH.to_owned()
    }

    /// `GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/json".to_owned()
    }

    /// `GetRequestContent`.
    fn get_request_content(&mut self) -> String {
        let mut context = Dict::new();
        context.insert(
            "language_code".to_owned(),
            Value::from(self.request_details.app_locale.tag_string()),
        );
        context.insert(
            "billable_service".to_owned(),
            Value::Int(self.request_details.billable_service_number),
        );
        if self.request_details.billing_customer_number != 0 {
            context.insert(
                "customer_context".to_owned(),
                Value::Dict(build_customer_context_dictionary(
                    self.request_details.billing_customer_number,
                )),
            );
        }

        let mut request_dict = Dict::new();
        request_dict.insert("context".to_owned(), Value::Dict(context));
        request_dict.insert(
            "chrome_user_context".to_owned(),
            Value::Dict(self.build_chrome_user_context()),
        );
        request_dict.insert(
            "legal_message_token".to_owned(),
            Value::from(self.request_details.legal_message_token.as_str()),
        );
        request_dict.insert(
            "flow_type".to_owned(),
            Value::Int(self.request_details.flow_type as i32),
        );

        Value::Dict(request_dict).to_json()
    }

    /// `ParseResponse`. An empty response indicates success, so nothing is
    /// read.
    fn parse_response(&mut self, _response: &Dict) {}

    /// `IsResponseComplete`. The response has no fields to check.
    fn is_response_complete(&mut self) -> bool {
        true
    }

    /// `RespondToDelegate`. The callback runs once.
    ///
    /// # Panics
    ///
    /// Panics if called a second time, since the C++ callback is moved out.
    fn respond_to_delegate(&mut self, result: PaymentsRpcResult) {
        let Some(callback) = self.callback.take() else {
            panic!("RespondToDelegate called twice");
        };
        callback(result);
    }

    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s12::payments_request_details::{
        get_known_language_tag, LegalReminderFlowType,
    };
    use std::cell::Cell;
    use std::rc::Rc;

    const APP_LOCALE: &str = "en-US";
    const BILLABLE_SERVICE_NUMBER: i32 = 1234;
    const BILLING_CUSTOMER_NUMBER: i64 = 111_222_333;
    const TRACKED_LEGAL_MESSAGE_TOKEN: &str = "test_token";

    fn request_details() -> RecordLegalReminderAcknowledgmentRequestDetails {
        RecordLegalReminderAcknowledgmentRequestDetails {
            app_locale: get_known_language_tag(APP_LOCALE),
            billable_service_number: BILLABLE_SERVICE_NUMBER,
            billing_customer_number: BILLING_CUSTOMER_NUMBER,
            legal_message_token: TRACKED_LEGAL_MESSAGE_TOKEN.to_owned(),
            flow_type: LegalReminderFlowType::ChromeDownstream,
        }
    }

    fn request() -> RecordLegalReminderAcknowledgmentRequest {
        RecordLegalReminderAcknowledgmentRequest::new(request_details(), 0, Box::new(|_| {}))
    }

    #[test]
    fn get_request_content_contains_expected_data() {
        let mut request = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis/chromepaymentsservice/recordlegalreminderacknowledgment"
        );
        assert_eq!(request.get_request_content_type(), "application/json");
        let content = request.get_request_content();
        assert!(!content.is_empty());
        assert!(content.contains("language_code"));
        assert!(content.contains(APP_LOCALE));
        assert!(content.contains("billable_service"));
        assert!(content.contains(&BILLABLE_SERVICE_NUMBER.to_string()));
        assert!(content.contains("customer_context"));
        assert!(content.contains("external_customer_id"));
        assert!(content.contains(&BILLING_CUSTOMER_NUMBER.to_string()));
        assert!(content.contains("legal_message_token"));
        assert!(content.contains(TRACKED_LEGAL_MESSAGE_TOKEN));
        assert!(content.contains("flow_type"));
        assert!(content.contains(&(LegalReminderFlowType::ChromeDownstream as i32).to_string()));
    }

    #[test]
    fn parse_response() {
        let mut request = request();
        request.parse_response(&Dict::new());
        assert!(request.is_response_complete());
    }

    #[test]
    fn respond_to_delegate_runs_the_callback_with_the_result() {
        let seen = Rc::new(Cell::new(None));
        let sink = Rc::clone(&seen);
        let mut request = RecordLegalReminderAcknowledgmentRequest::new(
            request_details(),
            0,
            Box::new(move |result| sink.set(Some(result))),
        );
        request.respond_to_delegate(PaymentsRpcResult::Success);
        assert_eq!(seen.get(), Some(PaymentsRpcResult::Success));
    }
}
