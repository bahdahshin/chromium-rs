// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/get_details_for_create_bnpl_payment_instrument_request.h`
//! and `.cc`: the request that fetches the details, including the legal
//! message, for creating a buy-now-pay-later payment instrument.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, PaymentsRequest,
    UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::GetDetailsForCreateBnplPaymentInstrumentRequestDetails;
use components_autofill_s4::legal_message_line::{
    LegalMessageLine, LegalMessageLines, MessageFormat,
};

/// The URL path of the request.
const GET_DETAILS_FOR_CREATE_BNPL_PAYMENT_INSTRUMENT_REQUEST_PATH: &str =
    "payments/apis/chromepaymentsservice/getdetailsforcreatepaymentinstrument";

/// `OnceCallback<void(PaymentsRpcResult, std::string context_token, LegalMessageLines)>`.
pub type GetDetailsForCreateBnplPaymentInstrumentCallback =
    Box<dyn FnOnce(PaymentsRpcResult, String, LegalMessageLines)>;

/// `GetDetailsForCreateBnplPaymentInstrumentRequest`.
///
/// The legal messages are formatted by `formatter`, which is the ICU message
/// formatter of the C++ code. It is taken as a trait.
pub struct GetDetailsForCreateBnplPaymentInstrumentRequest<F: MessageFormat> {
    request_details: GetDetailsForCreateBnplPaymentInstrumentRequestDetails,
    full_sync_enabled: bool,
    formatter: F,
    chrome_major_version: i32,
    context_token: String,
    legal_message: LegalMessageLines,
    callback: Option<GetDetailsForCreateBnplPaymentInstrumentCallback>,
}

impl<F: MessageFormat> GetDetailsForCreateBnplPaymentInstrumentRequest<F> {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        request_details: GetDetailsForCreateBnplPaymentInstrumentRequestDetails,
        full_sync_enabled: bool,
        formatter: F,
        chrome_major_version: i32,
        callback: GetDetailsForCreateBnplPaymentInstrumentCallback,
    ) -> Self {
        Self {
            request_details,
            full_sync_enabled,
            formatter,
            chrome_major_version,
            context_token: String::new(),
            legal_message: LegalMessageLines::new(),
            callback: Some(callback),
        }
    }
}

impl<F: MessageFormat> PaymentsRequest for GetDetailsForCreateBnplPaymentInstrumentRequest<F> {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        GET_DETAILS_FOR_CREATE_BNPL_PAYMENT_INSTRUMENT_REQUEST_PATH.to_owned()
    }

    /// `GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/json".to_owned()
    }

    /// `GetRequestContent`.
    fn get_request_content(&mut self) -> String {
        let mut request_dict = Dict::new();

        let mut context = Dict::new();
        context.insert(
            "language_code".to_owned(),
            Value::from(self.request_details.app_locale.tag_string()),
        );
        context.insert(
            "billable_service".to_owned(),
            Value::Int(UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );
        if self.request_details.billing_customer_number != 0 {
            context.insert(
                "customer_context".to_owned(),
                Value::Dict(build_customer_context_dictionary(
                    self.request_details.billing_customer_number,
                )),
            );
        }
        request_dict.insert("context".to_owned(), Value::Dict(context));

        let chrome_user_context = self.build_chrome_user_context_with_full_sync(
            &self.request_details.client_behavior_signals,
            self.full_sync_enabled,
        );
        request_dict.insert(
            "chrome_user_context".to_owned(),
            Value::Dict(chrome_user_context),
        );

        let mut buy_now_pay_later_info = Dict::new();
        buy_now_pay_later_info.insert(
            "issuer_id".to_owned(),
            Value::from(self.request_details.issuer_id.as_str()),
        );
        request_dict.insert(
            "buy_now_pay_later_info".to_owned(),
            Value::Dict(buy_now_pay_later_info),
        );

        Value::Dict(request_dict).to_json()
    }

    /// `ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        if let Some(context_token) = response.get("context_token").and_then(Value::as_str) {
            self.context_token = context_token.to_owned();
        }

        if let Some(legal_message_value) = response.get("legal_message").and_then(Value::as_dict) {
            LegalMessageLine::parse(
                &self.formatter,
                legal_message_value,
                &mut self.legal_message,
                true,
            );
        }
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        !self.context_token.is_empty() && !self.legal_message.is_empty()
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
        callback(
            result,
            std::mem::take(&mut self.context_token),
            std::mem::take(&mut self.legal_message),
        );
    }

    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s12::payments_request_details::get_known_language_tag;
    use components_autofill_s3::payments::client_behavior_constants::ClientBehaviorConstants;

    const APP_LOCALE: &str = "en-US";
    const ISSUER_ID: &str = "affirm";
    const BILLING_CUSTOMER_NUMBER: i64 = 111_222_333;

    /// A formatter for the tests. The templates in the tests have no
    /// placeholders, so the pattern is the text.
    struct IdentityFormat;

    impl MessageFormat for IdentityFormat {
        fn format_with_numbered_args(&self, pattern: &str, _args: &[&str]) -> String {
            pattern.to_owned()
        }
    }

    fn request_details() -> GetDetailsForCreateBnplPaymentInstrumentRequestDetails {
        GetDetailsForCreateBnplPaymentInstrumentRequestDetails {
            app_locale: get_known_language_tag(APP_LOCALE),
            client_behavior_signals: vec![ClientBehaviorConstants::ShowAccountEmailInLegalMessage],
            issuer_id: ISSUER_ID.to_owned(),
            billing_customer_number: BILLING_CUSTOMER_NUMBER,
        }
    }

    fn request() -> GetDetailsForCreateBnplPaymentInstrumentRequest<IdentityFormat> {
        GetDetailsForCreateBnplPaymentInstrumentRequest::new(
            request_details(),
            true,
            IdentityFormat,
            0,
            Box::new(|_, _, _| {}),
        )
    }

    /// A response with a `legal_message` that has one line with `key`.
    fn legal_message_response(key: &str) -> Dict {
        let mut line = Dict::new();
        line.insert("template".to_owned(), Value::from("Terms of Service"));
        let mut legal_message = Dict::new();
        legal_message.insert(key.to_owned(), Value::List(vec![Value::Dict(line)]));
        let mut response = Dict::new();
        response.insert("legal_message".to_owned(), Value::Dict(legal_message));
        response
    }

    #[test]
    fn get_request_content_contains_expected_data() {
        let mut request = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis/chromepaymentsservice/getdetailsforcreatepaymentinstrument"
        );
        let content = request.get_request_content();
        assert!(!content.is_empty());
        assert!(content.contains("language_code"));
        assert!(content.contains(APP_LOCALE));
        assert!(content.contains("billable_service"));
        assert!(content.contains(&UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER.to_string()));
        assert!(content.contains("customer_context"));
        assert!(content.contains("external_customer_id"));
        assert!(content.contains(&BILLING_CUSTOMER_NUMBER.to_string()));
        assert!(content.contains("chrome_user_context"));
        // ShowAccountEmailInLegalMessage has the numeric value 4.
        assert!(content.contains("\"client_behavior_signals\":[4]"));
        assert!(content.contains("issuer_id"));
    }

    #[test]
    fn parse_response_response_is_complete() {
        let mut request = request();
        let mut response = legal_message_response("line");
        response.insert("context_token".to_owned(), Value::from("some token"));
        request.parse_response(&response);
        assert_eq!(request.context_token, "some token");
        assert_eq!(request.legal_message.len(), 1);
        assert_eq!(request.legal_message[0].text(), "Terms of Service");
        assert!(request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_context_token() {
        let mut request = request();
        request.parse_response(&legal_message_response("line"));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn parse_response_invalid_legal_message() {
        let mut request = request();
        let mut response = legal_message_response("dummy");
        response.insert("context_token".to_owned(), Value::from("some token"));
        request.parse_response(&response);
        assert!(!request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_legal_message() {
        let mut request = request();
        let mut response = Dict::new();
        response.insert("context_token".to_owned(), Value::from("some token"));
        request.parse_response(&response);
        assert!(!request.is_response_complete());
    }
}
