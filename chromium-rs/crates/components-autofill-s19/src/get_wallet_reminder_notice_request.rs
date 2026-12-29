// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/get_wallet_reminder_notice_request.h`
//! and `.cc`: the request that gets the Wallet reminder notice legal message
//! and acknowledgment token, or checks if the user has already acknowledged.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, PaymentsRequest,
};
use components_autofill_s12::payments_request_details::{
    GetWalletReminderNoticeRequestDetails, GetWalletReminderNoticeResponseDetails,
};
use components_autofill_s4::legal_message_line::{LegalMessageLine, MessageFormat};

/// The URL path of the request.
const GET_WALLET_REMINDER_NOTICE_REQUEST_PATH: &str =
    "payments/apis/chromepaymentsservice/getwalletremindernotice";

/// `OnceCallback<void(PaymentsRpcResult, const GetWalletReminderNoticeResponseDetails&)>`.
pub type GetWalletReminderNoticeCallback =
    Box<dyn FnOnce(PaymentsRpcResult, &GetWalletReminderNoticeResponseDetails)>;

/// `GetWalletReminderNoticeRequest`.
///
/// The legal messages are formatted by `formatter`, which is the ICU message
/// formatter of the C++ code. It is taken as a trait.
pub struct GetWalletReminderNoticeRequest<F: MessageFormat> {
    request_details: GetWalletReminderNoticeRequestDetails,
    response_details: GetWalletReminderNoticeResponseDetails,
    formatter: F,
    chrome_major_version: i32,
    callback: Option<GetWalletReminderNoticeCallback>,
}

impl<F: MessageFormat> GetWalletReminderNoticeRequest<F> {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        request_details: GetWalletReminderNoticeRequestDetails,
        formatter: F,
        chrome_major_version: i32,
        callback: GetWalletReminderNoticeCallback,
    ) -> Self {
        Self {
            request_details,
            response_details: GetWalletReminderNoticeResponseDetails::default(),
            formatter,
            chrome_major_version,
            callback: Some(callback),
        }
    }

    /// The response that `ParseResponse` has read so far.
    pub fn response_details(&self) -> &GetWalletReminderNoticeResponseDetails {
        &self.response_details
    }
}

impl<F: MessageFormat> PaymentsRequest for GetWalletReminderNoticeRequest<F> {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        GET_WALLET_REMINDER_NOTICE_REQUEST_PATH.to_owned()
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

        Value::Dict(request_dict).to_json()
    }

    /// `ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        if let Some(legal_message) = response.get("legal_message").and_then(Value::as_dict) {
            LegalMessageLine::parse(
                &self.formatter,
                legal_message,
                &mut self.response_details.legal_message_lines,
                true,
            );
            if let Some(acknowledgement_token) = legal_message.get("token").and_then(Value::as_str)
            {
                self.response_details.acknowledgement_token = acknowledgement_token.to_owned();
            }
        }
        self.response_details.has_user_been_shown_reminder = response
            .get("has_user_been_shown_reminder")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        self.response_details.has_user_been_shown_reminder
            || (!self.response_details.legal_message_lines.is_empty()
                && !self.response_details.acknowledgement_token.is_empty())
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
        callback(result, &self.response_details);
    }

    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s12::payments_request_details::get_known_language_tag;

    const APP_LOCALE: &str = "en-US";
    const BILLABLE_SERVICE_NUMBER: i32 = 1234;
    const BILLING_CUSTOMER_NUMBER: i64 = 111_222_333;

    /// A formatter for the tests. The templates in the tests have no
    /// placeholders, so the pattern is the text.
    struct IdentityFormat;

    impl MessageFormat for IdentityFormat {
        fn format_with_numbered_args(&self, pattern: &str, _args: &[&str]) -> String {
            pattern.to_owned()
        }
    }

    fn request_details() -> GetWalletReminderNoticeRequestDetails {
        GetWalletReminderNoticeRequestDetails {
            app_locale: get_known_language_tag(APP_LOCALE),
            billable_service_number: BILLABLE_SERVICE_NUMBER,
            billing_customer_number: BILLING_CUSTOMER_NUMBER,
        }
    }

    fn request() -> GetWalletReminderNoticeRequest<IdentityFormat> {
        GetWalletReminderNoticeRequest::new(
            request_details(),
            IdentityFormat,
            0,
            Box::new(|_, _| {}),
        )
    }

    /// A `legal_message` with one line of `template` and the `token`, if any.
    fn legal_message(template: &str, token: Option<&str>) -> Value {
        let mut line = Dict::new();
        line.insert("template".to_owned(), Value::from(template));
        let mut message = Dict::new();
        message.insert("line".to_owned(), Value::List(vec![Value::Dict(line)]));
        if let Some(token) = token {
            message.insert("token".to_owned(), Value::from(token));
        }
        Value::Dict(message)
    }

    #[test]
    fn get_request_content_contains_expected_data() {
        let mut request = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis/chromepaymentsservice/getwalletremindernotice"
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
    }

    #[test]
    fn parse_response_user_not_shown_reminder_legal_message_present_response_is_complete() {
        let mut request = request();
        let mut response = Dict::new();
        response.insert(
            "has_user_been_shown_reminder".to_owned(),
            Value::Bool(false),
        );
        response.insert(
            "legal_message".to_owned(),
            legal_message("some legal message line", Some("some_token")),
        );
        request.parse_response(&response);

        let details = request.response_details();
        assert!(!details.has_user_been_shown_reminder);
        assert_eq!(details.acknowledgement_token, "some_token");
        assert_eq!(details.legal_message_lines.len(), 1);
        assert_eq!(
            details.legal_message_lines[0].text(),
            "some legal message line"
        );
        assert!(request.is_response_complete());
    }

    #[test]
    fn parse_response_user_already_shown_reminder_response_is_complete() {
        let mut request = request();
        let mut response = Dict::new();
        response.insert("has_user_been_shown_reminder".to_owned(), Value::Bool(true));
        request.parse_response(&response);

        assert!(request.response_details().has_user_been_shown_reminder);
        assert!(request.is_response_complete());
    }

    #[test]
    fn parse_response_user_not_shown_reminder_missing_legal_message_token_response_is_incomplete() {
        let mut request = request();
        let mut response = Dict::new();
        response.insert(
            "has_user_been_shown_reminder".to_owned(),
            Value::Bool(false),
        );
        response.insert(
            "legal_message".to_owned(),
            legal_message("some legal message line", None),
        );
        request.parse_response(&response);

        let details = request.response_details();
        assert!(!details.has_user_been_shown_reminder);
        assert_eq!(details.legal_message_lines.len(), 1);
        assert_eq!(
            details.legal_message_lines[0].text(),
            "some legal message line"
        );
        assert!(!request.is_response_complete());
    }

    #[test]
    fn parse_response_user_not_shown_reminder_missing_legal_message_lines_response_is_incomplete() {
        let mut request = request();
        let mut message = Dict::new();
        message.insert("token".to_owned(), Value::from("some_token"));
        let mut response = Dict::new();
        response.insert(
            "has_user_been_shown_reminder".to_owned(),
            Value::Bool(false),
        );
        response.insert("legal_message".to_owned(), Value::Dict(message));
        request.parse_response(&response);

        let details = request.response_details();
        assert!(!details.has_user_been_shown_reminder);
        assert_eq!(details.acknowledgement_token, "some_token");
        assert!(!request.is_response_complete());
    }
}
