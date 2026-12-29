// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/get_bnpl_payment_instrument_for_fetching_vcn_request.h`
//! and `.cc`: the request that fetches the virtual card number of a
//! buy-now-pay-later payment instrument.

use chromium_base::escape::escape_url_encoded_data;
use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, build_risk_dictionary, PaymentsRequest,
    UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::{
    BnplFetchVcnResponseDetails, GetBnplPaymentInstrumentForFetchingVcnRequestDetails,
};

/// The URL path of the request.
const GET_BNPL_PAYMENT_INSTRUMENT_FOR_FETCHING_VCN_REQUEST_PATH: &str =
    "payments/apis-secure/chromepaymentsservice/getpaymentinstrument?s7e_suffix=chromewallet";

/// The body format. `%s` is the escaped JSON request.
fn request_format(json_request: &str) -> String {
    format!("requestContentType=application/json; charset=utf-8&request={json_request}")
}

/// `OnceCallback<void(PaymentsRpcResult, const BnplFetchVcnResponseDetails&)>`.
pub type GetBnplVcnCallback = Box<dyn FnOnce(PaymentsRpcResult, &BnplFetchVcnResponseDetails)>;

/// `GetBnplPaymentInstrumentForFetchingVcnRequest`.
pub struct GetBnplPaymentInstrumentForFetchingVcnRequest {
    request_details: GetBnplPaymentInstrumentForFetchingVcnRequestDetails,
    full_sync_enabled: bool,
    chrome_major_version: i32,
    callback: Option<GetBnplVcnCallback>,
    response_details: BnplFetchVcnResponseDetails,
}

impl GetBnplPaymentInstrumentForFetchingVcnRequest {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        request_details: GetBnplPaymentInstrumentForFetchingVcnRequestDetails,
        full_sync_enabled: bool,
        chrome_major_version: i32,
        callback: GetBnplVcnCallback,
    ) -> Self {
        Self {
            request_details,
            full_sync_enabled,
            chrome_major_version,
            callback: Some(callback),
            response_details: BnplFetchVcnResponseDetails::default(),
        }
    }

    /// The response that `ParseResponse` has read so far.
    pub fn response_details(&self) -> &BnplFetchVcnResponseDetails {
        &self.response_details
    }
}

impl PaymentsRequest for GetBnplPaymentInstrumentForFetchingVcnRequest {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        GET_BNPL_PAYMENT_INSTRUMENT_FOR_FETCHING_VCN_REQUEST_PATH.to_owned()
    }

    /// `GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/x-www-form-urlencoded".to_owned()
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

        let mut retrieve_info = Dict::new();
        retrieve_info.insert(
            "get_payment_instrument_context_token".to_owned(),
            Value::from(self.request_details.context_token.as_str()),
        );
        retrieve_info.insert(
            "redirect_response_url".to_owned(),
            Value::from(
                String::from_utf8_lossy(self.request_details.redirect_url.spec()).into_owned(),
            ),
        );
        retrieve_info.insert(
            "issuer_id".to_owned(),
            Value::from(self.request_details.issuer_id.as_str()),
        );
        let mut buy_now_pay_later_info = Dict::new();
        buy_now_pay_later_info.insert(
            "retrieve_buy_now_pay_later_vcn_request_info".to_owned(),
            Value::Dict(retrieve_info),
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

        let json_request = Value::Dict(request_dict).to_json();
        request_format(&escape_url_encoded_data(json_request.as_bytes(), true))
    }

    /// `ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        let Some(bnpl_value) = response
            .get("buy_now_pay_later_info")
            .and_then(Value::as_dict)
        else {
            return;
        };
        let Some(vcn_response_value) = bnpl_value
            .get("get_vcn_response_info")
            .and_then(Value::as_dict)
        else {
            return;
        };
        let Some(card) = vcn_response_value
            .get("virtual_card_info")
            .and_then(Value::as_dict)
        else {
            return;
        };

        let text = |key: &str| {
            card.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        self.response_details.pan = text("pan");
        self.response_details.cvv = text("cvv");
        if let Some(expiration) = card.get("expiration").and_then(Value::as_dict) {
            if let Some(month) = expiration.get("month").and_then(Value::as_int) {
                self.response_details.expiration_month = month.to_string();
            }
            if let Some(year) = expiration.get("year").and_then(Value::as_int) {
                self.response_details.expiration_year = year.to_string();
            }
        }
        self.response_details.cardholder_name = text("cardholder_name");
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        let details = &self.response_details;
        !details.pan.is_empty()
            && !details.cvv.is_empty()
            && !details.expiration_month.is_empty()
            && !details.expiration_year.is_empty()
            && !details.cardholder_name.is_empty()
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
    use url_parse_s1::gurl;

    fn request_details() -> GetBnplPaymentInstrumentForFetchingVcnRequestDetails {
        GetBnplPaymentInstrumentForFetchingVcnRequestDetails {
            billing_customer_number: 1234,
            instrument_id: "INSTRUMENT_ID".to_owned(),
            risk_data: "RISK_DATA".to_owned(),
            context_token: "CONTEXT_TOKEN".to_owned(),
            redirect_url: gurl("http://redirect-url.test/"),
            issuer_id: "ISSUER_ID".to_owned(),
        }
    }

    fn request() -> GetBnplPaymentInstrumentForFetchingVcnRequest {
        GetBnplPaymentInstrumentForFetchingVcnRequest::new(
            request_details(),
            true,
            0,
            Box::new(|_, _| {}),
        )
    }

    fn full_response() -> Dict {
        let mut expiration = Dict::new();
        expiration.insert("month".to_owned(), Value::Int(1));
        expiration.insert("year".to_owned(), Value::Int(2025));
        let mut card = Dict::new();
        card.insert("pan".to_owned(), Value::from("1234"));
        card.insert("cvv".to_owned(), Value::from("123"));
        card.insert("cardholder_name".to_owned(), Value::from("Akagi Shigeru"));
        card.insert("expiration".to_owned(), Value::Dict(expiration));
        let mut vcn = Dict::new();
        vcn.insert("virtual_card_info".to_owned(), Value::Dict(card));
        let mut bnpl = Dict::new();
        bnpl.insert("get_vcn_response_info".to_owned(), Value::Dict(vcn));
        let mut response = Dict::new();
        response.insert("buy_now_pay_later_info".to_owned(), Value::Dict(bnpl));
        response
    }

    /// Returns `full_response` with the field at `key` removed from the card.
    fn response_without(key: &str) -> Dict {
        let mut response = full_response();
        let card = response
            .get_mut("buy_now_pay_later_info")
            .and_then(Value::as_dict_mut)
            .and_then(|bnpl| bnpl.get_mut("get_vcn_response_info"))
            .and_then(Value::as_dict_mut)
            .and_then(|vcn| vcn.get_mut("virtual_card_info"))
            .and_then(Value::as_dict_mut)
            .expect("the full response has a card");
        card.remove(key);
        response
    }

    #[test]
    fn get_request_url_path() {
        let mut request = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis-secure/chromepaymentsservice/getpaymentinstrument?s7e_suffix=chromewallet"
        );
    }

    #[test]
    fn get_request_content_type() {
        let mut request = request();
        assert_eq!(
            request.get_request_content_type(),
            "application/x-www-form-urlencoded"
        );
    }

    #[test]
    fn get_request_content() {
        let mut request = request();
        let mut expected = Dict::new();
        let mut context = Dict::new();
        context.insert(
            "billable_service".to_owned(),
            Value::Int(UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );
        context.insert(
            "customer_context".to_owned(),
            Value::Dict(build_customer_context_dictionary(1234)),
        );
        let mut retrieve_info = Dict::new();
        retrieve_info.insert(
            "get_payment_instrument_context_token".to_owned(),
            Value::from("CONTEXT_TOKEN"),
        );
        retrieve_info.insert(
            "redirect_response_url".to_owned(),
            Value::from("http://redirect-url.test/"),
        );
        retrieve_info.insert("issuer_id".to_owned(), Value::from("ISSUER_ID"));
        let mut bnpl = Dict::new();
        bnpl.insert(
            "retrieve_buy_now_pay_later_vcn_request_info".to_owned(),
            Value::Dict(retrieve_info),
        );
        expected.insert("context".to_owned(), Value::Dict(context));
        expected.insert(
            "chrome_user_context".to_owned(),
            Value::Dict(request.build_chrome_user_context_with_full_sync(&[], true)),
        );
        expected.insert("instrument_id".to_owned(), Value::from("INSTRUMENT_ID"));
        expected.insert(
            "risk_data_encoded".to_owned(),
            Value::Dict(build_risk_dictionary("RISK_DATA")),
        );
        expected.insert("buy_now_pay_later_info".to_owned(), Value::Dict(bnpl));
        let expected_json = Value::Dict(expected).to_json();

        assert_eq!(
            request.get_request_content(),
            format!(
                "requestContentType=application/json; charset=utf-8&request={}",
                escape_url_encoded_data(expected_json.as_bytes(), true)
            )
        );
    }

    #[test]
    fn respond_to_delegate() {
        use std::cell::RefCell;
        use std::rc::Rc;

        // (result, pan, cvv, cardholder name, month, year) of the callback.
        type Seen = (PaymentsRpcResult, String, String, String, String, String);
        let seen: Rc<RefCell<Option<Seen>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&seen);
        let mut request = GetBnplPaymentInstrumentForFetchingVcnRequest::new(
            request_details(),
            true,
            0,
            Box::new(move |result, details| {
                *sink.borrow_mut() = Some((
                    result,
                    details.pan.clone(),
                    details.cvv.clone(),
                    details.cardholder_name.clone(),
                    details.expiration_month.clone(),
                    details.expiration_year.clone(),
                ));
            }),
        );
        request.parse_response(&full_response());
        request.respond_to_delegate(PaymentsRpcResult::Success);

        let Some((result, pan, cvv, cardholder_name, month, year)) = seen.borrow_mut().take()
        else {
            panic!("the callback did not run");
        };
        assert_eq!(result, PaymentsRpcResult::Success);
        assert_eq!(pan, "1234");
        assert_eq!(cvv, "123");
        assert_eq!(cardholder_name, "Akagi Shigeru");
        assert_eq!(month, "1");
        assert_eq!(year, "2025");
    }

    #[test]
    fn is_response_complete_parse_response_not_called() {
        let mut request = request();
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called() {
        let mut request = request();
        request.parse_response(&full_response());
        assert!(request.is_response_complete());
    }

    /// Removes the expiration field `key` and parses the response.
    fn parse_without_expiration(key: &str) -> GetBnplPaymentInstrumentForFetchingVcnRequest {
        let mut request = request();
        let mut response = full_response();
        let expiration = response
            .get_mut("buy_now_pay_later_info")
            .and_then(Value::as_dict_mut)
            .and_then(|bnpl| bnpl.get_mut("get_vcn_response_info"))
            .and_then(Value::as_dict_mut)
            .and_then(|vcn| vcn.get_mut("virtual_card_info"))
            .and_then(Value::as_dict_mut)
            .and_then(|card| card.get_mut("expiration"))
            .and_then(Value::as_dict_mut)
            .expect("the expiration is present");
        expiration.remove(key);
        request.parse_response(&response);
        request
    }

    #[test]
    fn is_response_complete_parse_response_called_empty_pan() {
        let mut request = request();
        request.parse_response(&response_without("pan"));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_empty_cvv() {
        let mut request = request();
        request.parse_response(&response_without("cvv"));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_empty_cardholder_name() {
        let mut request = request();
        request.parse_response(&response_without("cardholder_name"));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_empty_expiration_month() {
        let mut request = parse_without_expiration("month");
        assert!(!request.is_response_complete());
    }

    #[test]
    fn is_response_complete_parse_response_called_empty_expiration_year() {
        let mut request = parse_without_expiration("year");
        assert!(!request.is_response_complete());
    }
}
