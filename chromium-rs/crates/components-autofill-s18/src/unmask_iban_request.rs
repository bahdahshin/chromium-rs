// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/unmask_iban_request.h`
//! and `.cc`: the request that fetches the value of a saved IBAN.

use chromium_base::escape::escape_url_encoded_data;
use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, PaymentsRequest,
    UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::UnmaskIbanRequestDetails;

/// The URL path of the request.
const UNMASK_IBAN_REQUEST_PATH: &str =
    "payments/apis-secure/chromepaymentsservice/getpaymentinstrument?s7e_suffix=chromewallet";

/// The body format. `%s` is the escaped JSON request.
fn request_format(json_request: &str) -> String {
    format!("requestContentType=application/json; charset=utf-8&request={json_request}")
}

/// `OnceCallback<void(PaymentsRpcResult, const std::u16string&)>`.
pub type UnmaskIbanCallback = Box<dyn FnOnce(PaymentsRpcResult, &[u16])>;

/// `UnmaskIbanRequest`.
pub struct UnmaskIbanRequest {
    request_details: UnmaskIbanRequestDetails,
    full_sync_enabled: bool,
    chrome_major_version: i32,
    value: Vec<u16>,
    callback: Option<UnmaskIbanCallback>,
}

impl UnmaskIbanRequest {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        request_details: UnmaskIbanRequestDetails,
        full_sync_enabled: bool,
        chrome_major_version: i32,
        callback: UnmaskIbanCallback,
    ) -> Self {
        Self {
            request_details,
            full_sync_enabled,
            chrome_major_version,
            value: Vec::new(),
            callback: Some(callback),
        }
    }

    /// `value_for_testing`.
    pub fn value_for_testing(&self) -> &[u16] {
        &self.value
    }
}

impl PaymentsRequest for UnmaskIbanRequest {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        UNMASK_IBAN_REQUEST_PATH.to_owned()
    }

    /// `GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/x-www-form-urlencoded".to_owned()
    }

    /// `GetRequestContent`.
    fn get_request_content(&mut self) -> String {
        let mut request_dict = Dict::new();

        let mut context = Dict::new();
        context.insert(
            "billable_service".to_owned(),
            Value::Int(UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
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
            Value::Dict(self.build_chrome_user_context_with_full_sync(&[], self.full_sync_enabled)),
        );

        request_dict.insert(
            "instrument_id".to_owned(),
            Value::from(self.request_details.instrument_id.to_string()),
        );

        // iban_info must always be set, even if blank, so that the Payments
        // server knows this is an UnmaskIbanRequest.
        request_dict.insert("iban_info".to_owned(), Value::Dict(Dict::new()));

        let json_request = Value::Dict(request_dict).to_json();
        request_format(&escape_url_encoded_data(json_request.as_bytes(), true))
    }

    /// `ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        if let Some(iban_info) = response.get("iban_info").and_then(Value::as_dict) {
            if let Some(value) = iban_info.get("value").and_then(Value::as_str) {
                self.value = value.encode_utf16().collect();
            }
        }
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        !self.value.is_empty()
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
        callback(result, &self.value);
    }

    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BILLING_CUSTOMER_NUMBER: i64 = 111_222_333;
    const INSTRUMENT_ID: i64 = 1_122_334_455;

    fn request() -> UnmaskIbanRequest {
        let details = UnmaskIbanRequestDetails {
            billing_customer_number: BILLING_CUSTOMER_NUMBER,
            instrument_id: INSTRUMENT_ID,
        };
        UnmaskIbanRequest::new(details, true, 0, Box::new(|_, _| {}))
    }

    #[test]
    fn get_request_content() {
        let mut request = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis-secure/chromepaymentsservice/getpaymentinstrument?s7e_suffix=chromewallet"
        );
        let content = request.get_request_content();
        assert!(!content.is_empty());
        assert!(content.contains("billable_service"));
        assert!(content.contains(&UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER.to_string()));
        assert!(content.contains("customer_context"));
        assert!(content.contains("external_customer_id"));
        assert!(content.contains(&BILLING_CUSTOMER_NUMBER.to_string()));
        assert!(content.contains("chrome_user_context"));
        assert!(content.contains("instrument_id"));
        assert!(content.contains("iban_info"));
        assert!(content.contains(&INSTRUMENT_ID.to_string()));
    }

    #[test]
    fn parse_response_response_is_complete() {
        let mut request = request();
        let mut iban_info = Dict::new();
        iban_info.insert("value".to_owned(), Value::from("DE75512108001245126199"));
        let mut response = Dict::new();
        response.insert("iban_info".to_owned(), Value::Dict(iban_info));
        request.parse_response(&response);
        assert_eq!(
            request.value_for_testing(),
            "DE75512108001245126199"
                .encode_utf16()
                .collect::<Vec<u16>>()
                .as_slice()
        );
        assert!(request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_value() {
        let mut request = request();
        request.parse_response(&Dict::new());
        assert!(!request.is_response_complete());
    }
}
