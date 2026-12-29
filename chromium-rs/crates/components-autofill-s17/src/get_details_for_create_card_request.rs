// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/get_details_for_create_card_request.{h,cc}`.
//!
//! The C++ callback receives the context token as a `u16string`, the legal
//! message as an owned `DictValue` and the BIN ranges. This port has the same
//! four values. The chrome major version is given to the constructor, because
//! no crate has the build version.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, parse_supported_card_bin_ranges_string, PaymentsRequest,
};
use components_autofill_s12::payments_request_details::{LanguageTag, UploadCardSource};
use components_autofill_s3::payments::client_behavior_constants::ClientBehaviorConstants;

/// The URL path of the request.
const GET_DETAILS_FOR_CREATE_CARD_REQUEST_PATH: &str =
    "payments/apis/chromepaymentsservice/getdetailsforcreatepaymentinstrument";

/// `OnceCallback<void(PaymentsRpcResult, const std::u16string&,
/// std::unique_ptr<base::DictValue>, std::vector<std::pair<int, int>>)>`.
pub type GetDetailsCallback =
    Box<dyn FnOnce(PaymentsRpcResult, &[u16], Option<Dict>, Vec<(i32, i32)>)>;

/// `GetDetailsForCreateCardRequest`.
pub struct GetDetailsForCreateCardRequest {
    unique_country_code: String,
    client_behavior_signals: Vec<ClientBehaviorConstants>,
    app_locale: LanguageTag,
    callback: Option<GetDetailsCallback>,
    billable_service_number: i32,
    upload_card_source: UploadCardSource,
    billing_customer_number: i64,
    chrome_major_version: i32,
    context_token: Vec<u16>,
    legal_message: Option<Dict>,
    supported_card_bin_ranges: Vec<(i32, i32)>,
}

impl GetDetailsForCreateCardRequest {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        unique_country_code: &str,
        client_behavior_signals: &[ClientBehaviorConstants],
        app_locale: LanguageTag,
        callback: GetDetailsCallback,
        billable_service_number: i32,
        billing_customer_number: i64,
        upload_card_source: UploadCardSource,
        chrome_major_version: i32,
    ) -> Self {
        Self {
            unique_country_code: unique_country_code.to_owned(),
            client_behavior_signals: client_behavior_signals.to_vec(),
            app_locale,
            callback: Some(callback),
            billable_service_number,
            upload_card_source,
            billing_customer_number,
            chrome_major_version,
            context_token: Vec::new(),
            legal_message: None,
            supported_card_bin_ranges: Vec::new(),
        }
    }
}

impl PaymentsRequest for GetDetailsForCreateCardRequest {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        GET_DETAILS_FOR_CREATE_CARD_REQUEST_PATH.to_owned()
    }

    /// `GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/json".to_owned()
    }

    /// `GetRequestContent`.
    ///
    /// # Panics
    ///
    /// Panics if the upload card source is not `Unknown` or `UpstreamSaveAndFill`,
    /// which the C++ reaches with NOTREACHED: this request is only used for those
    /// two sources.
    fn get_request_content(&mut self) -> String {
        let mut request_dict = Dict::new();
        let mut context = Dict::new();
        context.insert(
            "language_code".to_owned(),
            Value::from(self.app_locale.tag_string()),
        );
        context.insert(
            "billable_service".to_owned(),
            Value::Int(self.billable_service_number),
        );
        if self.billing_customer_number != 0 {
            context.insert(
                "customer_context".to_owned(),
                Value::Dict(build_customer_context_dictionary(
                    self.billing_customer_number,
                )),
            );
        }
        request_dict.insert("context".to_owned(), Value::Dict(context));
        request_dict.insert(
            "chrome_user_context".to_owned(),
            Value::Dict(
                self.build_chrome_user_context_with_signals(&self.client_behavior_signals.clone()),
            ),
        );

        let mut card_info = Dict::new();
        card_info.insert(
            "unique_country_code".to_owned(),
            Value::from(self.unique_country_code.as_str()),
        );
        let source = match self.upload_card_source {
            UploadCardSource::Unknown => "UNKNOWN_UPLOAD_CARD_SOURCE",
            UploadCardSource::UpstreamSaveAndFill => "UPSTREAM_SAVE_AND_FILL",
            // This class has not been integrated with other Upstream flows yet.
            _ => unreachable!("GetDetailsForCreateCardRequest: unexpected upload card source"),
        };
        card_info.insert("upload_card_source".to_owned(), Value::from(source));
        request_dict.insert("card_info".to_owned(), Value::Dict(card_info));

        // `base::WriteJson(...).value_or("")`.
        Value::Dict(request_dict).to_json()
    }

    /// `ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        if let Some(context_token) = response.get("context_token").and_then(Value::as_str) {
            self.context_token = context_token.encode_utf16().collect();
        }
        if let Some(Value::Dict(legal_message)) = response.get("legal_message") {
            self.legal_message = Some(legal_message.clone());
        }
        if let Some(Value::Dict(card_details)) = response.get("card_details") {
            if let Some(ranges) = card_details
                .get("supported_card_bin_ranges_string")
                .and_then(Value::as_str)
            {
                self.supported_card_bin_ranges = parse_supported_card_bin_ranges_string(ranges);
            }
        }
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        !self.context_token.is_empty() && self.legal_message.is_some()
    }

    /// `RespondToDelegate`. The callback runs once.
    ///
    /// # Panics
    ///
    /// Panics if called a second time, since the C++ callback is moved out.
    fn respond_to_delegate(&mut self, result: PaymentsRpcResult) {
        let Some(callback) = self.callback.take() else {
            panic!("GetDetailsForCreateCardRequest::RespondToDelegate ran without a callback");
        };
        callback(
            result,
            &self.context_token,
            self.legal_message.take(),
            self.supported_card_bin_ranges.clone(),
        );
    }

    /// The chrome major version that the constructor was given.
    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s11::payments_request::ClientType;
    use components_autofill_s12::payments_request_details::get_known_language_tag;
    use std::cell::RefCell;
    use std::rc::Rc;

    const UNIQUE_COUNTRY_CODE: &str = "US";
    const BILLING_CUSTOMER_NUMBER: i64 = 111122223333;
    const UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER: i32 = 70073;
    const CHROME_MAJOR_VERSION: i32 = 140;

    fn create_request() -> GetDetailsForCreateCardRequest {
        GetDetailsForCreateCardRequest::new(
            UNIQUE_COUNTRY_CODE,
            &[ClientBehaviorConstants::OfferingToSaveCvc],
            get_known_language_tag("en"),
            Box::new(|_, _, _, _| {}),
            UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
            BILLING_CUSTOMER_NUMBER,
            UploadCardSource::UpstreamSaveAndFill,
            CHROME_MAJOR_VERSION,
        )
    }

    fn legal_message() -> Value {
        let mut legal = Dict::new();
        legal.insert(
            "terms_of_service".to_owned(),
            Value::from("Terms of Service"),
        );
        Value::Dict(legal)
    }

    fn card_details(ranges: &str) -> Value {
        let mut details = Dict::new();
        details.insert(
            "supported_card_bin_ranges_string".to_owned(),
            Value::from(ranges),
        );
        Value::Dict(details)
    }

    fn response(token: Option<&str>, legal: bool, ranges: bool) -> Dict {
        let mut response = Dict::new();
        if let Some(token) = token {
            response.insert("context_token".to_owned(), Value::from(token));
        }
        if legal {
            response.insert("legal_message".to_owned(), legal_message());
        }
        if ranges {
            response.insert(
                "card_details".to_owned(),
                card_details("1234,30000-55555,765"),
            );
        }
        response
    }

    #[test]
    fn get_request_content_contains_expected_data() {
        let mut request = create_request();
        let content = request.get_request_content();
        let parsed = Value::from_json(&content).expect("request content is JSON");

        let mut context = Dict::new();
        context.insert(
            "billable_service".to_owned(),
            Value::Int(UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );
        context.insert(
            "customer_context".to_owned(),
            Value::Dict(build_customer_context_dictionary(BILLING_CUSTOMER_NUMBER)),
        );
        context.insert("language_code".to_owned(), Value::from("en"));

        let mut chrome_user_context = Dict::new();
        chrome_user_context.insert(
            "client_behavior_signals".to_owned(),
            Value::List(vec![Value::Int(
                ClientBehaviorConstants::OfferingToSaveCvc as i32,
            )]),
        );
        chrome_user_context.insert("full_sync_enabled".to_owned(), Value::Bool(false));
        chrome_user_context.insert(
            "chrome_major_version".to_owned(),
            Value::Int(CHROME_MAJOR_VERSION),
        );
        chrome_user_context.insert(
            "client_type".to_owned(),
            Value::Int(ClientType::Linux as i32),
        );

        let mut card_info = Dict::new();
        card_info.insert("unique_country_code".to_owned(), Value::from("US"));
        card_info.insert(
            "upload_card_source".to_owned(),
            Value::from("UPSTREAM_SAVE_AND_FILL"),
        );

        let mut expected = Dict::new();
        expected.insert("context".to_owned(), Value::Dict(context));
        expected.insert(
            "chrome_user_context".to_owned(),
            Value::Dict(chrome_user_context),
        );
        expected.insert("card_info".to_owned(), Value::Dict(card_info));
        assert_eq!(parsed, Value::Dict(expected));
    }

    #[test]
    fn parse_response_response_is_complete() {
        let mut request = create_request();
        request.parse_response(&response(Some("some token"), true, true));
        assert_eq!(
            request.context_token,
            "some token".encode_utf16().collect::<Vec<u16>>()
        );
        assert!(request.legal_message.is_some());
        assert_eq!(request.supported_card_bin_ranges.len(), 3);
        assert!(request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_context_token() {
        let mut request = create_request();
        request.parse_response(&response(None, true, true));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_legal_message() {
        let mut request = create_request();
        request.parse_response(&response(Some("some token"), false, true));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_supported_card_bin_ranges() {
        let mut request = create_request();
        request.parse_response(&response(Some("some token"), true, false));
        assert!(request.is_response_complete());
    }

    #[test]
    fn respond_to_delegate_passes_token_and_legal_message() {
        let seen = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&seen);
        let mut request = GetDetailsForCreateCardRequest::new(
            UNIQUE_COUNTRY_CODE,
            &[],
            get_known_language_tag("en"),
            Box::new(move |result, token, legal, ranges| {
                *sink.borrow_mut() = Some((result, token.to_vec(), legal, ranges));
            }),
            UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
            0,
            UploadCardSource::Unknown,
            CHROME_MAJOR_VERSION,
        );
        request.parse_response(&response(Some("tok"), true, true));
        request.respond_to_delegate(PaymentsRpcResult::Success);
        let (result, token, legal, ranges) = seen.borrow_mut().take().expect("callback ran");
        assert_eq!(result, PaymentsRpcResult::Success);
        assert_eq!(token, "tok".encode_utf16().collect::<Vec<u16>>());
        assert!(legal.is_some());
        assert_eq!(ranges.len(), 3);
    }
}
