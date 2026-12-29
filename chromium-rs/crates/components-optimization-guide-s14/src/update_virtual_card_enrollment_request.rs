// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/update_virtual_card_enrollment_request.h`
//! and `.cc`: the request that enrolls a card in, or unenrolls it from, a
//! virtual card number.
//!
//! The C++ `DVLOG` line is not written. The C++ constructor does not take the
//! Chrome major version, so it is passed in as `chrome_major_version` for the
//! trait.
//!
//! The C++ `NOTREACHED()` cases end the process. They are a `panic!` here, and
//! are listed under `# Panics`.

use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, PaymentsRequest,
    UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER, UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::UpdateVirtualCardEnrollmentRequestDetails;
use components_autofill_s4::virtual_card_enrollment_flow::{
    VirtualCardEnrollmentRequestType, VirtualCardEnrollmentSource,
};

/// `kEnrollRequestPath`.
const ENROLL_REQUEST_PATH: &str = "payments/apis/virtualcardservice/enroll";
/// `kUnenrollRequestPath`.
const UNENROLL_REQUEST_PATH: &str = "payments/apis/virtualcardservice/unenroll";
/// `kVcnEnrollRequestTimeoutMilliseconds`.
const VCN_ENROLL_REQUEST_TIMEOUT_MILLISECONDS: i64 = 6500;

/// The callback that receives the result.
pub type UpdateVirtualCardEnrollmentCallback = Box<dyn FnOnce(PaymentsRpcResult)>;

/// `UpdateVirtualCardEnrollmentRequest`.
pub struct UpdateVirtualCardEnrollmentRequest {
    request_details: UpdateVirtualCardEnrollmentRequestDetails,
    chrome_major_version: i32,
    callback: Option<UpdateVirtualCardEnrollmentCallback>,
    enroll_result: Option<String>,
}

impl UpdateVirtualCardEnrollmentRequest {
    /// `UpdateVirtualCardEnrollmentRequest::UpdateVirtualCardEnrollmentRequest`.
    pub fn new(
        request_details: UpdateVirtualCardEnrollmentRequestDetails,
        chrome_major_version: i32,
        callback: UpdateVirtualCardEnrollmentCallback,
    ) -> Self {
        Self {
            request_details,
            chrome_major_version,
            callback: Some(callback),
            enroll_result: None,
        }
    }

    /// `BuildEnrollRequestDictionary`.
    ///
    /// # Panics
    ///
    /// If the source is `None`, or the context token or the instrument id is
    /// missing. The C++ `DCHECK`s and `NOTREACHED()` say the same.
    fn build_enroll_request_dictionary(&self, request_dict: &mut Dict) {
        debug_assert!(
            self.request_details.virtual_card_enrollment_request_type
                == VirtualCardEnrollmentRequestType::Enroll
        );
        let (Some(context_token), Some(instrument_id)) = (
            self.request_details.vcn_context_token.as_ref(),
            self.request_details.instrument_id,
        ) else {
            panic!("an enroll request has a context token and an instrument id");
        };

        let mut context = Dict::new();
        match self.request_details.virtual_card_enrollment_source {
            VirtualCardEnrollmentSource::Upstream => {
                context.insert(
                    "billable_service".to_string(),
                    Value::Int(UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
                );
                request_dict.insert("channel_type".to_string(), Value::from("CHROME_UPSTREAM"));
            }
            VirtualCardEnrollmentSource::Downstream | VirtualCardEnrollmentSource::SettingsPage => {
                context.insert(
                    "billable_service".to_string(),
                    Value::Int(UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
                );
                request_dict.insert("channel_type".to_string(), Value::from("CHROME_DOWNSTREAM"));
            }
            VirtualCardEnrollmentSource::None => {
                panic!("an enroll request has a source");
            }
        }

        if self.request_details.billing_customer_number != 0 {
            context.insert(
                "customer_context".to_string(),
                Value::Dict(build_customer_context_dictionary(
                    self.request_details.billing_customer_number,
                )),
            );
        }
        request_dict.insert("context".to_string(), Value::Dict(context));
        request_dict.insert(
            "virtual_card_enrollment_flow".to_string(),
            Value::from("ENROLL_WITH_TOS"),
        );
        request_dict.insert(
            "instrument_id".to_string(),
            Value::from(instrument_id.to_string().as_str()),
        );
        request_dict.insert(
            "context_token".to_string(),
            Value::from(context_token.as_str()),
        );
    }

    /// `BuildUnenrollRequestDictionary`.
    ///
    /// # Panics
    ///
    /// If the instrument id is missing. The C++ `DCHECK` says the same.
    fn build_unenroll_request_dictionary(&self, request_dict: &mut Dict) {
        debug_assert!(
            self.request_details.virtual_card_enrollment_request_type
                == VirtualCardEnrollmentRequestType::Unenroll
        );
        debug_assert!(
            self.request_details.instrument_id.is_some()
                && self.request_details.vcn_context_token.is_none()
        );
        let Some(instrument_id) = self.request_details.instrument_id else {
            panic!("an unenroll request has an instrument id");
        };

        let mut context = Dict::new();
        if self.request_details.billing_customer_number != 0 {
            context.insert(
                "customer_context".to_string(),
                Value::Dict(build_customer_context_dictionary(
                    self.request_details.billing_customer_number,
                )),
            );
        }
        context.insert(
            "billable_service".to_string(),
            Value::Int(UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );
        request_dict.insert("context".to_string(), Value::Dict(context));
        request_dict.insert(
            "instrument_id".to_string(),
            Value::from(instrument_id.to_string().as_str()),
        );
    }
}

impl PaymentsRequest for UpdateVirtualCardEnrollmentRequest {
    /// `UpdateVirtualCardEnrollmentRequest::GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        if self.request_details.virtual_card_enrollment_request_type
            == VirtualCardEnrollmentRequestType::Enroll
        {
            ENROLL_REQUEST_PATH.to_string()
        } else {
            UNENROLL_REQUEST_PATH.to_string()
        }
    }

    /// `UpdateVirtualCardEnrollmentRequest::GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/json".to_string()
    }

    /// `UpdateVirtualCardEnrollmentRequest::GetRequestContent`.
    ///
    /// # Panics
    ///
    /// If the request type is `None`, as the C++ `NOTREACHED()` does.
    fn get_request_content(&mut self) -> String {
        let mut request_dict = Dict::new();
        match self.request_details.virtual_card_enrollment_request_type {
            VirtualCardEnrollmentRequestType::Enroll => {
                self.build_enroll_request_dictionary(&mut request_dict);
            }
            VirtualCardEnrollmentRequestType::Unenroll => {
                self.build_unenroll_request_dictionary(&mut request_dict);
            }
            VirtualCardEnrollmentRequestType::None => {
                panic!("the request type of an enrollment request is set");
            }
        }
        // `WriteJson(...).value_or("")`.
        Value::Dict(request_dict).to_json()
    }

    /// `UpdateVirtualCardEnrollmentRequest::ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        if self.request_details.virtual_card_enrollment_request_type
            == VirtualCardEnrollmentRequestType::Enroll
        {
            if let Some(enroll_result) = response.get("enroll_result").and_then(Value::as_str) {
                self.enroll_result = Some(enroll_result.to_string());
            }
        }
    }

    /// `UpdateVirtualCardEnrollmentRequest::IsResponseComplete`.
    ///
    /// # Panics
    ///
    /// If the request type is `None`, as the C++ `NOTREACHED()` does.
    fn is_response_complete(&mut self) -> bool {
        match self.request_details.virtual_card_enrollment_request_type {
            VirtualCardEnrollmentRequestType::Enroll => {
                self.enroll_result.as_deref() == Some("ENROLL_SUCCESS")
            }
            VirtualCardEnrollmentRequestType::Unenroll => true,
            VirtualCardEnrollmentRequestType::None => {
                panic!("the request type of an enrollment request is set");
            }
        }
    }

    /// `UpdateVirtualCardEnrollmentRequest::RespondToDelegate`.
    fn respond_to_delegate(&mut self, result: PaymentsRpcResult) {
        if let Some(callback) = self.callback.take() {
            callback(result);
        }
    }

    /// `UpdateVirtualCardEnrollmentRequest::GetHistogramName`.
    ///
    /// # Panics
    ///
    /// For every type except enroll, as the C++ `NOTREACHED()` does.
    fn get_histogram_name(&self) -> String {
        match self.request_details.virtual_card_enrollment_request_type {
            VirtualCardEnrollmentRequestType::Enroll => {
                "UpdateVirtualCardEnrollment_Enroll".to_string()
            }
            _ => panic!("the histogram name is only for enroll requests"),
        }
    }

    /// `UpdateVirtualCardEnrollmentRequest::GetTimeout`.
    fn get_timeout(&self) -> Option<TimeDelta> {
        if self.request_details.virtual_card_enrollment_request_type
            != VirtualCardEnrollmentRequestType::Enroll
        {
            return None;
        }
        Some(TimeDelta::from_millis(
            VCN_ENROLL_REQUEST_TIMEOUT_MILLISECONDS,
        ))
    }

    /// The `chrome_major_version` that the constructor was given.
    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BILLING_CUSTOMER_NUMBER: i64 = 55667788;
    const INSTRUMENT_ID: i64 = 11223344;

    /// The parameters of the C++ `INSTANTIATE_TEST_SUITE_P`.
    fn parameters() -> Vec<(
        VirtualCardEnrollmentRequestType,
        VirtualCardEnrollmentSource,
    )> {
        let mut parameters = Vec::new();
        for request_type in [
            VirtualCardEnrollmentRequestType::Enroll,
            VirtualCardEnrollmentRequestType::Unenroll,
        ] {
            for source in [
                VirtualCardEnrollmentSource::Upstream,
                VirtualCardEnrollmentSource::Downstream,
                VirtualCardEnrollmentSource::SettingsPage,
            ] {
                parameters.push((request_type, source));
            }
        }
        parameters
    }

    fn create_request(
        request_type: VirtualCardEnrollmentRequestType,
        source: VirtualCardEnrollmentSource,
    ) -> UpdateVirtualCardEnrollmentRequest {
        let mut details = UpdateVirtualCardEnrollmentRequestDetails {
            virtual_card_enrollment_request_type: request_type,
            virtual_card_enrollment_source: source,
            billing_customer_number: BILLING_CUSTOMER_NUMBER,
            instrument_id: Some(INSTRUMENT_ID),
            vcn_context_token: None,
        };
        // The context token is only populated for enroll requests.
        if request_type == VirtualCardEnrollmentRequestType::Enroll {
            details.vcn_context_token = Some("token".to_string());
        }
        // The C++ test does not check the Chrome major version.
        UpdateVirtualCardEnrollmentRequest::new(details, 0, Box::new(|_| {}))
    }

    fn parse(text: &str) -> Dict {
        match Value::from_json(text) {
            Some(Value::Dict(dict)) => dict,
            other => panic!("the test JSON is a dictionary, got {other:?}"),
        }
    }

    #[test]
    fn get_request_content() {
        for (request_type, source) in parameters() {
            let mut request = create_request(request_type, source);
            let content = request.get_request_content();
            assert!(!content.is_empty());

            if request_type == VirtualCardEnrollmentRequestType::Enroll {
                assert_eq!(
                    request.get_request_url_path(),
                    "payments/apis/virtualcardservice/enroll"
                );
                assert!(content.contains("billable_service"));
                assert!(content.contains("channel_type"));
                assert!(content.contains("external_customer_id"));
                assert!(content.contains("virtual_card_enrollment_flow"));
                assert!(content.contains("instrument_id"));
                assert!(content.contains("context_token"));
                let (billable_service_number, channel_type) = match source {
                    VirtualCardEnrollmentSource::Downstream
                    | VirtualCardEnrollmentSource::SettingsPage => (
                        UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
                        "CHROME_DOWNSTREAM",
                    ),
                    VirtualCardEnrollmentSource::Upstream => (
                        UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
                        "CHROME_UPSTREAM",
                    ),
                    VirtualCardEnrollmentSource::None => {
                        panic!("the test has a source")
                    }
                };
                assert!(content.contains(&billable_service_number.to_string()));
                assert!(content.contains(channel_type));
                continue;
            }

            // Unenroll is only available from the settings page.
            if source == VirtualCardEnrollmentSource::SettingsPage {
                assert_eq!(
                    request.get_request_url_path(),
                    "payments/apis/virtualcardservice/unenroll"
                );
                assert!(content.contains("billable_service"));
                assert!(content.contains("external_customer_id"));
                assert!(content.contains("instrument_id"));
                assert!(
                    content.contains(&UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER.to_string())
                );
            }
        }
    }

    #[test]
    fn parse_response() {
        for (request_type, source) in parameters() {
            let mut request = create_request(request_type, source);
            if request_type == VirtualCardEnrollmentRequestType::Enroll {
                request.parse_response(&parse("{ \"enroll_result\": \"ENROLL_SUCCESS\" }"));
                assert!(request.is_response_complete());
                continue;
            }
            // Unenroll is only available from the settings page.
            if source == VirtualCardEnrollmentSource::SettingsPage {
                request.parse_response(&parse("{}"));
                assert!(request.is_response_complete());
            }
        }
    }

    #[test]
    fn enroll_has_timeout_when_flag_set() {
        for (request_type, source) in parameters() {
            let request = create_request(request_type, source);
            if request_type == VirtualCardEnrollmentRequestType::Enroll {
                assert_eq!(request.get_timeout(), Some(TimeDelta::from_millis(6500)));
            } else {
                // Currently only enroll has a client-side timeout set.
                assert_eq!(request.get_timeout(), None);
            }
        }
    }
}
