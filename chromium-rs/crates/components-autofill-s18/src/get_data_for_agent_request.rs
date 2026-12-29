// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/get_data_for_agent_request.h`
//! and `.cc`: the request that exchanges an opaque token for card data, for an
//! agent. The tests of `get_data_for_agent_request_unittest.cc` are ported
//! in the test module of this file.

use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    PaymentsRequest, UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::{
    GetDataForAgentRequestDetails, GetDataForAgentResponseDetails,
};

/// The URL path of the request.
const GET_DATA_FOR_AGENT_REQUEST_PATH: &str =
    "payments/apis-secure/chromepaymentsservice/getdataforagent";

/// `GetDataForAgentRequest::GetDataForAgentCallback`.
pub type GetDataForAgentCallback =
    Box<dyn FnOnce(PaymentsRpcResult, &GetDataForAgentResponseDetails)>;

/// `CreateResponseDetails`. Returns `None` unless the card number is
/// non-empty, the month is in 1..=12 and the year is positive. The CVC is
/// optional.
fn create_response_details(
    card_number: Option<&str>,
    cvc: Option<&str>,
    expiration_month: Option<i32>,
    expiration_year: Option<i32>,
) -> Option<GetDataForAgentResponseDetails> {
    let card_number = card_number.filter(|number| !number.is_empty())?;
    let expiration_month = expiration_month.filter(|month| (1..=12).contains(month))?;
    let expiration_year = expiration_year.filter(|year| *year > 0)?;
    Some(GetDataForAgentResponseDetails {
        card_number: card_number.to_owned(),
        cvc: cvc.unwrap_or("").to_owned(),
        expiration_month,
        expiration_year,
    })
}

/// `ParsePaymentToken`. The token is an RFC 8259 JSON dictionary.
fn parse_payment_token(payment_token: &str) -> Option<GetDataForAgentResponseDetails> {
    let Value::Dict(token) = Value::from_json(payment_token)? else {
        return None;
    };
    let details = token.get("paymentMethodDetails").and_then(Value::as_dict)?;
    create_response_details(
        details.get("pan").and_then(Value::as_str),
        details.get("cvc").and_then(Value::as_str),
        details.get("expirationMonth").and_then(Value::as_int),
        details.get("expirationYear").and_then(Value::as_int),
    )
}

/// `ParseAgenticPaymentCredentials`.
fn parse_agentic_payment_credentials(credentials: &Dict) -> Option<GetDataForAgentResponseDetails> {
    create_response_details(
        credentials.get("token").and_then(Value::as_str),
        credentials.get("cvv").and_then(Value::as_str),
        credentials.get("expiration_month").and_then(Value::as_int),
        credentials.get("expiration_year").and_then(Value::as_int),
    )
}

/// `GetDataForAgentRequest`.
pub struct GetDataForAgentRequest {
    request_details: GetDataForAgentRequestDetails,
    /// The request does not send the Chrome user context, so this is only
    /// needed to implement the trait.
    chrome_major_version: i32,
    callback: Option<GetDataForAgentCallback>,
    response_details: GetDataForAgentResponseDetails,
}

impl GetDataForAgentRequest {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        request_details: GetDataForAgentRequestDetails,
        chrome_major_version: i32,
        callback: GetDataForAgentCallback,
    ) -> Self {
        Self {
            request_details,
            chrome_major_version,
            callback: Some(callback),
            response_details: GetDataForAgentResponseDetails::default(),
        }
    }
}

impl PaymentsRequest for GetDataForAgentRequest {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        GET_DATA_FOR_AGENT_REQUEST_PATH.to_owned()
    }

    /// `GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/json".to_owned()
    }

    /// `GetRequestContent`. The body holds the opaque token, which grants
    /// access to the card, so the caller must not log it.
    fn get_request_content(&mut self) -> String {
        let mut context = Dict::new();
        context.insert(
            "language_code".to_owned(),
            Value::from(self.request_details.app_locale.tag_string()),
        );
        context.insert(
            "billable_service".to_owned(),
            Value::Int(UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );

        let mut request_dict = Dict::new();
        request_dict.insert(
            "encrypted_token".to_owned(),
            Value::from(self.request_details.opaque_token.as_str()),
        );
        request_dict.insert("context".to_owned(), Value::Dict(context));
        Value::Dict(request_dict).to_json()
    }

    /// `ParseResponse`. The server sets either `payment_token` or
    /// `agentic_payment_credentials`. A response that does not parse leaves
    /// the stored details unchanged.
    fn parse_response(&mut self, response: &Dict) {
        let details =
            if let Some(payment_token) = response.get("payment_token").and_then(Value::as_str) {
                parse_payment_token(payment_token)
            } else if let Some(credentials) = response
                .get("agentic_payment_credentials")
                .and_then(Value::as_dict)
            {
                parse_agentic_payment_credentials(credentials)
            } else {
                None
            };
        if let Some(details) = details {
            self.response_details = details;
        }
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        !self.response_details.card_number.is_empty()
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
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use components_autofill_s12::payments_request_details::get_known_language_tag;

    const PAYMENT_TOKEN: &str = r#"{"paymentMethod":"CARD","paymentMethodDetails":{"pan":"4111111111111111","cvc":"123","expirationMonth":12,"expirationYear":2030,"authMethod":"PAN_ONLY"}}"#;
    const MOCK_PAYMENT_TOKEN: &str = r#"{"paymentMethod":"CARD","paymentMethodDetails":{"pan":"371449635398431","cvc":"2817","expirationMonth":12,"expirationYear":2030,"authMethod":"PAN_ONLY"}}"#;

    /// The result and details that the callback received, if it ran.
    type Received = Rc<RefCell<Option<(PaymentsRpcResult, GetDataForAgentResponseDetails)>>>;

    fn request() -> (GetDataForAgentRequest, Received) {
        let details = GetDataForAgentRequestDetails {
            opaque_token: "OPAQUE_TOKEN".to_owned(),
            app_locale: get_known_language_tag("en-US"),
        };
        let received: Received = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&received);
        let request = GetDataForAgentRequest::new(
            details,
            0,
            Box::new(move |result, response| {
                *sink.borrow_mut() = Some((result, response.clone()));
            }),
        );
        (request, received)
    }

    /// Responds with `Success` and returns the details that were passed to
    /// the callback.
    fn respond_and_get_details(
        request: &mut GetDataForAgentRequest,
        received: &Received,
    ) -> GetDataForAgentResponseDetails {
        request.respond_to_delegate(PaymentsRpcResult::Success);
        let (result, details) = received.borrow_mut().take().expect("the callback ran");
        assert_eq!(result, PaymentsRpcResult::Success);
        details
    }

    fn dict_with(key: &str, value: Value) -> Dict {
        let mut dict = Dict::new();
        dict.insert(key.to_owned(), value);
        dict
    }

    fn payment_token_response(token: &str) -> Dict {
        let mut response = Dict::new();
        response.insert("payment_token".to_owned(), Value::from(token));
        response.insert(
            "mock_payment_token".to_owned(),
            Value::from(MOCK_PAYMENT_TOKEN),
        );
        response
    }

    #[test]
    fn get_request_url_path() {
        let (mut request, _) = request();
        assert_eq!(
            request.get_request_url_path(),
            "payments/apis-secure/chromepaymentsservice/getdataforagent"
        );
    }

    #[test]
    fn get_request_content_type() {
        let (mut request, _) = request();
        assert_eq!(request.get_request_content_type(), "application/json");
    }

    #[test]
    fn get_request_content() {
        let (mut request, _) = request();
        let content =
            Value::from_json(&request.get_request_content()).expect("the content is JSON");
        let mut context = Dict::new();
        context.insert("language_code".to_owned(), Value::from("en-US"));
        context.insert(
            "billable_service".to_owned(),
            Value::Int(UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );
        let mut expected = Dict::new();
        expected.insert("encrypted_token".to_owned(), Value::from("OPAQUE_TOKEN"));
        expected.insert("context".to_owned(), Value::Dict(context));
        assert_eq!(content, Value::Dict(expected));
    }

    #[test]
    fn is_response_complete_parse_response_not_called() {
        let (mut request, _) = request();
        assert!(!request.is_response_complete());
    }

    #[test]
    fn parses_payment_token() {
        let (mut request, received) = request();
        request.parse_response(&payment_token_response(PAYMENT_TOKEN));
        assert!(request.is_response_complete());
        let details = respond_and_get_details(&mut request, &received);
        assert_eq!(details.card_number, "4111111111111111");
        assert_eq!(details.cvc, "123");
        assert_eq!(details.expiration_month, 12);
        assert_eq!(details.expiration_year, 2030);
    }

    #[test]
    fn ignores_mock_payment_token() {
        let (mut request, _) = request();
        request.parse_response(&payment_token_response(
            "0c6f2a52-7b1e-4c55-9d0b-5c7f0f6b3b0e",
        ));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn parses_agentic_payment_credentials() {
        let (mut request, received) = request();
        let mut credentials = Dict::new();
        credentials.insert("token".to_owned(), Value::from("5555555555554444"));
        credentials.insert("cvv".to_owned(), Value::from("456"));
        credentials.insert("expiration_month".to_owned(), Value::Int(7));
        credentials.insert("expiration_year".to_owned(), Value::Int(2031));
        request.parse_response(&dict_with(
            "agentic_payment_credentials",
            Value::Dict(credentials),
        ));
        assert!(request.is_response_complete());
        let details = respond_and_get_details(&mut request, &received);
        assert_eq!(details.card_number, "5555555555554444");
        assert_eq!(details.cvc, "456");
        assert_eq!(details.expiration_month, 7);
        assert_eq!(details.expiration_year, 2031);
    }

    #[test]
    fn agentic_payment_credentials_without_token() {
        let (mut request, _) = request();
        let mut credentials = Dict::new();
        credentials.insert("cvv".to_owned(), Value::from("456"));
        credentials.insert("expiration_month".to_owned(), Value::Int(7));
        credentials.insert("expiration_year".to_owned(), Value::Int(2031));
        request.parse_response(&dict_with(
            "agentic_payment_credentials",
            Value::Dict(credentials),
        ));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn agentic_payment_credentials_with_invalid_expiration_month() {
        let (mut request, _) = request();
        let mut credentials = Dict::new();
        credentials.insert("token".to_owned(), Value::from("5555555555554444"));
        credentials.insert("cvv".to_owned(), Value::from("456"));
        credentials.insert("expiration_month".to_owned(), Value::Int(0));
        credentials.insert("expiration_year".to_owned(), Value::Int(2031));
        request.parse_response(&dict_with(
            "agentic_payment_credentials",
            Value::Dict(credentials),
        ));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn incomplete_without_expiration_year() {
        let (mut request, _) = request();
        request.parse_response(&dict_with(
            "payment_token",
            Value::from(
                r#"{"paymentMethodDetails":{"pan":"4111111111111111","cvc":"123","expirationMonth":12}}"#,
            ),
        ));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn incomplete_with_invalid_expiration_month() {
        let (mut request, _) = request();
        request.parse_response(&dict_with(
            "payment_token",
            Value::from(
                r#"{"paymentMethodDetails":{"pan":"4111111111111111","cvc":"123","expirationMonth":13,"expirationYear":2030}}"#,
            ),
        ));
        assert!(!request.is_response_complete());
    }

    #[test]
    fn accepts_missing_cvc() {
        let (mut request, received) = request();
        request.parse_response(&dict_with(
            "payment_token",
            Value::from(
                r#"{"paymentMethodDetails":{"pan":"4111111111111111","expirationMonth":12,"expirationYear":2030}}"#,
            ),
        ));
        assert!(request.is_response_complete());
        let details = respond_and_get_details(&mut request, &received);
        assert!(details.cvc.is_empty());
    }

    #[test]
    fn respond_to_delegate_passes_result() {
        let (mut request, received) = request();
        request.respond_to_delegate(PaymentsRpcResult::PermanentFailure);
        let (result, _) = received.borrow_mut().take().expect("the callback ran");
        assert_eq!(result, PaymentsRpcResult::PermanentFailure);
    }
}
