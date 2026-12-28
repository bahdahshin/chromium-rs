// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/update_bnpl_payment_instrument_request.h`
//! and `.cc`: the request that updates a buy-now-pay-later payment instrument.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, build_risk_dictionary, PaymentsRequest,
    UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::UpdateBnplPaymentInstrumentRequestDetails;

/// The URL path of the request.
const UPDATE_BNPL_PAYMENT_INSTRUMENT_REQUEST_PATH: &str =
    "payments/apis-secure/chromepaymentsservice/updatepaymentinstrument";

/// `UpdateBnplPaymentInstrumentRequest`.
pub struct UpdateBnplPaymentInstrumentRequest {
    request_details: UpdateBnplPaymentInstrumentRequestDetails,
    /// True when the user is both signed-in and has enabled sync.
    full_sync_enabled: bool,
    chrome_major_version: i32,
    received_buy_now_pay_later_info: bool,
    callback: Option<Box<dyn FnOnce(PaymentsRpcResult)>>,
}

impl UpdateBnplPaymentInstrumentRequest {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        request_details: UpdateBnplPaymentInstrumentRequestDetails,
        full_sync_enabled: bool,
        chrome_major_version: i32,
        callback: Box<dyn FnOnce(PaymentsRpcResult)>,
    ) -> Self {
        Self {
            request_details,
            full_sync_enabled,
            chrome_major_version,
            received_buy_now_pay_later_info: false,
            callback: Some(callback),
        }
    }
}

impl PaymentsRequest for UpdateBnplPaymentInstrumentRequest {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        UPDATE_BNPL_PAYMENT_INSTRUMENT_REQUEST_PATH.to_owned()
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

        request_dict.insert(
            "instrument_id".to_owned(),
            Value::from(self.request_details.instrument_id.as_str()),
        );

        let mut buy_now_pay_later_info = Dict::new();
        buy_now_pay_later_info.insert(
            "type".to_owned(),
            Value::Int(self.request_details.r#type as i32),
        );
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
        self.received_buy_now_pay_later_info = response
            .get("buy_now_pay_later_info")
            .and_then(Value::as_dict)
            .is_some();
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        self.received_buy_now_pay_later_info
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
        get_known_language_tag, UpdateBnplPaymentInstrumentType,
    };

    const APP_LOCALE: &str = "en-US";
    const BILLING_CUSTOMER_NUMBER: i64 = 111_222_333;
    const CONTEXT_TOKEN: &str = "somecontexttoken";
    const ENCODED_RISK_DATA: &str = "wjhJLga67gowLp3vIbJ4W";
    const ISSUER_ID: &str = "Affirm";
    const INSTRUMENT_ID: &str = "444555666";

    fn request() -> UpdateBnplPaymentInstrumentRequest {
        let details = UpdateBnplPaymentInstrumentRequestDetails {
            app_locale: get_known_language_tag(APP_LOCALE),
            billing_customer_number: BILLING_CUSTOMER_NUMBER,
            context_token: CONTEXT_TOKEN.to_owned(),
            risk_data: ENCODED_RISK_DATA.to_owned(),
            issuer_id: ISSUER_ID.to_owned(),
            instrument_id: INSTRUMENT_ID.to_owned(),
            r#type: UpdateBnplPaymentInstrumentType::AcceptTos,
        };
        UpdateBnplPaymentInstrumentRequest::new(details, true, 0, Box::new(|_| {}))
    }

    #[test]
    fn get_request_content_contains_expected_data() {
        let mut request = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis-secure/chromepaymentsservice/updatepaymentinstrument"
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
        assert!(content.contains("issuer_id"));
        assert!(content.contains("instrument_id"));
        assert!(content.contains("type"));
    }

    #[test]
    fn parse_response_response_is_complete() {
        let mut request = request();
        let mut response = Dict::new();
        response.insert(
            "buy_now_pay_later_info".to_owned(),
            Value::Dict(Dict::new()),
        );
        request.parse_response(&response);
        assert!(request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_buy_now_pay_later_info() {
        let mut request = request();
        request.parse_response(&Dict::new());
        assert!(!request.is_response_complete());
    }
}
