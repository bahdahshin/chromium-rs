// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/update_card_request.h`
//! and `.cc`: the request that updates a credit card. The CVC is sent as a
//! form parameter, not in the JSON body.

use chromium_base::escape::escape_url_encoded_data;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, build_risk_dictionary, PaymentsRequest,
    UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::UpdateCardRequestDetails;
use components_autofill_s7::payments_request_constants::UPLOAD_CARD_REQUEST_TIMEOUT;

/// The URL path of the request.
const UPDATE_CARD_REQUEST_PATH: &str =
    "payments/apis-secure/chromepaymentsservice/updatepaymentinstrument?s7e_suffix=chromewallet";

/// `OnceCallback<void(PaymentsRpcResult)>`.
pub type UpdateCardCallback = Box<dyn FnOnce(PaymentsRpcResult)>;

/// `UpdateCardRequest`.
pub struct UpdateCardRequest {
    request_details: UpdateCardRequestDetails,
    chrome_major_version: i32,
    has_card_info: bool,
    callback: Option<UpdateCardCallback>,
}

impl UpdateCardRequest {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    ///
    /// # Panics
    ///
    /// Never, for this request: it has a histogram name, which the base
    /// constructor requires when there is a timeout.
    pub fn new(
        request_details: UpdateCardRequestDetails,
        chrome_major_version: i32,
        callback: UpdateCardCallback,
    ) -> Self {
        let request = Self {
            request_details,
            chrome_major_version,
            has_card_info: false,
            callback: Some(callback),
        };
        components_autofill_s11::payments_request::check_timeout_has_histogram_name(&request);
        request
    }
}

impl PaymentsRequest for UpdateCardRequest {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        UPDATE_CARD_REQUEST_PATH.to_owned()
    }

    /// `GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/x-www-form-urlencoded".to_owned()
    }

    /// `GetRequestContent`. The JSON body and the CVC are escaped as form
    /// values. `base::UTF16ToASCII` keeps the low byte of each code unit in a
    /// release build, which this port does too.
    fn get_request_content(&mut self) -> String {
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

        let mut request_dict = Dict::new();
        request_dict.insert("context".to_owned(), Value::Dict(context));
        request_dict.insert(
            "chrome_user_context".to_owned(),
            Value::Dict(self.build_chrome_user_context()),
        );
        request_dict.insert(
            "instrument_id".to_owned(),
            Value::from(self.request_details.instrument_id.to_string()),
        );
        request_dict.insert(
            "risk_data_encoded".to_owned(),
            Value::Dict(build_risk_dictionary(&self.request_details.risk_data)),
        );
        request_dict.insert(
            "context_token".to_owned(),
            Value::from(self.request_details.context_token.as_str()),
        );

        let mut card_info = Dict::new();
        card_info.insert(
            "cardholder_name".to_owned(),
            Value::from(String::from_utf16_lossy(
                &self.request_details.cardholder_name,
            )),
        );
        card_info.insert(
            "encrypted_cvc".to_owned(),
            Value::from("__param:s7e_13_cvc"),
        );
        request_dict.insert("card_info".to_owned(), Value::Dict(card_info));

        let json_request = Value::Dict(request_dict).to_json();
        let cvc: Vec<u8> = self
            .request_details
            .cvc
            .iter()
            .map(|&unit| unit as u8)
            .collect();
        format!(
            "requestContentType=application/json; charset=utf-8&request={}&s7e_13_cvc={}",
            escape_url_encoded_data(json_request.as_bytes(), true),
            escape_url_encoded_data(&cvc, true),
        )
    }

    /// `ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        self.has_card_info = response.get("card_info").and_then(Value::as_dict).is_some();
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        self.has_card_info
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

    /// `GetHistogramName`.
    fn get_histogram_name(&self) -> String {
        "UpdateCardRequest".to_owned()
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
    use std::cell::Cell;
    use std::rc::Rc;

    const TEST_BILLING_CUSTOMER_NUMBER: i64 = 1_234_567_890;
    const TEST_INSTRUMENT_ID: i64 = 987_654_321;
    const TEST_APP_LOCALE: &str = "en-US";
    const TEST_CONTEXT_TOKEN: &str = "test_context_token_12345";
    const TEST_RISK_DATA: &str = "test_risk_data";

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn request_details() -> UpdateCardRequestDetails {
        UpdateCardRequestDetails {
            app_locale: get_known_language_tag(TEST_APP_LOCALE),
            billing_customer_number: TEST_BILLING_CUSTOMER_NUMBER,
            instrument_id: TEST_INSTRUMENT_ID,
            cardholder_name: utf16("John Doe"),
            cvc: utf16("123"),
            context_token: TEST_CONTEXT_TOKEN.to_owned(),
            risk_data: TEST_RISK_DATA.to_owned(),
        }
    }

    fn request() -> UpdateCardRequest {
        UpdateCardRequest::new(request_details(), 0, Box::new(|_| {}))
    }

    /// Decodes a form value as `UnescapeURLComponent` does with
    /// `REPLACE_PLUS_WITH_SPACE`: `+` is a space and `%XX` is a byte.
    fn unescape_form_value(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'+' => out.push(b' '),
                b'%' if i + 2 < bytes.len() => {
                    let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).expect("ASCII hex");
                    out.push(u8::from_str_radix(hex, 16).expect("two hex digits"));
                    i += 2;
                }
                byte => out.push(byte),
            }
            i += 1;
        }
        String::from_utf8(out).expect("UTF-8 JSON")
    }

    #[test]
    fn get_request_url_path() {
        let mut request = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis-secure/chromepaymentsservice/updatepaymentinstrument?s7e_suffix=chromewallet"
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
        let content = request.get_request_content();

        // The content has the form fields requestContentType, request and
        // s7e_13_cvc.
        assert!(content.contains("requestContentType=application/json; charset=utf-8"));
        assert!(content.contains("&s7e_13_cvc=123"));

        // Extract the URL-encoded inner JSON request parameter.
        let prefix = "&request=";
        let start = content.find(prefix).expect("the request field") + prefix.len();
        let end = content[start..]
            .find("&s7e_13_cvc=")
            .map(|offset| start + offset)
            .expect("the CVC field");
        let unescaped_json = unescape_form_value(&content[start..end]);
        let request_dict = Value::from_json(&unescaped_json)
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

        // Verify context_token.
        assert_eq!(
            request_dict.get("context_token").and_then(Value::as_str),
            Some(TEST_CONTEXT_TOKEN)
        );

        // Verify risk data.
        let risk_dict = request_dict
            .get("risk_data_encoded")
            .and_then(Value::as_dict)
            .expect("risk_data_encoded");
        assert_eq!(
            risk_dict.get("value").and_then(Value::as_str),
            Some(TEST_RISK_DATA)
        );

        // Verify card_info.
        let card_info = request_dict
            .get("card_info")
            .and_then(Value::as_dict)
            .expect("card_info");
        assert_eq!(
            card_info.get("cardholder_name").and_then(Value::as_str),
            Some("John Doe")
        );
        assert_eq!(
            card_info.get("encrypted_cvc").and_then(Value::as_str),
            Some("__param:s7e_13_cvc")
        );
    }

    #[test]
    fn parse_response_success_with_card_info() {
        let mut request = request();
        let mut response = Dict::new();
        response.insert("card_info".to_owned(), Value::Dict(Dict::new()));
        request.parse_response(&response);
        assert!(request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_card_info_incomplete() {
        let mut request = request();
        request.parse_response(&Dict::new());
        assert!(!request.is_response_complete());
    }

    #[test]
    fn respond_to_delegate() {
        let seen = Rc::new(Cell::new(None));
        let sink = Rc::clone(&seen);
        let mut request = UpdateCardRequest::new(
            request_details(),
            0,
            Box::new(move |result| sink.set(Some(result))),
        );
        let mut response = Dict::new();
        response.insert("card_info".to_owned(), Value::Dict(Dict::new()));
        request.parse_response(&response);
        request.respond_to_delegate(PaymentsRpcResult::Success);
        assert_eq!(seen.get(), Some(PaymentsRpcResult::Success));
    }

    #[test]
    fn has_timeout() {
        let request = request();
        assert_eq!(request.get_histogram_name(), "UpdateCardRequest");
        assert_eq!(request.get_timeout(), Some(UPLOAD_CARD_REQUEST_TIMEOUT));
    }
}
