// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/opt_change_request.h`
//! and `.cc`: the request that opts the user in or out of FIDO authentication
//! for card unmasking.
//!
//! The C++ constructor takes the `BuildChromeUserContext` major version from
//! the build. No crate ports `version_info::GetMajorVersionNumberAsInt`, so
//! the caller passes it in as `chrome_major_version`.
//!
//! The C++ `DVLOG` line is not written.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    PaymentsRequest, UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::{
    OptChangeReason, OptChangeRequestDetails, OptChangeResponseDetails,
};

use crate::dict_util::{find_dict, find_str};

/// `kOptChangeRequestPath`.
const OPT_CHANGE_REQUEST_PATH: &str =
    "payments/apis/chromepaymentsservice/updateautofilluserpreference";

/// The callback that receives the result and the details, as the C++
/// `base::OnceCallback<void(PaymentsRpcResult, OptChangeResponseDetails&)>`.
pub type OptChangeCallback = Box<dyn FnOnce(PaymentsRpcResult, &mut OptChangeResponseDetails)>;

/// `OptChangeRequest`.
pub struct OptChangeRequest {
    request_details: OptChangeRequestDetails,
    callback: Option<OptChangeCallback>,
    full_sync_enabled: bool,
    chrome_major_version: i32,
    response_details: OptChangeResponseDetails,
}

impl OptChangeRequest {
    /// `OptChangeRequest::OptChangeRequest`.
    pub fn new(
        request_details: OptChangeRequestDetails,
        callback: OptChangeCallback,
        full_sync_enabled: bool,
        chrome_major_version: i32,
    ) -> Self {
        Self {
            request_details,
            callback: Some(callback),
            full_sync_enabled,
            chrome_major_version,
            response_details: OptChangeResponseDetails::default(),
        }
    }
}

impl PaymentsRequest for OptChangeRequest {
    /// `OptChangeRequest::GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        OPT_CHANGE_REQUEST_PATH.to_string()
    }

    /// `OptChangeRequest::GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/json".to_string()
    }

    /// `OptChangeRequest::GetRequestContent`.
    ///
    /// As in C++, the FIDO authenticator response is moved out of the request
    /// details: the option stays set, and its value is left empty.
    ///
    /// # Panics
    /// If the reason is `Unknown`. The C++ `NOTREACHED` ends the process.
    fn get_request_content(&mut self) -> String {
        let mut request_dict = Dict::new();
        let mut context = Dict::new();
        context.insert(
            "language_code".to_string(),
            Value::from(self.request_details.app_locale.tag_string()),
        );
        context.insert(
            "billable_service".to_string(),
            Value::Int(UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );
        request_dict.insert("context".to_string(), Value::Dict(context));

        request_dict.insert(
            "chrome_user_context".to_string(),
            Value::Dict(self.build_chrome_user_context_with_full_sync(&[], self.full_sync_enabled)),
        );

        let reason = match self.request_details.reason {
            OptChangeReason::EnableFidoAuth => "ENABLE_FIDO_AUTH",
            OptChangeReason::DisableFidoAuth => "DISABLE_FIDO_AUTH",
            OptChangeReason::AddCardForFidoAuth => "ADD_CARD_FOR_FIDO_AUTH",
            OptChangeReason::ForceDisableMandatoryReauth => "FORCE_DISABLE_MANDATORY_REAUTH",
            OptChangeReason::Unknown => {
                panic!("OptChangeRequest::GetRequestContent: unknown reason (NOTREACHED)")
            }
        };
        request_dict.insert("reason".to_string(), Value::from(reason));

        if let Some(authenticator_response) =
            self.request_details.fido_authenticator_response.as_mut()
        {
            let mut fido_authentication_info = Dict::new();

            // `std::move`: the option keeps its value, which is now empty.
            fido_authentication_info.insert(
                "fido_authenticator_response".to_string(),
                Value::Dict(std::mem::take(authenticator_response)),
            );

            if !self.request_details.card_authorization_token.is_empty() {
                fido_authentication_info.insert(
                    "card_authorization_token".to_string(),
                    Value::from(self.request_details.card_authorization_token.as_str()),
                );
            }

            request_dict.insert(
                "fido_authentication_info".to_string(),
                Value::Dict(fido_authentication_info),
            );
        }

        // `WriteJson(...).value_or("")`: the writer does not fail for these
        // values, so the text is the JSON.
        Value::Dict(request_dict).to_json()
    }

    /// `OptChangeRequest::ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        let Some(fido_authentication_info) = find_dict(response, "fido_authentication_info") else {
            return;
        };

        if let Some(user_status) = find_str(fido_authentication_info, "user_status") {
            if user_status != "UNKNOWN_USER_STATUS" {
                self.response_details.user_is_opted_in = Some(user_status == "FIDO_AUTH_ENABLED");
            }
        }

        if let Some(fido_creation_options) =
            find_dict(fido_authentication_info, "fido_creation_options")
        {
            self.response_details.fido_creation_options = Some(fido_creation_options.clone());
        }

        if let Some(fido_request_options) =
            find_dict(fido_authentication_info, "fido_request_options")
        {
            self.response_details.fido_request_options = Some(fido_request_options.clone());
        }
    }

    /// `OptChangeRequest::IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        self.response_details.user_is_opted_in.is_some()
    }

    /// `OptChangeRequest::RespondToDelegate`.
    ///
    /// # Panics
    /// If the callback has already run. The C++ `Run` of a null callback is a
    /// CHECK failure.
    fn respond_to_delegate(&mut self, result: PaymentsRpcResult) {
        let Some(callback) = self.callback.take() else {
            panic!("OptChangeRequest::RespondToDelegate ran without a callback");
        };
        callback(result, &mut self.response_details);
    }

    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}
