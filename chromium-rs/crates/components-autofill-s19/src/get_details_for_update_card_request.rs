// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/get_details_for_update_card_request.h`
//! and `.cc`: the preflight request for updating a credit card, which returns
//! a context token.

use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, PaymentsRequest,
    UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::GetDetailsForUpdateCardRequestDetails;
use components_autofill_s7::payments_request_constants::UPLOAD_CARD_REQUEST_TIMEOUT;

/// The URL path of the request. It is the same path as the BNPL update details
/// request.
const GET_DETAILS_FOR_UPDATE_CARD_REQUEST_PATH: &str =
    "payments/apis/chromepaymentsservice/getdetailsforupdatepaymentinstrument";

/// `OnceCallback<void(PaymentsRpcResult, const std::string&)>`.
pub type GetDetailsForUpdateCardCallback = Box<dyn FnOnce(PaymentsRpcResult, &str)>;

/// `GetDetailsForUpdateCardRequest`.
pub struct GetDetailsForUpdateCardRequest {
    request_details: GetDetailsForUpdateCardRequestDetails,
    chrome_major_version: i32,
    context_token: String,
    callback: Option<GetDetailsForUpdateCardCallback>,
}

impl GetDetailsForUpdateCardRequest {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    ///
    /// # Panics
    ///
    /// Never, for this request: it has a histogram name, which the base
    /// constructor requires when there is a timeout.
    pub fn new(
        request_details: GetDetailsForUpdateCardRequestDetails,
        chrome_major_version: i32,
        callback: GetDetailsForUpdateCardCallback,
    ) -> Self {
        let request = Self {
            request_details,
            chrome_major_version,
            context_token: String::new(),
            callback: Some(callback),
        };
        components_autofill_s11::payments_request::check_timeout_has_histogram_name(&request);
        request
    }
}

impl PaymentsRequest for GetDetailsForUpdateCardRequest {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        GET_DETAILS_FOR_UPDATE_CARD_REQUEST_PATH.to_owned()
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

        request_dict.insert(
            "chrome_user_context".to_owned(),
            Value::Dict(self.build_chrome_user_context()),
        );
        request_dict.insert(
            "instrument_id".to_owned(),
            Value::from(self.request_details.instrument_id.to_string()),
        );
        // An empty card_info dictionary indicates a credit card update
        // preflight.
        request_dict.insert("card_info".to_owned(), Value::Dict(Dict::new()));

        Value::Dict(request_dict).to_json()
    }

    /// `ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        if let Some(context_token) = response.get("context_token").and_then(Value::as_str) {
            self.context_token = context_token.to_owned();
        }
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        !self.context_token.is_empty()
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
        callback(result, &self.context_token);
    }

    /// `GetHistogramName`.
    fn get_histogram_name(&self) -> String {
        "GetDetailsForUpdateCardRequest".to_owned()
    }

    /// `GetTimeout`.
    fn get_timeout(&self) -> Option<TimeDelta> {
        Some(UPLOAD_CARD_REQUEST_TIMEOUT)
    }

    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s12::payments_request_details::get_known_language_tag;
    use std::cell::RefCell;
    use std::rc::Rc;

    const TEST_BILLING_CUSTOMER_NUMBER: i64 = 1_234_567_890;
    const TEST_INSTRUMENT_ID: i64 = 987_654_321;
    const TEST_APP_LOCALE: &str = "en-US";
    const TEST_CONTEXT_TOKEN: &str = "test_context_token_12345";

    /// The result and the context token that the callback received.
    type Received = Rc<RefCell<Option<(PaymentsRpcResult, String)>>>;

    fn request_details() -> GetDetailsForUpdateCardRequestDetails {
        GetDetailsForUpdateCardRequestDetails {
            app_locale: get_known_language_tag(TEST_APP_LOCALE),
            billing_customer_number: TEST_BILLING_CUSTOMER_NUMBER,
            instrument_id: TEST_INSTRUMENT_ID,
        }
    }

    fn request() -> (GetDetailsForUpdateCardRequest, Received) {
        let received: Received = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&received);
        let request = GetDetailsForUpdateCardRequest::new(
            request_details(),
            0,
            Box::new(move |result, token| {
                *sink.borrow_mut() = Some((result, token.to_owned()));
            }),
        );
        (request, received)
    }

    fn response_with_token(token: &str) -> Dict {
        let mut response = Dict::new();
        response.insert("context_token".to_owned(), Value::from(token));
        response
    }

    #[test]
    fn get_request_url_path() {
        let (mut request, _) = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis/chromepaymentsservice/getdetailsforupdatepaymentinstrument"
        );
    }

    #[test]
    fn get_request_content_type() {
        let (mut request, _) = request();
        assert_eq!(request.get_request_content_type(), "application/json");
    }

    #[test]
    fn get_request_content() {
        let (mut request, _) = request();
        let content = request.get_request_content();
        let request_dict = Value::from_json(&content)
            .and_then(|value| value.as_dict().cloned())
            .expect("the request is a JSON dictionary");

        // Verify context.
        let context = request_dict
            .get("context")
            .and_then(Value::as_dict)
            .expect("context");
        assert_eq!(
            context.get("language_code").and_then(Value::as_str),
            Some(TEST_APP_LOCALE)
        );
        assert_eq!(
            context.get("billable_service").and_then(Value::as_int),
            Some(UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER)
        );
        let customer_context = context
            .get("customer_context")
            .and_then(Value::as_dict)
            .expect("customer_context");
        assert_eq!(
            customer_context
                .get("external_customer_id")
                .and_then(Value::as_str),
            Some(TEST_BILLING_CUSTOMER_NUMBER.to_string().as_str())
        );

        // Verify chrome_user_context is present.
        assert!(request_dict
            .get("chrome_user_context")
            .and_then(Value::as_dict)
            .is_some());

        // Verify instrument_id.
        assert_eq!(
            request_dict.get("instrument_id").and_then(Value::as_str),
            Some(TEST_INSTRUMENT_ID.to_string().as_str())
        );

        // Verify card_info is present and is an empty dictionary.
        let card_info = request_dict
            .get("card_info")
            .and_then(Value::as_dict)
            .expect("card_info");
        assert!(card_info.is_empty());
    }

    #[test]
    fn parse_response_success_with_context_token() {
        let (mut request, _) = request();
        request.parse_response(&response_with_token(TEST_CONTEXT_TOKEN));
        assert!(request.is_response_complete());
        assert_eq!(request.context_token, TEST_CONTEXT_TOKEN);
    }

    #[test]
    fn parse_response_missing_context_token_incomplete() {
        let (mut request, _) = request();
        request.parse_response(&Dict::new());
        assert!(!request.is_response_complete());
    }

    #[test]
    fn parse_response_empty_context_token_incomplete() {
        let (mut request, _) = request();
        request.parse_response(&response_with_token(""));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn respond_to_delegate() {
        let (mut request, received) = request();
        request.parse_response(&response_with_token(TEST_CONTEXT_TOKEN));
        request.respond_to_delegate(PaymentsRpcResult::Success);
        assert_eq!(
            *received.borrow(),
            Some((PaymentsRpcResult::Success, TEST_CONTEXT_TOKEN.to_owned()))
        );
    }

    #[test]
    fn has_timeout() {
        let (request, _) = request();
        assert_eq!(
            request.get_histogram_name(),
            "GetDetailsForUpdateCardRequest"
        );
        assert_eq!(request.get_timeout(), Some(UPLOAD_CARD_REQUEST_TIMEOUT));
    }
}
