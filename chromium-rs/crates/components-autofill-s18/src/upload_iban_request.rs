// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/upload_iban_request.h`
//! and `.cc`: the request that saves an IBAN.

use chromium_base::escape::escape_url_encoded_data;
use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, build_risk_dictionary, PaymentsRequest,
    UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::UploadIbanRequestDetails;

/// The URL path of the request.
const UPLOAD_IBAN_REQUEST_PATH: &str =
    "payments/apis-secure/chromepaymentsservice/createpaymentinstrument?s7e_suffix=chromewallet";

/// The body format. `%s` is the escaped JSON request and the escaped IBAN.
fn request_format(json_request: &str, value: &str) -> String {
    format!(
        "requestContentType=application/json; charset=utf-8&request={json_request}&s7e_443_value={value}"
    )
}

/// `base::UTF16ToASCII`: each unit keeps its low byte. The IBAN is ASCII.
fn utf16_to_ascii(text: &[u16]) -> Vec<u8> {
    text.iter().map(|&unit| unit as u8).collect()
}

/// `UploadIbanRequest`.
pub struct UploadIbanRequest {
    request_details: UploadIbanRequestDetails,
    /// True when the user is both signed-in and has enabled sync.
    full_sync_enabled: bool,
    chrome_major_version: i32,
    callback: Option<Box<dyn FnOnce(PaymentsRpcResult)>>,
}

impl UploadIbanRequest {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        details: UploadIbanRequestDetails,
        full_sync_enabled: bool,
        chrome_major_version: i32,
        callback: Box<dyn FnOnce(PaymentsRpcResult)>,
    ) -> Self {
        Self {
            request_details: details,
            full_sync_enabled,
            chrome_major_version,
            callback: Some(callback),
        }
    }
}

impl PaymentsRequest for UploadIbanRequest {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        UPLOAD_IBAN_REQUEST_PATH.to_owned()
    }

    /// `GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/x-www-form-urlencoded".to_owned()
    }

    /// `GetRequestContent`.
    fn get_request_content(&mut self) -> String {
        let mut request_dict = Dict::new();

        let mut iban_info = Dict::new();
        iban_info.insert("value".to_owned(), Value::from("__param:s7e_443_value"));
        request_dict.insert("iban_info".to_owned(), Value::Dict(iban_info));

        let nickname = String::from_utf16_lossy(&self.request_details.nickname);
        if !nickname.is_empty() {
            request_dict.insert("nickname".to_owned(), Value::from(nickname));
        }

        request_dict.insert(
            "risk_data_encoded".to_owned(),
            Value::Dict(build_risk_dictionary(&self.request_details.risk_data)),
        );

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
            "context_token".to_owned(),
            Value::from(String::from_utf16_lossy(
                &self.request_details.context_token,
            )),
        );

        let json_request = Value::Dict(request_dict).to_json();
        request_format(
            &escape_url_encoded_data(json_request.as_bytes(), true),
            &escape_url_encoded_data(&utf16_to_ascii(&self.request_details.value), true),
        )
    }

    /// `ParseResponse`. The C++ is `NOTIMPLEMENTED()`, so nothing is read.
    fn parse_response(&mut self, _response: &Dict) {}

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        true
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
    use components_autofill_s12::payments_request_details::get_known_language_tag;

    const APP_LOCALE: &str = "pt-BR";
    const BILLING_CUSTOMER_NUMBER: i64 = 111_222_333;
    const CONTEXT_TOKEN: &str = "somecontexttoken";
    const VALUE: &str = "CH5604835012345678009";
    const ENCODED_RISK_DATA: &str = "wjhJLga67gowLp3vIbJ4W";
    const NICKNAME: &str = "My IBAN";

    fn request() -> UploadIbanRequest {
        let details = UploadIbanRequestDetails {
            app_locale: get_known_language_tag(APP_LOCALE),
            billing_customer_number: BILLING_CUSTOMER_NUMBER,
            context_token: CONTEXT_TOKEN.encode_utf16().collect(),
            value: VALUE.encode_utf16().collect(),
            nickname: NICKNAME.encode_utf16().collect(),
            risk_data: ENCODED_RISK_DATA.to_owned(),
            client_behavior_signals: Vec::new(),
        };
        UploadIbanRequest::new(details, true, 0, Box::new(|_| {}))
    }

    #[test]
    fn get_request_content() {
        let mut request = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis-secure/chromepaymentsservice/createpaymentinstrument?s7e_suffix=chromewallet"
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
        assert!(content.contains("__param:s7e_443_value"));
        assert!(content.contains(VALUE));
        assert!(content.contains("nickname"));
        assert!(content.contains("risk_data_encoded"));
    }
}
