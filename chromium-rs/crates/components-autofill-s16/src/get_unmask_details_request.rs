// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/get_unmask_details_request.h`
//! and `.cc`: the request for the details that unmask a card.
//!
//! The C++ constructor takes the `BuildChromeUserContext` major version from
//! the build. No crate ports `version_info::GetMajorVersionNumberAsInt`, so
//! the caller passes it in as `chrome_major_version`.
//!
//! The C++ `DVLOG` line is not written.

use chromium_base::strings::string_to_int;
use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::{PaymentsRpcResult, UnmaskAuthMethod};
use components_autofill_s11::payments_request::{
    PaymentsRequest, UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::{
    LanguageTag, MandatoryReauthStatus, UnmaskDetails,
};

use crate::dict_util::{find_bool, find_dict, find_list, find_str};

/// `kGetUnmaskDetailsRequestPath`.
const GET_UNMASK_DETAILS_REQUEST_PATH: &str =
    "payments/apis/chromepaymentsservice/getdetailsforgetrealpan";

/// The callback that receives the result and the details, as the C++
/// `base::OnceCallback<void(PaymentsRpcResult, UnmaskDetails&)>`.
pub type UnmaskDetailsCallback = Box<dyn FnOnce(PaymentsRpcResult, &mut UnmaskDetails)>;

/// `GetUnmaskDetailsRequest`.
pub struct GetUnmaskDetailsRequest {
    callback: Option<UnmaskDetailsCallback>,
    app_locale: LanguageTag,
    full_sync_enabled: bool,
    chrome_major_version: i32,
    /// Suggested authentication method and other information to facilitate
    /// card unmasking.
    unmask_details: UnmaskDetails,
}

impl GetUnmaskDetailsRequest {
    /// `GetUnmaskDetailsRequest::GetUnmaskDetailsRequest`.
    pub fn new(
        callback: UnmaskDetailsCallback,
        app_locale: LanguageTag,
        full_sync_enabled: bool,
        chrome_major_version: i32,
    ) -> Self {
        Self {
            callback: Some(callback),
            app_locale,
            full_sync_enabled,
            chrome_major_version,
            unmask_details: UnmaskDetails::default(),
        }
    }
}

impl PaymentsRequest for GetUnmaskDetailsRequest {
    /// `GetUnmaskDetailsRequest::GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        GET_UNMASK_DETAILS_REQUEST_PATH.to_string()
    }

    /// `GetUnmaskDetailsRequest::GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/json".to_string()
    }

    /// `GetUnmaskDetailsRequest::GetRequestContent`.
    fn get_request_content(&mut self) -> String {
        let mut request_dict = Dict::new();
        let mut context = Dict::new();
        context.insert(
            "language_code".to_string(),
            Value::from(self.app_locale.tag_string()),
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

        // `WriteJson(...).value_or("")`: the writer does not fail for these
        // values, so the text is the JSON.
        Value::Dict(request_dict).to_json()
    }

    /// `GetUnmaskDetailsRequest::ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        if let Some(method) = find_str(response, "authentication_method") {
            if method == "CVC" {
                self.unmask_details.unmask_auth_method = UnmaskAuthMethod::Cvc;
            } else if method == "FIDO" {
                self.unmask_details.unmask_auth_method = UnmaskAuthMethod::Fido;
            }
        }

        let server_denotes_fido_eligible_but_not_opted_in =
            find_bool(response, "offer_fido_opt_in");
        self.unmask_details
            .server_denotes_fido_eligible_but_not_opted_in =
            server_denotes_fido_eligible_but_not_opted_in.unwrap_or(false);

        if let Some(dictionary_value) = find_dict(response, "fido_request_options") {
            self.unmask_details.fido_request_options = dictionary_value.clone();
        }

        if let Some(creation_options) = find_dict(response, "fido_creation_options") {
            self.unmask_details.fido_creation_options = creation_options.clone();
        }

        if let Some(fido_eligible_card_ids) = find_list(response, "fido_eligible_card_id") {
            for result in fido_eligible_card_ids {
                // A value that is not a string is skipped.
                if let Some(card_id) = result.as_str() {
                    self.unmask_details
                        .fido_eligible_card_ids
                        .insert(card_id.to_string());
                }
            }
        }

        if let Some(verified_instrument_ids) = find_list(response, "verified_instrument_ids") {
            for result in verified_instrument_ids {
                if let Some(text) = result.as_str() {
                    if let Some(instrument_id) = string_to_int::<i64>(text) {
                        self.unmask_details
                            .verified_instrument_ids
                            .insert(instrument_id);
                    }
                }
            }
        }

        // A status that is missing or not recognized leaves
        // `mandatory_reauth_status` unset, so that the client keeps treating
        // mandatory re-authentication as not controlled by the server.
        if let Some(status) = find_str(response, "mandatory_reauth_status") {
            if status == "MANDATORY_REAUTH_STATUS_UNKNOWN" {
                self.unmask_details.mandatory_reauth_status = Some(MandatoryReauthStatus::Unknown);
            } else if status == "MANDATORY_REAUTH_DISABLED" {
                self.unmask_details.mandatory_reauth_status = Some(MandatoryReauthStatus::Disabled);
            } else if status == "MANDATORY_REAUTH_ENABLED" {
                self.unmask_details.mandatory_reauth_status = Some(MandatoryReauthStatus::Enabled);
            }
        }
    }

    /// `GetUnmaskDetailsRequest::IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        self.unmask_details.unmask_auth_method != UnmaskAuthMethod::Unknown
    }

    /// `GetUnmaskDetailsRequest::RespondToDelegate`.
    ///
    /// # Panics
    /// If the callback has already run. The C++ `Run` of a null callback is a
    /// CHECK failure.
    fn respond_to_delegate(&mut self, result: PaymentsRpcResult) {
        let Some(callback) = self.callback.take() else {
            panic!("GetUnmaskDetailsRequest::RespondToDelegate ran without a callback");
        };
        callback(result, &mut self.unmask_details);
    }

    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn fido_eligible_card_ids_skip_values_that_are_not_strings() {
        let mut request = GetUnmaskDetailsRequest::new(
            Box::new(|_result, _details| {}),
            LanguageTag::default(),
            false,
            1,
        );
        let mut response = Dict::new();
        response.insert(
            "fido_eligible_card_id".to_string(),
            Value::List(vec![
                Value::from("card-1"),
                Value::Int(7),
                Value::from("card-2"),
            ]),
        );
        request.parse_response(&response);
        let expected: BTreeSet<String> = ["card-1".to_string(), "card-2".to_string()].into();
        assert_eq!(expected, request.unmask_details.fido_eligible_card_ids);
    }
}
