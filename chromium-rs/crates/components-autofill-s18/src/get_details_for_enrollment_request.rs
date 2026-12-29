// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/get_details_for_enrollment_request.h`
//! and `.cc`: the request that fetches the details of a virtual card enrollment.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_customer_context_dictionary, build_risk_dictionary, PaymentsRequest,
    UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER, UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::{
    GetDetailsForEnrollmentRequestDetails, GetDetailsForEnrollmentResponseDetails,
};
use components_autofill_s4::legal_message_line::{LegalMessageLine, MessageFormat};
use components_autofill_s4::virtual_card_enrollment_flow::VirtualCardEnrollmentSource;

/// The URL path of the request.
const GET_DETAILS_FOR_ENROLLMENT_REQUEST_PATH: &str =
    "payments/apis/virtualcardservice/getdetailsforenroll";

/// `OnceCallback<void(PaymentsRpcResult, const GetDetailsForEnrollmentResponseDetails&)>`.
pub type GetDetailsForEnrollmentCallback =
    Box<dyn FnOnce(PaymentsRpcResult, &GetDetailsForEnrollmentResponseDetails)>;

/// `GetDetailsForEnrollmentRequest`.
///
/// The legal messages are formatted by `formatter`. The C++ uses the ICU
/// message formatter, which is not in any crate yet, so it is taken as a trait.
pub struct GetDetailsForEnrollmentRequest<F: MessageFormat> {
    request_details: GetDetailsForEnrollmentRequestDetails,
    response_details: GetDetailsForEnrollmentResponseDetails,
    formatter: F,
    chrome_major_version: i32,
    callback: Option<GetDetailsForEnrollmentCallback>,
}

impl<F: MessageFormat> GetDetailsForEnrollmentRequest<F> {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        request_details: GetDetailsForEnrollmentRequestDetails,
        formatter: F,
        chrome_major_version: i32,
        callback: GetDetailsForEnrollmentCallback,
    ) -> Self {
        Self {
            request_details,
            response_details: GetDetailsForEnrollmentResponseDetails::default(),
            formatter,
            chrome_major_version,
            callback: Some(callback),
        }
    }

    /// The response that `ParseResponse` has read so far.
    pub fn response_details(&self) -> &GetDetailsForEnrollmentResponseDetails {
        &self.response_details
    }
}

impl<F: MessageFormat> PaymentsRequest for GetDetailsForEnrollmentRequest<F> {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        GET_DETAILS_FOR_ENROLLMENT_REQUEST_PATH.to_owned()
    }

    /// `GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/json".to_owned()
    }

    /// `GetRequestContent`.
    ///
    /// # Panics
    ///
    /// Panics if the source is `VirtualCardEnrollmentSource::None`, where the
    /// C++ reaches `NOTREACHED()`.
    fn get_request_content(&mut self) -> String {
        let mut request_dict = Dict::new();

        let mut context = Dict::new();
        context.insert(
            "language_code".to_owned(),
            Value::from(self.request_details.app_locale.tag_string()),
        );
        let billable_service_number = match self.request_details.source {
            VirtualCardEnrollmentSource::Upstream => UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
            VirtualCardEnrollmentSource::Downstream | VirtualCardEnrollmentSource::SettingsPage => {
                UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER
            }
            VirtualCardEnrollmentSource::None => panic!("NOTREACHED: no enrollment source"),
        };
        context.insert(
            "billable_service".to_owned(),
            Value::Int(billable_service_number),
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
            "instrument_id".to_owned(),
            Value::from(self.request_details.instrument_id.to_string()),
        );
        if !self.request_details.risk_data.is_empty() {
            request_dict.insert(
                "risk_data_encoded".to_owned(),
                Value::Dict(build_risk_dictionary(&self.request_details.risk_data)),
            );
        }

        let channel_type = match self.request_details.source {
            VirtualCardEnrollmentSource::Upstream => "CHROME_UPSTREAM",
            VirtualCardEnrollmentSource::Downstream | VirtualCardEnrollmentSource::SettingsPage => {
                "CHROME_DOWNSTREAM"
            }
            VirtualCardEnrollmentSource::None => panic!("NOTREACHED: no enrollment source"),
        };
        request_dict.insert("channel_type".to_owned(), Value::from(channel_type));

        // `base::WriteJson(request_dict).value_or("")`.
        Value::Dict(request_dict).to_json()
    }

    /// `ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        if let Some(google_legal_message) = response
            .get("google_legal_message")
            .and_then(Value::as_dict)
        {
            LegalMessageLine::parse(
                &self.formatter,
                google_legal_message,
                &mut self.response_details.google_legal_message,
                true,
            );
        }
        if let Some(external_legal_message) = response
            .get("external_legal_message")
            .and_then(Value::as_dict)
        {
            LegalMessageLine::parse(
                &self.formatter,
                external_legal_message,
                &mut self.response_details.issuer_legal_message,
                true,
            );
        }
        self.response_details.vcn_context_token = response
            .get("context_token")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        !self.response_details.vcn_context_token.is_empty()
            && !self.response_details.google_legal_message.is_empty()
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
        callback(result, &self.response_details);
    }

    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s12::payments_request_details::get_known_language_tag;

    /// A formatter that is not called by these tests: the legal messages in
    /// them are empty, so no line is formatted.
    struct NoFormatting;

    impl MessageFormat for NoFormatting {
        fn format_with_numbered_args(&self, _pattern: &str, _args: &[&str]) -> String {
            String::new()
        }
    }

    fn request(
        source: VirtualCardEnrollmentSource,
    ) -> GetDetailsForEnrollmentRequest<NoFormatting> {
        let details = GetDetailsForEnrollmentRequestDetails {
            instrument_id: 11_223_344,
            app_locale: get_known_language_tag("en"),
            billing_customer_number: 55_667_788,
            risk_data: "fake risk data".to_owned(),
            source,
        };
        GetDetailsForEnrollmentRequest::new(details, NoFormatting, 0, Box::new(|_, _| {}))
    }

    fn sources() -> [(VirtualCardEnrollmentSource, &'static str); 3] {
        [
            (VirtualCardEnrollmentSource::Upstream, "CHROME_UPSTREAM"),
            (VirtualCardEnrollmentSource::Downstream, "CHROME_DOWNSTREAM"),
            (
                VirtualCardEnrollmentSource::SettingsPage,
                "CHROME_DOWNSTREAM",
            ),
        ]
    }

    #[test]
    fn get_request_content() {
        for (source, channel_type) in sources() {
            let mut request = request(source);
            assert_eq!(
                request.get_request_url_path(),
                "payments/apis/virtualcardservice/getdetailsforenroll"
            );
            let content = request.get_request_content();
            assert!(!content.is_empty());
            assert!(content.contains("language_code"));
            assert!(content.contains("billable_service"));
            assert!(content.contains("external_customer_id"));
            assert!(content.contains("instrument_id"));
            assert!(content.contains("risk_data_encoded"));
            assert!(content.contains("channel_type"));
            assert!(content.contains(channel_type));
        }
    }

    #[test]
    fn parse_response() {
        let mut request = request(VirtualCardEnrollmentSource::Upstream);
        let response = Value::from_json(
            r#"{ "google_legal_message": {}, "external_legal_message": {}, "context_token": "some_token" }"#,
        )
        .expect("valid JSON");
        let Value::Dict(response) = response else {
            panic!("the response is a dictionary");
        };
        request.parse_response(&response);
        assert_eq!(request.response_details().vcn_context_token, "some_token");
        assert!(request.response_details().issuer_legal_message.is_empty());
        assert!(request.response_details().google_legal_message.is_empty());
        assert!(!request.is_response_complete());
    }
}
