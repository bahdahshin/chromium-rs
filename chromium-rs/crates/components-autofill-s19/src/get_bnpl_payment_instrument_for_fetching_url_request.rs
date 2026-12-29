// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/get_bnpl_payment_instrument_for_fetching_url_request.h`
//! and `.cc`: the request that fetches the URL of a buy-now-pay-later payment
//! instrument, where the user is redirected.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, build_risk_dictionary, PaymentsRequest,
    UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::{
    BnplFetchUrlResponseDetails, GetBnplPaymentInstrumentForFetchingUrlRequestDetails,
};
use url_parse_s1::gurl;

/// The URL path of the request.
const GET_BNPL_PAYMENT_INSTRUMENT_FOR_FETCHING_URL_REQUEST_PATH: &str =
    "payments/apis-secure/chromepaymentsservice/getpaymentinstrument";

/// `OnceCallback<void(PaymentsRpcResult, const BnplFetchUrlResponseDetails&)>`.
pub type GetBnplPaymentInstrumentForFetchingUrlCallback =
    Box<dyn FnOnce(PaymentsRpcResult, &BnplFetchUrlResponseDetails)>;

/// `GetBnplPaymentInstrumentForFetchingUrlRequest`.
pub struct GetBnplPaymentInstrumentForFetchingUrlRequest {
    request_details: GetBnplPaymentInstrumentForFetchingUrlRequestDetails,
    full_sync_enabled: bool,
    chrome_major_version: i32,
    callback: Option<GetBnplPaymentInstrumentForFetchingUrlCallback>,
    response_details: BnplFetchUrlResponseDetails,
}

impl GetBnplPaymentInstrumentForFetchingUrlRequest {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        request_details: GetBnplPaymentInstrumentForFetchingUrlRequestDetails,
        full_sync_enabled: bool,
        chrome_major_version: i32,
        callback: GetBnplPaymentInstrumentForFetchingUrlCallback,
    ) -> Self {
        Self {
            request_details,
            full_sync_enabled,
            chrome_major_version,
            callback: Some(callback),
            response_details: BnplFetchUrlResponseDetails::default(),
        }
    }

    /// The response that `ParseResponse` has read so far.
    pub fn response_details(&self) -> &BnplFetchUrlResponseDetails {
        &self.response_details
    }
}

impl PaymentsRequest for GetBnplPaymentInstrumentForFetchingUrlRequest {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        GET_BNPL_PAYMENT_INSTRUMENT_FOR_FETCHING_URL_REQUEST_PATH.to_owned()
    }

    /// `GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/json".to_owned()
    }

    /// `GetRequestContent`.
    fn get_request_content(&mut self) -> String {
        let mut context = Dict::new();
        context.insert(
            "billable_service".to_owned(),
            Value::Int(UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );
        context.insert(
            "customer_context".to_owned(),
            Value::Dict(build_customer_context_dictionary(
                self.request_details.billing_customer_number,
            )),
        );

        let mut cart_total_amount = Dict::new();
        cart_total_amount.insert(
            "amount_in_micros".to_owned(),
            Value::from(self.request_details.total_amount.to_string()),
        );
        cart_total_amount.insert(
            "currency".to_owned(),
            Value::from(self.request_details.currency.as_str()),
        );

        let mut initiate_request_info = Dict::new();
        initiate_request_info.insert(
            "merchant_domain".to_owned(),
            Value::from(
                String::from_utf8_lossy(self.request_details.merchant_domain.spec()).into_owned(),
            ),
        );
        initiate_request_info.insert(
            "cart_total_amount".to_owned(),
            Value::Dict(cart_total_amount),
        );

        let mut buy_now_pay_later_info = Dict::new();
        buy_now_pay_later_info.insert(
            "initiate_buy_now_pay_later_request_info".to_owned(),
            Value::Dict(initiate_request_info),
        );

        let mut request_dict = Dict::new();
        request_dict.insert("context".to_owned(), Value::Dict(context));
        request_dict.insert(
            "chrome_user_context".to_owned(),
            Value::Dict(self.build_chrome_user_context_with_full_sync(&[], self.full_sync_enabled)),
        );
        request_dict.insert(
            "instrument_id".to_owned(),
            Value::from(self.request_details.instrument_id.as_str()),
        );
        request_dict.insert(
            "risk_data_encoded".to_owned(),
            Value::Dict(build_risk_dictionary(&self.request_details.risk_data)),
        );
        request_dict.insert(
            "buy_now_pay_later_info".to_owned(),
            Value::Dict(buy_now_pay_later_info),
        );

        Value::Dict(request_dict).to_json()
    }

    /// `ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        let Some(bnpl_info) = response
            .get("buy_now_pay_later_info")
            .and_then(Value::as_dict)
        else {
            return;
        };
        let Some(url_response_info) = bnpl_info
            .get("get_redirect_url_response_info")
            .and_then(Value::as_dict)
        else {
            return;
        };

        let text = |key: &str| {
            url_response_info
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
        };
        self.response_details.redirect_url = gurl(text("redirect_url"));
        self.response_details.success_url_prefix = gurl(text("base_success_return_url"));
        self.response_details.failure_url_prefix = gurl(text("base_failure_return_url"));
        self.response_details.context_token =
            text("get_payment_instrument_context_token").to_owned();
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        let details = &self.response_details;
        details.redirect_url.is_valid()
            && details.redirect_url.scheme_is_http_or_https()
            && details.success_url_prefix.is_valid()
            && details.failure_url_prefix.is_valid()
            && !details.context_token.is_empty()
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
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use components_autofill_s11::payments_request::get_chrome_user_context_client_type;

    /// The `chrome_major_version` that the tests pass to the request.
    const CHROME_MAJOR_VERSION: i32 = 0;

    fn request_details() -> GetBnplPaymentInstrumentForFetchingUrlRequestDetails {
        GetBnplPaymentInstrumentForFetchingUrlRequestDetails {
            billing_customer_number: 1234,
            instrument_id: "INSTRUMENT_ID".to_owned(),
            risk_data: "RISK_DATA".to_owned(),
            merchant_domain: gurl("http://merchant-domain.test/"),
            total_amount: 1_000_000_000,
            currency: "CAD".to_owned(),
        }
    }

    /// The result and the details that the callback received.
    type Received = Rc<RefCell<Option<(PaymentsRpcResult, BnplFetchUrlResponseDetails)>>>;

    fn request() -> (GetBnplPaymentInstrumentForFetchingUrlRequest, Received) {
        let received: Received = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&received);
        let request = GetBnplPaymentInstrumentForFetchingUrlRequest::new(
            request_details(),
            true,
            CHROME_MAJOR_VERSION,
            Box::new(move |result, details| {
                *sink.borrow_mut() = Some((result, details.clone()));
            }),
        );
        (request, received)
    }

    /// The `get_redirect_url_response_info` dictionary of a full response.
    fn full_info() -> Dict {
        let mut info = Dict::new();
        info.insert(
            "redirect_url".to_owned(),
            Value::from("http://redirect-url.test/"),
        );
        info.insert(
            "base_success_return_url".to_owned(),
            Value::from("http://success-url.test/"),
        );
        info.insert(
            "base_failure_return_url".to_owned(),
            Value::from("http://failure-url.test/"),
        );
        info.insert(
            "get_payment_instrument_context_token".to_owned(),
            Value::from("sometestcontexttoken"),
        );
        info
    }

    /// A response with `info` as its `get_redirect_url_response_info`.
    fn response_with_info(info: Dict) -> Dict {
        let mut bnpl_info = Dict::new();
        bnpl_info.insert(
            "get_redirect_url_response_info".to_owned(),
            Value::Dict(info),
        );
        let mut response = Dict::new();
        response.insert("buy_now_pay_later_info".to_owned(), Value::Dict(bnpl_info));
        response
    }

    fn full_response() -> Dict {
        response_with_info(full_info())
    }

    /// `ParseResponse` with the full response, minus `key`.
    fn parse_without(request: &mut GetBnplPaymentInstrumentForFetchingUrlRequest, key: &str) {
        let mut info = full_info();
        info.remove(key);
        request.parse_response(&response_with_info(info));
    }

    /// `ParseResponse` with the full response, but with `key` set to `value`.
    fn parse_with(
        request: &mut GetBnplPaymentInstrumentForFetchingUrlRequest,
        key: &str,
        value: &str,
    ) {
        let mut info = full_info();
        info.insert(key.to_owned(), Value::from(value));
        request.parse_response(&response_with_info(info));
    }

    #[test]
    fn get_request_url_path() {
        let (mut request, _) = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis-secure/chromepaymentsservice/getpaymentinstrument"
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
        let details = request_details();

        let mut context = Dict::new();
        context.insert(
            "billable_service".to_owned(),
            Value::Int(UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );
        context.insert(
            "customer_context".to_owned(),
            Value::Dict(build_customer_context_dictionary(
                details.billing_customer_number,
            )),
        );

        let mut chrome_user_context = Dict::new();
        chrome_user_context.insert("full_sync_enabled".to_owned(), Value::Bool(true));
        chrome_user_context.insert(
            "chrome_major_version".to_owned(),
            Value::Int(CHROME_MAJOR_VERSION),
        );
        chrome_user_context.insert(
            "client_type".to_owned(),
            Value::Int(get_chrome_user_context_client_type() as i32),
        );

        let mut cart_total_amount = Dict::new();
        cart_total_amount.insert(
            "amount_in_micros".to_owned(),
            Value::from(details.total_amount.to_string()),
        );
        cart_total_amount.insert(
            "currency".to_owned(),
            Value::from(details.currency.as_str()),
        );

        let mut initiate_info = Dict::new();
        initiate_info.insert(
            "merchant_domain".to_owned(),
            Value::from("http://merchant-domain.test/"),
        );
        initiate_info.insert(
            "cart_total_amount".to_owned(),
            Value::Dict(cart_total_amount),
        );
        let mut buy_now_pay_later_info = Dict::new();
        buy_now_pay_later_info.insert(
            "initiate_buy_now_pay_later_request_info".to_owned(),
            Value::Dict(initiate_info),
        );

        let mut expected = Dict::new();
        expected.insert("context".to_owned(), Value::Dict(context));
        expected.insert(
            "chrome_user_context".to_owned(),
            Value::Dict(chrome_user_context),
        );
        expected.insert(
            "instrument_id".to_owned(),
            Value::from(details.instrument_id.as_str()),
        );
        expected.insert(
            "risk_data_encoded".to_owned(),
            Value::Dict(build_risk_dictionary(&details.risk_data)),
        );
        expected.insert(
            "buy_now_pay_later_info".to_owned(),
            Value::Dict(buy_now_pay_later_info),
        );

        assert_eq!(
            request.get_request_content(),
            Value::Dict(expected).to_json()
        );
    }

    #[test]
    fn is_response_complete_parse_response_not_called() {
        let (mut request, _) = request();
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called() {
        let (mut request, _) = request();
        request.parse_response(&full_response());
        assert!(request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_no_redirect_url() {
        let (mut request, _) = request();
        parse_without(&mut request, "redirect_url");
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_invalid_redirect_url() {
        let (mut request, _) = request();
        parse_with(&mut request, "redirect_url", "invalidredirecturl!!$$");
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_no_success_url_prefix() {
        let (mut request, _) = request();
        parse_without(&mut request, "base_success_return_url");
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_invalid_success_url_prefix() {
        let (mut request, _) = request();
        parse_with(
            &mut request,
            "base_success_return_url",
            "invalidsuccessurl!!$$",
        );
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_no_failure_url_prefix() {
        let (mut request, _) = request();
        parse_without(&mut request, "base_failure_return_url");
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_invalid_failure_url_prefix() {
        let (mut request, _) = request();
        parse_with(
            &mut request,
            "base_failure_return_url",
            "invalidfailureurl!!$$",
        );
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_no_context_token() {
        let (mut request, _) = request();
        parse_without(&mut request, "get_payment_instrument_context_token");
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_non_http_redirect_url() {
        let (mut request, _) = request();
        parse_with(&mut request, "redirect_url", "chrome://version/");
        assert!(!request.is_response_complete());
    }

    #[test]
    fn respond_to_delegate() {
        let (mut request, received) = request();
        let mut info = Dict::new();
        info.insert(
            "redirect_url".to_owned(),
            Value::from("http://redirect-url.test/"),
        );
        info.insert(
            "base_success_return_url".to_owned(),
            Value::from("http://success-url.test/"),
        );
        info.insert(
            "base_failure_return_url".to_owned(),
            Value::from("http://failure-url.test/"),
        );
        info.insert(
            "get_payment_instrument_context_token".to_owned(),
            Value::from("CONTEXT_TOKEN"),
        );
        request.parse_response(&response_with_info(info));
        request.respond_to_delegate(PaymentsRpcResult::Success);

        let received = received.borrow();
        let (result, details) = received.as_ref().expect("the callback ran");
        assert_eq!(*result, PaymentsRpcResult::Success);
        assert_eq!(details.redirect_url, gurl("http://redirect-url.test/"));
        assert_eq!(details.success_url_prefix, gurl("http://success-url.test/"));
        assert_eq!(details.failure_url_prefix, gurl("http://failure-url.test/"));
        assert_eq!(details.context_token, "CONTEXT_TOKEN");
    }
}
