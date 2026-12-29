// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/create_bnpl_payment_instrument_request.h`
//! and `.cc`: the request that creates a buy-now-pay-later payment instrument.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, build_risk_dictionary, PaymentsRequest,
    UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::CreateBnplPaymentInstrumentRequestDetails;

/// The URL path of the request.
const CREATE_BNPL_PAYMENT_INSTRUMENT_REQUEST_PATH: &str =
    "payments/apis-secure/chromepaymentsservice/createpaymentinstrument";

/// `OnceCallback<void(PaymentsRpcResult, std::string instrument_id)>`.
pub type CreateBnplPaymentInstrumentCallback = Box<dyn FnOnce(PaymentsRpcResult, String)>;

/// `CreateBnplPaymentInstrumentRequest`.
pub struct CreateBnplPaymentInstrumentRequest {
    request_details: CreateBnplPaymentInstrumentRequestDetails,
    /// True when the user is both signed-in and has enabled sync.
    full_sync_enabled: bool,
    chrome_major_version: i32,
    instrument_id: String,
    callback: Option<CreateBnplPaymentInstrumentCallback>,
}

impl CreateBnplPaymentInstrumentRequest {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        request_details: CreateBnplPaymentInstrumentRequestDetails,
        full_sync_enabled: bool,
        chrome_major_version: i32,
        callback: CreateBnplPaymentInstrumentCallback,
    ) -> Self {
        Self {
            request_details,
            full_sync_enabled,
            chrome_major_version,
            instrument_id: String::new(),
            callback: Some(callback),
        }
    }

    /// `instrument_id_` as the test API reads it.
    pub fn instrument_id_for_testing(&self) -> &str {
        &self.instrument_id
    }
}

impl PaymentsRequest for CreateBnplPaymentInstrumentRequest {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        CREATE_BNPL_PAYMENT_INSTRUMENT_REQUEST_PATH.to_owned()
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
            Value::Dict(self.build_chrome_user_context_with_full_sync(&[], self.full_sync_enabled)),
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

        request_dict.insert(
            "context_token".to_owned(),
            Value::from(self.request_details.context_token.as_str()),
        );
        request_dict.insert(
            "risk_data_encoded".to_owned(),
            Value::Dict(build_risk_dictionary(&self.request_details.risk_data)),
        );

        Value::Dict(request_dict).to_json()
    }

    /// `ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        if let Some(buy_now_pay_later_info) = response
            .get("buy_now_pay_later_info")
            .and_then(Value::as_dict)
        {
            if let Some(instrument_id) = buy_now_pay_later_info
                .get("instrument_id")
                .and_then(Value::as_str)
            {
                self.instrument_id = instrument_id.to_owned();
            }
        }
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        !self.instrument_id.is_empty()
    }

    /// `RespondToDelegate`. The callback runs once, and receives the instrument
    /// id, which the C++ moves out.
    ///
    /// # Panics
    ///
    /// Panics if called a second time, since the C++ callback is moved out.
    fn respond_to_delegate(&mut self, result: PaymentsRpcResult) {
        let Some(callback) = self.callback.take() else {
            panic!("RespondToDelegate called twice");
        };
        callback(result, std::mem::take(&mut self.instrument_id));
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
    const BILLING_CUSTOMER_NUMBER: i64 = 111_222_333;
    const CONTEXT_TOKEN: &str = "somecontexttoken";
    const ENCODED_RISK_DATA: &str = "wjhJLga67gowLp3vIbJ4W";
    const ISSUER_ID: &str = "Affirm";

    fn request() -> CreateBnplPaymentInstrumentRequest {
        let details = CreateBnplPaymentInstrumentRequestDetails {
            app_locale: get_known_language_tag(APP_LOCALE),
            billing_customer_number: BILLING_CUSTOMER_NUMBER,
            issuer_id: ISSUER_ID.to_owned(),
            context_token: CONTEXT_TOKEN.to_owned(),
            risk_data: ENCODED_RISK_DATA.to_owned(),
        };
        CreateBnplPaymentInstrumentRequest::new(details, true, 0, Box::new(|_, _| {}))
    }

    #[test]
    fn get_request_content_contains_expected_data() {
        let mut request = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis-secure/chromepaymentsservice/createpaymentinstrument"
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
        assert!(content.contains("context_token"));
        assert!(content.contains(CONTEXT_TOKEN));
        assert!(content.contains("chrome_user_context"));
        assert!(content.contains("risk_data_encoded"));
    }

    #[test]
    fn parse_response_response_is_complete() {
        let mut request = request();
        let mut info = Dict::new();
        info.insert(
            "instrument_id".to_owned(),
            Value::from("some instrument id"),
        );
        let mut response = Dict::new();
        response.insert("buy_now_pay_later_info".to_owned(), Value::Dict(info));
        request.parse_response(&response);
        assert_eq!(request.instrument_id_for_testing(), "some instrument id");
        assert!(request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_instrument_id() {
        let mut request = request();
        request.parse_response(&Dict::new());
        assert!(!request.is_response_complete());
    }
}
