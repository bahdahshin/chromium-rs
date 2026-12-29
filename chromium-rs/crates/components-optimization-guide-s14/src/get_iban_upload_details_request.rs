// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/get_iban_upload_details_request.h`
//! and `.cc`: the request for the details that upload an IBAN.
//!
//! The C++ constructor reads the Chrome major version from the build. No crate
//! ports `version_info::GetMajorVersionNumberAsInt`, so the caller passes it in
//! as `chrome_major_version`.
//!
//! The C++ `DVLOG` lines are not written.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, PaymentsRequest,
    UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::LanguageTag;
use components_autofill_s3::payments::client_behavior_constants::ClientBehaviorConstants;

/// `kGetIbanUploadDetailsRequestPath`.
const GET_IBAN_UPLOAD_DETAILS_REQUEST_PATH: &str =
    "payments/apis/chromepaymentsservice/getdetailsforcreatepaymentinstrument";

/// The callback that receives the result, the validation regex, the context
/// token and the legal message, as the C++ `base::OnceCallback` does. The
/// legal message is `None` when the response had none.
pub type GetIbanUploadDetailsCallback =
    Box<dyn FnOnce(PaymentsRpcResult, &str, &str, Option<Dict>)>;

/// `GetIbanUploadDetailsRequest`.
pub struct GetIbanUploadDetailsRequest {
    full_sync_enabled: bool,
    app_locale: LanguageTag,
    client_behavior_signals: Vec<ClientBehaviorConstants>,
    chrome_major_version: i32,
    billing_customer_number: i64,
    country_code: String,
    callback: Option<GetIbanUploadDetailsCallback>,
    context_token: String,
    validation_regex: String,
    legal_message: Option<Dict>,
}

impl GetIbanUploadDetailsRequest {
    /// `GetIbanUploadDetailsRequest::GetIbanUploadDetailsRequest`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        full_sync_enabled: bool,
        app_locale: LanguageTag,
        client_behavior_signals: Vec<ClientBehaviorConstants>,
        chrome_major_version: i32,
        billing_customer_number: i64,
        country_code: String,
        callback: GetIbanUploadDetailsCallback,
    ) -> Self {
        Self {
            full_sync_enabled,
            app_locale,
            client_behavior_signals,
            chrome_major_version,
            billing_customer_number,
            country_code,
            callback: Some(callback),
            context_token: String::new(),
            validation_regex: String::new(),
            legal_message: None,
        }
    }

    /// `context_token_for_testing()`.
    pub fn context_token_for_testing(&self) -> &str {
        &self.context_token
    }

    /// `legal_message_for_testing()`.
    pub fn legal_message_for_testing(&self) -> Option<&Dict> {
        self.legal_message.as_ref()
    }

    /// `client_behavior_signals_for_testing()`.
    pub fn client_behavior_signals_for_testing(&self) -> Vec<ClientBehaviorConstants> {
        self.client_behavior_signals.clone()
    }
}

impl PaymentsRequest for GetIbanUploadDetailsRequest {
    /// `GetIbanUploadDetailsRequest::GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        GET_IBAN_UPLOAD_DETAILS_REQUEST_PATH.to_string()
    }

    /// `GetIbanUploadDetailsRequest::GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/json".to_string()
    }

    /// `GetIbanUploadDetailsRequest::GetRequestContent`.
    fn get_request_content(&mut self) -> String {
        let mut request_dict = Dict::new();
        let mut context = Dict::new();
        context.insert(
            "language_code".to_string(),
            Value::from(self.app_locale.tag_string()),
        );
        context.insert(
            "billable_service".to_string(),
            Value::Int(UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );
        if self.billing_customer_number != 0 {
            context.insert(
                "customer_context".to_string(),
                Value::Dict(build_customer_context_dictionary(
                    self.billing_customer_number,
                )),
            );
        }
        request_dict.insert("context".to_string(), Value::Dict(context));
        request_dict.insert(
            "chrome_user_context".to_string(),
            Value::Dict(self.build_chrome_user_context_with_full_sync(
                &self.client_behavior_signals,
                self.full_sync_enabled,
            )),
        );

        let mut iban_info = Dict::new();
        iban_info.insert(
            "iban_region_code".to_string(),
            Value::from(self.country_code.as_str()),
        );
        request_dict.insert("iban_info".to_string(), Value::Dict(iban_info));

        // `WriteJson(...).value()`: the writer does not fail for these values.
        Value::Dict(request_dict).to_json()
    }

    /// `GetIbanUploadDetailsRequest::ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        if let Some(iban_details) = response.get("iban_details").and_then(Value::as_dict) {
            if let Some(validation_regex) =
                iban_details.get("validation_regex").and_then(Value::as_str)
            {
                self.validation_regex = validation_regex.to_string();
            }
        }

        if let Some(context_token) = response.get("context_token").and_then(Value::as_str) {
            self.context_token = context_token.to_string();
        }

        if let Some(legal_message_value) = response.get("legal_message").and_then(Value::as_dict) {
            self.legal_message = Some(legal_message_value.clone());
        }
    }

    /// `GetIbanUploadDetailsRequest::IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        !self.validation_regex.is_empty()
            && !self.context_token.is_empty()
            && self.legal_message.is_some()
    }

    /// `GetIbanUploadDetailsRequest::RespondToDelegate`.
    fn respond_to_delegate(&mut self, result: PaymentsRpcResult) {
        if let Some(callback) = self.callback.take() {
            callback(
                result,
                &self.validation_regex,
                &self.context_token,
                self.legal_message.take(),
            );
        }
    }

    /// The `chrome_major_version` that the constructor was given.
    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s12::payments_request_details::get_known_language_tag;

    const COUNTRY_CODE: &str = "FR";
    const BILLING_CUSTOMER_NUMBER: i64 = 111222333;
    const CAPITALIZED_IBAN_REGEX: &str = "^[A-Z]{2}[0-9]{2}[A-Z0-9]{4}[0-9]{7}[A-Z0-9]{0,18}$";

    fn request() -> GetIbanUploadDetailsRequest {
        // The C++ test passes no signals on Linux.
        GetIbanUploadDetailsRequest::new(
            true,
            get_known_language_tag("en-US"),
            Vec::new(),
            // The test does not check the version, so no build version is given.
            0,
            BILLING_CUSTOMER_NUMBER,
            COUNTRY_CODE.to_string(),
            Box::new(|_, _, _, _| {}),
        )
    }

    fn dict_with(entries: Vec<(&str, Value)>) -> Dict {
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect()
    }

    fn legal_message() -> Value {
        Value::Dict(dict_with(vec![(
            "terms_of_service",
            Value::from("Terms of Service"),
        )]))
    }

    fn iban_details() -> Value {
        Value::Dict(dict_with(vec![(
            "validation_regex",
            Value::from(CAPITALIZED_IBAN_REGEX),
        )]))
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
        assert!(content.contains("en-US"));
        assert!(content.contains("billable_service"));
        assert!(content.contains(&UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER.to_string()));
        assert!(content.contains("customer_context"));
        assert!(content.contains("external_customer_id"));
        assert!(content.contains(&BILLING_CUSTOMER_NUMBER.to_string()));
        assert!(content.contains("chrome_user_context"));
        assert!(content.contains("iban_region_code"));
        assert!(request.client_behavior_signals_for_testing().is_empty());
    }

    #[test]
    fn parse_response_response_is_complete() {
        let mut request = request();
        let response = dict_with(vec![
            ("iban_details", iban_details()),
            ("context_token", Value::from("some token")),
            ("legal_message", legal_message()),
        ]);
        request.parse_response(&response);
        assert_eq!(request.context_token_for_testing(), "some token");
        assert!(request.legal_message_for_testing().is_some());
        assert!(request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_context_token() {
        let mut request = request();
        let response = dict_with(vec![
            ("iban_details", iban_details()),
            ("legal_message", legal_message()),
        ]);
        request.parse_response(&response);
        assert!(!request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_legal_message() {
        let mut request = request();
        let response = dict_with(vec![
            ("iban_details", iban_details()),
            ("context_token", Value::from("some token")),
        ]);
        request.parse_response(&response);
        assert!(!request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_validation_regex() {
        let mut request = request();
        let response = dict_with(vec![
            ("context_token", Value::from("some token")),
            ("legal_message", legal_message()),
        ]);
        request.parse_response(&response);
        assert!(!request.is_response_complete());
    }
}
