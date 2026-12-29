// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/create_card_request.h`
//! and `.cc`: the request that uploads a credit card to Google Payments.
//!
//! The card is read through the public getters of `components-autofill-s10`
//! instead of `FormGroup::GetInfo`, which needs a `CreditCardDeps`.

use chromium_base::escape::escape_url_encoded_data;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::{
    build_address_dictionary, build_customer_context_dictionary, build_risk_dictionary,
    AutofillProfile, PaymentsRequest, UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
};
use components_autofill_s12::payments_request_details::{
    UploadCardRequestDetails, UploadCardSource,
};
use components_autofill_s7::payments_request_constants::UPLOAD_CARD_REQUEST_TIMEOUT;

/// The URL path of the request.
const CREATE_CARD_REQUEST_PATH: &str =
    "payments/apis-secure/chromepaymentsservice/createpaymentinstrument?s7e_suffix=chromewallet";

/// The body format when a CVC is sent. `%s` is the escaped JSON, the PAN and
/// the CVC, in that order.
fn request_format_with_cvc(json_request: &str, pan: &str, cvc: &str) -> String {
    format!(
        "requestContentType=application/json; charset=utf-8&request={json_request}&s7e_21_pan={pan}&s7e_13_cvc={cvc}"
    )
}

/// The body format when no CVC is sent.
fn request_format_without_cvc(json_request: &str, pan: &str) -> String {
    format!(
        "requestContentType=application/json; charset=utf-8&request={json_request}&s7e_21_pan={pan}"
    )
}

/// `OnceCallback<void(PaymentsRpcResult, const std::string&)>`.
pub type CreateCardCallback = Box<dyn FnOnce(PaymentsRpcResult, &str)>;

/// `CreateCardRequest`. `Profile` is the C++ `AutofillProfile`.
pub struct CreateCardRequest<Profile: AutofillProfile> {
    request_details: UploadCardRequestDetails<Profile>,
    contains_card_info: bool,
    instrument_id: String,
    chrome_major_version: i32,
    callback: Option<CreateCardCallback>,
}

impl<Profile: AutofillProfile> CreateCardRequest<Profile> {
    /// The constructor. `chrome_major_version` is the value of
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub fn new(
        request_details: UploadCardRequestDetails<Profile>,
        chrome_major_version: i32,
        callback: CreateCardCallback,
    ) -> Self {
        Self {
            request_details,
            contains_card_info: false,
            instrument_id: String::new(),
            chrome_major_version,
            callback: Some(callback),
        }
    }

    /// `GetInstrumentIdForTesting`.
    pub fn instrument_id_for_testing(&self) -> &str {
        &self.instrument_id
    }
}

impl<Profile: AutofillProfile> PaymentsRequest for CreateCardRequest<Profile> {
    /// `GetRequestUrlPath`.
    fn get_request_url_path(&mut self) -> String {
        CREATE_CARD_REQUEST_PATH.to_owned()
    }

    /// `GetRequestContentType`.
    fn get_request_content_type(&mut self) -> String {
        "application/x-www-form-urlencoded".to_owned()
    }

    /// `GetRequestContent`.
    ///
    /// # Panics
    ///
    /// Panics if more than one profile is set, which the C++ `CHECK_LE`
    /// forbids, and if the upload card source is not one this class handles,
    /// where the C++ reaches `NOTREACHED()`.
    fn get_request_content(&mut self) -> String {
        let app_locale = self.request_details.app_locale.tag_string();
        let card = &self.request_details.card;

        let mut request_dict = Dict::new();

        let mut context = Dict::new();
        context.insert("language_code".to_owned(), Value::from(app_locale));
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
            Value::Dict(self.build_chrome_user_context_with_full_sync(
                &self.request_details.client_behavior_signals,
                false,
            )),
        );

        request_dict.insert(
            "context_token".to_owned(),
            Value::from(String::from_utf16_lossy(
                &self.request_details.context_token,
            )),
        );
        if card.has_non_empty_valid_nickname() {
            request_dict.insert("nickname".to_owned(), Value::from(card.nickname()));
        }
        request_dict.insert(
            "risk_data_encoded".to_owned(),
            Value::Dict(build_risk_dictionary(&self.request_details.risk_data)),
        );

        let mut card_info = Dict::new();
        card_info.insert("pan".to_owned(), Value::from("__param:s7e_21_pan"));
        if !self.request_details.cvc.is_empty() {
            card_info.insert("cvc".to_owned(), Value::from("__param:s7e_13_cvc"));
        }
        // `StringToInt` of the formatted month and year: an unset date gives
        // 0 here, and the C++ leaves the key out when parsing fails.
        let expiration_month = card.expiration_month();
        if expiration_month != 0 {
            card_info.insert("expiration_month".to_owned(), Value::Int(expiration_month));
        }
        let expiration_year = card.expiration_year();
        if expiration_year != 0 {
            card_info.insert("expiration_year".to_owned(), Value::Int(expiration_year));
        }
        // `SetStringIfNotEmpty(card, CREDIT_CARD_NAME_FULL, ..., "cardholder_name")`.
        let cardholder_name = card.name_on_card();
        if !cardholder_name.is_empty() {
            card_info.insert("cardholder_name".to_owned(), Value::from(cardholder_name));
        }

        // The caller guarantees at most one profile, so the C++ `CHECK_LE`.
        assert!(
            self.request_details.profiles.len() <= 1,
            "CHECK_LE(profiles.size(), 1)"
        );
        if let Some(profile) = self.request_details.profiles.first() {
            card_info.insert(
                "address".to_owned(),
                Value::Dict(build_address_dictionary(profile, app_locale, true)),
            );
        }

        let upload_card_source = match self.request_details.upload_card_source {
            UploadCardSource::Unknown => "UNKNOWN_UPLOAD_CARD_SOURCE",
            UploadCardSource::UpstreamSaveAndFill => "UPSTREAM_SAVE_AND_FILL",
            // This class has not been integrated with other Upstream flows yet.
            _ => panic!("NOTREACHED: upload card source not handled by CreateCardRequest"),
        };
        card_info.insert(
            "upload_card_source".to_owned(),
            Value::from(upload_card_source),
        );
        request_dict.insert("card_info".to_owned(), Value::Dict(card_info));

        let pan = escape_url_encoded_data(card.number().as_bytes(), true);
        let json_request = Value::Dict(request_dict).to_json();
        let json_request = escape_url_encoded_data(json_request.as_bytes(), true);
        if self.request_details.cvc.is_empty() {
            request_format_without_cvc(&json_request, &pan)
        } else {
            let cvc = String::from_utf16_lossy(&self.request_details.cvc);
            let cvc = escape_url_encoded_data(cvc.as_bytes(), true);
            request_format_with_cvc(&json_request, &pan, &cvc)
        }
    }

    /// `ParseResponse`.
    fn parse_response(&mut self, response: &Dict) {
        if let Some(card_info) = response.get("card_info").and_then(Value::as_dict) {
            self.contains_card_info = true;
            if let Some(instrument_id) = card_info.get("instrument_id").and_then(Value::as_str) {
                self.instrument_id = instrument_id.to_owned();
            }
        }
    }

    /// `IsResponseComplete`.
    fn is_response_complete(&mut self) -> bool {
        self.contains_card_info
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
        callback(result, &self.instrument_id);
    }

    /// `GetHistogramName`.
    fn get_histogram_name(&self) -> String {
        "CreateCardRequest".to_owned()
    }

    /// `GetTimeout`.
    fn get_timeout(&self) -> Option<TimeDelta> {
        Some(UPLOAD_CARD_REQUEST_TIMEOUT)
    }

    fn chrome_major_version(&self) -> i32 {
        self.chrome_major_version
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    use chromium_base::feature::Feature;
    use chromium_base::time::Time;
    use components_autofill_s1::autofill_regexes::{RegexEngine, RegexPattern};
    use components_autofill_s10::credit_card::{CreditCardDeps, NameParts};
    use components_autofill_s10::resources::StringId;
    use components_autofill_s11::payments_request::{
        build_customer_context_dictionary, build_risk_dictionary,
        get_chrome_user_context_client_type, FormGroup,
        UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER,
    };
    use components_autofill_s12::payments_request_details::{
        get_known_language_tag, UploadCardRequestDetails,
    };
    use components_autofill_s2::data_model_util::{DataModelUtilDeps, MonthContext, MonthWidth};
    use components_autofill_s3::payments::client_behavior_constants::ClientBehaviorConstants;
    use components_autofill_s4::field_types::{FieldType, FieldTypeSet};
    use components_autofill_s5::credit_card_number_validation::CardNumberIcu;

    /// The fake of the libraries that the card class needs. The requests
    /// under test read only the card number, the nickname and the expiration,
    /// which need none of these. The fake gives GUIDs in order and returns
    /// empty or false answers for the rest.
    #[derive(Default)]
    struct FakeDeps {
        next_guid: AtomicU32,
    }

    impl RegexEngine for FakeDeps {
        fn compile(&self, _pattern: &str, _flags: u32) -> Option<Arc<dyn RegexPattern>> {
            None
        }
    }

    impl CardNumberIcu for FakeDeps {
        fn has_dash_property(&self, c: u32) -> bool {
            matches!(c, 0x002D | 0x2010..=0x2015 | 0x2212)
        }

        fn is_format_char(&self, c: u32) -> bool {
            matches!(c, 0x00AD | 0x200B | 0x200E | 0xFEFF)
        }

        fn char_digit_value(&self, c: u32) -> Option<u32> {
            match c {
                0x0030..=0x0039 => Some(c - 0x0030),
                _ => None,
            }
        }
    }

    impl DataModelUtilDeps for FakeDeps {
        fn is_enabled(&self, feature: &Feature) -> bool {
            feature.enabled_by_default
        }

        fn month_names(
            &self,
            _locale: &str,
            _context: MonthContext,
            _width: MonthWidth,
        ) -> Option<Vec<String>> {
            None
        }

        fn find_ignoring_case_and_accents(
            &self,
            _pattern: &str,
            _text: &str,
        ) -> Option<(usize, usize)> {
            None
        }
    }

    impl CreditCardDeps for FakeDeps {
        fn get_string(&self, _id: StringId) -> String {
            String::new()
        }

        fn get_string_f(&self, _id: StringId, _subs: &[String]) -> String {
            String::new()
        }

        fn random_uuid(&self) -> String {
            let n = self.next_guid.fetch_add(1, Ordering::Relaxed) + 1;
            format!("00000000-0000-4000-8000-{n:012}")
        }

        fn record_histogram_counts_1000(&self, _name: &str, _sample: i64) {}

        fn split_name(&self, name: &str) -> NameParts {
            let mut words = name.splitn(2, ' ');
            NameParts {
                given: words.next().unwrap_or_default().to_string(),
                middle: String::new(),
                family: words.next().unwrap_or_default().to_string(),
            }
        }

        fn is_valid_credit_card_expiration_date(&self, _year: i32, month: i32, _now: Time) -> bool {
            (1..=12).contains(&month)
        }

        fn is_valid_credit_card_expiration_year(&self, year: i32, _now: Time) -> bool {
            year > 0
        }

        fn form_group_get_matching_types(
            &self,
            _text: &str,
            _app_locale: Option<&str>,
            _matching_types: &mut FieldTypeSet,
        ) {
        }
    }

    /// A profile with the values of the C++ `test::GetFullProfile`, for the
    /// fields that the address dictionary reads.
    #[derive(Clone, Debug, Default)]
    struct FakeProfile;

    impl FakeProfile {
        fn value(field_type: FieldType) -> &'static str {
            match field_type {
                FieldType::NAME_FULL => "John H. Doe",
                FieldType::PHONE_HOME_WHOLE_NUMBER => "16502111111",
                FieldType::ADDRESS_HOME_LINE1 => "666 Erebus St.",
                FieldType::ADDRESS_HOME_LINE2 => "Apt 8",
                FieldType::ADDRESS_HOME_CITY => "Elysium",
                FieldType::ADDRESS_HOME_STATE => "CA",
                FieldType::ADDRESS_HOME_ZIP => "91111",
                FieldType::ADDRESS_HOME_COUNTRY => "US",
                _ => "",
            }
        }
    }

    impl FormGroup for FakeProfile {
        fn get_info(&self, field_type: FieldType, _app_locale: &str) -> Vec<u16> {
            Self::value(field_type).encode_utf16().collect()
        }
    }

    impl AutofillProfile for FakeProfile {
        fn get_raw_info(&self, field_type: FieldType) -> Vec<u16> {
            Self::value(field_type).encode_utf16().collect()
        }
    }

    #[derive(Clone, Copy)]
    struct CreateCardOptions {
        include_cvc: bool,
        include_nickname: bool,
        include_address: bool,
    }

    impl CreateCardOptions {
        fn new() -> Self {
            Self {
                include_cvc: true,
                include_nickname: true,
                include_address: true,
            }
        }

        fn with_cvc_in_request(mut self, b: bool) -> Self {
            self.include_cvc = b;
            self
        }

        fn with_nickname_in_request(mut self, b: bool) -> Self {
            self.include_nickname = b;
            self
        }

        fn with_address_in_request(mut self, b: bool) -> Self {
            self.include_address = b;
            self
        }
    }

    /// `BuildCreateCardRequest`. The C++ `test::GetCreditCard()` is replaced by
    /// a card with the same number, name and expiration date.
    fn build_create_card_request(option: CreateCardOptions) -> CreateCardRequest<FakeProfile> {
        let deps = FakeDeps::default();
        let mut request_details: UploadCardRequestDetails<FakeProfile> =
            UploadCardRequestDetails::new(&deps);
        request_details.billing_customer_number = 111_122_223_333;
        request_details.card.set_number(&deps, "4111111111111111");
        request_details
            .card
            .set_raw_info(&deps, FieldType::CREDIT_CARD_NAME_FULL, "Test User");
        request_details.card.set_expiration_month(12);
        request_details.card.set_expiration_year(2030);
        if option.include_cvc {
            request_details.cvc = "123".encode_utf16().collect();
        }
        if option.include_nickname {
            request_details.card.set_nickname("some nickname");
        }
        request_details.client_behavior_signals = vec![ClientBehaviorConstants::OfferingToSaveCvc];
        request_details.context_token = "some context token".encode_utf16().collect();
        request_details.risk_data = "some risk data".to_owned();
        request_details.app_locale = get_known_language_tag("en");
        if option.include_address {
            request_details.profiles.push(FakeProfile);
        }
        request_details.upload_card_source = UploadCardSource::UpstreamSaveAndFill;

        CreateCardRequest::new(request_details, 0, Box::new(|_result, _id| {}))
    }

    #[test]
    fn get_request_url_path() {
        let mut request = build_create_card_request(CreateCardOptions::new());

        assert_eq!(
            request.get_request_url_path(),
            "payments/apis-secure/chromepaymentsservice/\
             createpaymentinstrument?s7e_suffix=chromewallet"
        );
    }

    #[test]
    fn no_cvc_in_request_if_not_provided() {
        let mut request =
            build_create_card_request(CreateCardOptions::new().with_cvc_in_request(false));
        let content = request.get_request_content();

        assert!(!content.is_empty());
        // The encrypted_cvc and s7e_13_cvc parameters are not included.
        assert!(!content.contains("encrypted_cvc"));
        assert!(!content.contains("__param:s7e_13_cvc"));
        assert!(!content.contains("&s7e_13_cvc="));
    }

    #[test]
    fn no_nickname_in_request_if_nickname_not_provided() {
        let mut request =
            build_create_card_request(CreateCardOptions::new().with_nickname_in_request(false));

        // The card nickname was not set.
        assert!(!request.get_request_content().contains("nickname"));
    }

    #[test]
    fn no_address_in_request_if_address_not_provided() {
        let mut request =
            build_create_card_request(CreateCardOptions::new().with_address_in_request(false));

        // The address was not set.
        assert!(!request.get_request_content().contains("address"));
    }

    #[test]
    fn get_request_content_contains_expected_data() {
        let mut request = build_create_card_request(CreateCardOptions::new());

        let signals: Vec<Value> = vec![Value::Int(
            ClientBehaviorConstants::OfferingToSaveCvc as i32,
        )];
        let mut context = Dict::new();
        context.insert(
            "billable_service".to_owned(),
            Value::Int(UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER),
        );
        context.insert(
            "customer_context".to_owned(),
            Value::Dict(build_customer_context_dictionary(111_122_223_333)),
        );
        context.insert("language_code".to_owned(), Value::from("en"));
        let mut chrome_user_context = Dict::new();
        chrome_user_context.insert("client_behavior_signals".to_owned(), Value::List(signals));
        chrome_user_context.insert("full_sync_enabled".to_owned(), Value::Bool(false));
        chrome_user_context.insert("chrome_major_version".to_owned(), Value::Int(0));
        chrome_user_context.insert(
            "client_type".to_owned(),
            Value::Int(get_chrome_user_context_client_type() as i32),
        );
        let mut card_info = Dict::new();
        card_info.insert("pan".to_owned(), Value::from("__param:s7e_21_pan"));
        card_info.insert("cvc".to_owned(), Value::from("__param:s7e_13_cvc"));
        card_info.insert("expiration_month".to_owned(), Value::Int(12));
        card_info.insert("expiration_year".to_owned(), Value::Int(2030));
        card_info.insert("cardholder_name".to_owned(), Value::from("Test User"));
        let mut postal_address = Dict::new();
        postal_address.insert(
            "address_line".to_owned(),
            Value::List(vec![Value::from("666 Erebus St."), Value::from("Apt 8")]),
        );
        postal_address.insert("administrative_area_name".to_owned(), Value::from("CA"));
        postal_address.insert("country_name_code".to_owned(), Value::from("US"));
        postal_address.insert("locality_name".to_owned(), Value::from("Elysium"));
        postal_address.insert("postal_code_number".to_owned(), Value::from("91111"));
        postal_address.insert("recipient_name".to_owned(), Value::from("John H. Doe"));
        let mut address = Dict::new();
        address.insert("phone_number".to_owned(), Value::from("16502111111"));
        address.insert("postal_address".to_owned(), Value::Dict(postal_address));
        card_info.insert("address".to_owned(), Value::Dict(address));
        card_info.insert(
            "upload_card_source".to_owned(),
            Value::from("UPSTREAM_SAVE_AND_FILL"),
        );
        let mut json_dict = Dict::new();
        json_dict.insert("context".to_owned(), Value::Dict(context));
        json_dict.insert(
            "chrome_user_context".to_owned(),
            Value::Dict(chrome_user_context),
        );
        json_dict.insert(
            "context_token".to_owned(),
            Value::from("some context token"),
        );
        json_dict.insert(
            "risk_data_encoded".to_owned(),
            Value::Dict(build_risk_dictionary("some risk data")),
        );
        json_dict.insert("nickname".to_owned(), Value::from("some nickname"));
        json_dict.insert("card_info".to_owned(), Value::Dict(card_info));
        let expected_json_content = Value::Dict(json_dict).to_json();

        let expected_request_content = format!(
            "requestContentType=application/json; charset=utf-8&request={}&s7e_21_pan={}&s7e_13_cvc={}",
            escape_url_encoded_data(expected_json_content.as_bytes(), true),
            escape_url_encoded_data(b"4111111111111111", true),
            escape_url_encoded_data(b"123", true),
        );

        assert_eq!(request.get_request_content(), expected_request_content);
    }

    #[test]
    fn get_timeout() {
        let request = build_create_card_request(CreateCardOptions::new());

        assert_eq!(request.get_timeout(), Some(UPLOAD_CARD_REQUEST_TIMEOUT));
    }

    #[test]
    fn parse_response() {
        let mut request = build_create_card_request(CreateCardOptions::new());

        let mut card_info = Dict::new();
        card_info.insert("instrument_id".to_owned(), Value::from("11223344"));
        let mut response = Dict::new();
        response.insert("card_info".to_owned(), Value::Dict(card_info));

        request.parse_response(&response);

        assert_eq!(request.instrument_id_for_testing(), "11223344");
        assert!(request.is_response_complete());
    }

    #[test]
    fn parse_response_missing_card_info() {
        let mut request = build_create_card_request(CreateCardOptions::new());

        request.parse_response(&Dict::new());

        assert!(!request.is_response_complete());
    }
}
