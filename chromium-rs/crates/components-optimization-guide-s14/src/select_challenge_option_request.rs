// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/select_challenge_option_request.h`
//! and `.cc`: the request that selects a challenge option for card unmasking.
//!
//! The C++ `DVLOG` line is not written. The C++ constructor does not take the
//! Chrome major version, so it is passed in as `chrome_major_version` for the
//! trait.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, PaymentsRequest,
    UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::SelectChallengeOptionRequestDetails;
use components_autofill_s4::card_unmask_challenge_option::CardUnmaskChallengeOptionType;

/// `kSelectChallengeOptionRequestPath`.
const SELECT_CHALLENGE_OPTION_REQUEST_PATH: &str =
    "payments/apis/chromepaymentsservice/selectchallengeoption";

/// The callback that receives the result and the updated context token.
pub type SelectChallengeOptionCallback = Box<dyn FnOnce(PaymentsRpcResult, &str)>;

/// `SelectChallengeOptionRequest`.
pub struct SelectChallengeOptionRequest {
    request_details: SelectChallengeOptionRequestDetails,
    chrome_major_version: i32,
    callback: Option<SelectChallengeOptionCallback>,
    updated_context_token: String,
}

impl SelectChallengeOptionRequest {
    /// `SelectChallengeOptionRequest::SelectChallengeOptionRequest`.
    pub fn new(
        request_details: SelectChallengeOptionRequestDetails,
        chrome_major_version: i32,
        callback: SelectChallengeOptionCallback,
    ) -> Self {
        Self {
            request_details,
            chrome_major_version,
            callback: Some(callback),
            updated_context_token: String::new(),
        }
    }
}

impl PaymentsRequest for SelectChallengeOptionRequest {
    /// `SelectChallengeOptionRequest::GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        SELECT_CHALLENGE_OPTION_REQUEST_PATH.to_string()
    }

    /// `SelectChallengeOptionRequest::GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/json".to_string()
    }

    /// `SelectChallengeOptionRequest::GetRequestContent`.
    fn get_request_content(&mut self) -> String {
        let mut request_dict = Dict::new();
        let mut context = Dict::new();
        context.insert(
            "billable_service".to_string(),
            Value::Int(UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );
        if self.request_details.billing_customer_number != 0 {
            context.insert(
                "customer_context".to_string(),
                Value::Dict(build_customer_context_dictionary(
                    self.request_details.billing_customer_number,
                )),
            );
        }
        request_dict.insert("context".to_string(), Value::Dict(context));

        let mut selected_idv_method = Dict::new();
        let option = &self.request_details.selected_challenge_option;
        debug_assert_ne!(
            option.r#type,
            CardUnmaskChallengeOptionType::UnknownType,
            "the selected challenge option has a type"
        );
        if option.r#type == CardUnmaskChallengeOptionType::SmsOtp {
            let mut sms_challenge_option = Dict::new();
            if !option.id.0.is_empty() {
                sms_challenge_option.insert(
                    "challenge_id".to_string(),
                    Value::from(option.id.0.as_str()),
                );
            }
            selected_idv_method.insert(
                "sms_otp_challenge_option".to_string(),
                Value::Dict(sms_challenge_option),
            );
        }
        if option.r#type == CardUnmaskChallengeOptionType::EmailOtp {
            let mut email_challenge_option = Dict::new();
            if !option.id.0.is_empty() {
                email_challenge_option.insert(
                    "challenge_id".to_string(),
                    Value::from(option.id.0.as_str()),
                );
            }
            selected_idv_method.insert(
                "email_otp_challenge_option".to_string(),
                Value::Dict(email_challenge_option),
            );
        }
        request_dict.insert(
            "selected_idv_challenge_option".to_string(),
            Value::Dict(selected_idv_method),
        );

        if !self.request_details.context_token.is_empty() {
            request_dict.insert(
                "context_token".to_string(),
                Value::from(self.request_details.context_token.as_str()),
            );
        }

        // `WriteJson(...).value_or("")`.
        Value::Dict(request_dict).to_json()
    }

    /// `SelectChallengeOptionRequest::ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        self.updated_context_token = response
            .get("context_token")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
    }

    /// `SelectChallengeOptionRequest::IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        !self.updated_context_token.is_empty()
    }

    /// `SelectChallengeOptionRequest::RespondToDelegate`.
    fn respond_to_delegate(&mut self, result: PaymentsRpcResult) {
        if let Some(callback) = self.callback.take() {
            callback(result, &self.updated_context_token);
        }
    }

    /// The `chrome_major_version` that the constructor was given.
    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}
