// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/payments_request.h`
//! and `.cc`: the base of the Payments request types.
//!
//! `PaymentsRequest` is a trait. The C++ constructor check is
//! [`check_timeout_has_histogram_name`], which a subclass calls at the end of
//! its constructor, since a trait cannot run code when it is made.
//!
//! The fields and profile data of the C++ `AutofillProfile`, `FormGroup` and
//! `CreditCard` classes are in the traits [`FormGroup`], [`AutofillProfile`]
//! and [`CreditCard`], because those classes are in no crate yet.
//!
//! `base::i18n::LanguageTag` is a BCP 47 tag, given as `&str`.
//!
//! The Linux branch of `GetChromeUserContextClientType` is the one ported. The
//! other branches are for other systems.

use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, List, Value};
use components_autofill_s3::payments::client_behavior_constants::ClientBehaviorConstants;
use components_autofill_s4::field_types::FieldType;

use crate::payments_autofill_client::PaymentsRpcResult;

/// `kUnmaskPaymentMethodBillableServiceNumber`.
pub const UNMASK_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER: i32 = 70154;
/// `kUploadPaymentMethodBillableServiceNumber`.
pub const UPLOAD_PAYMENT_METHOD_BILLABLE_SERVICE_NUMBER: i32 = 70073;
/// `kMigrateCardsBillableServiceNumber`.
pub const MIGRATE_CARDS_BILLABLE_SERVICE_NUMBER: i32 = 70264;
/// `kWalletPassBillableServiceNumber`.
pub const WALLET_PASS_BILLABLE_SERVICE_NUMBER: i32 = 70758;

/// `PaymentsRequest::kRecipientName`.
pub const RECIPIENT_NAME: &str = "recipient_name";
/// `PaymentsRequest::kPhoneNumber`.
pub const PHONE_NUMBER: &str = "phone_number";

/// The `FormGroup` that the payments requests read: `GetInfo`, which returns
/// the value of a field in the locale, as UTF-16.
pub trait FormGroup {
    /// `FormGroup::GetInfo`.
    fn get_info(&self, field_type: FieldType, app_locale: &str) -> Vec<u16>;
}

/// The `AutofillProfile` that the payments requests read.
pub trait AutofillProfile: FormGroup {
    /// `AutofillProfile::GetRawInfo`, which returns the stored value without
    /// formatting. It is used for the country code.
    fn get_raw_info(&self, field_type: FieldType) -> Vec<u16>;
}

/// The `CreditCard` that the payments requests read.
pub trait CreditCard: FormGroup {
    /// `CreditCard::guid`.
    fn guid(&self) -> &str;
    /// `CreditCard::nickname`, as UTF-16.
    fn nickname(&self) -> &[u16];
    /// `CreditCard::HasNonEmptyValidNickname`.
    fn has_non_empty_valid_nickname(&self) -> bool;
}

/// `PaymentsRequest::ClientType`: the client types of the ChromeUserContext
/// enum in the Payments proto. The numbers must stay the same as that enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ClientType {
    /// `kUnknown`.
    Unknown = 0,
    /// `kWindows`.
    Windows = 1,
    /// `kMac`.
    Mac = 2,
    /// `kLinux`.
    Linux = 3,
    /// `kChromeOs`.
    ChromeOs = 4,
    /// `kClank`.
    Clank = 5,
    /// `kBling`.
    Bling = 6,
}

impl ClientType {
    /// `kMaxValue`: the last client type, which is `kBling`.
    pub const MAX_VALUE: ClientType = ClientType::Bling;
}

/// `PaymentsRequest`: a request to the Payments server.
pub trait PaymentsRequest {
    /// Returns the URL path for this type of request.
    fn get_request_url_path(&mut self) -> String;
    /// Returns the content type that should be used in the HTTP request.
    fn get_request_content_type(&mut self) -> String;
    /// Returns the content that should be provided in the HTTP request.
    fn get_request_content(&mut self) -> String;
    /// Parses the required elements of the HTTP response.
    fn parse_response(&mut self, response: &Dict);
    /// Returns true if all of the required elements were successfully retrieved
    /// by a call to `parse_response`.
    fn is_response_complete(&mut self) -> bool;
    /// Invokes the appropriate callback in the delegate based on what type of
    /// request this is. Callers must not use the request after this call.
    fn respond_to_delegate(&mut self, result: PaymentsRpcResult);

    /// `chrome_major_version`: `version_info::GetMajorVersionNumberAsInt()`.
    /// No crate has the version of the build, so the implementor supplies it.
    fn chrome_major_version(&self) -> i32;

    /// Returns true if the response indicates that we received an error that is
    /// retryable. If this returns true, the result of the request will be
    /// `TryAgainFailure`. An implementor that overrides this must still call
    /// this default.
    fn is_retryable_failure(&self, error_code: &str) -> bool {
        error_code.eq_ignore_ascii_case("internal")
    }

    /// Returns the name of the request that should be recorded in histograms.
    /// The default is an empty string.
    fn get_histogram_name(&self) -> String {
        String::new()
    }

    /// Returns the client-side timeout that should be set on the network
    /// request, if any. The default has no client-side timeout.
    fn get_timeout(&self) -> Option<TimeDelta> {
        None
    }

    /// `PaymentsRequest::BuildChromeUserContext()`.
    fn build_chrome_user_context(&self) -> Dict {
        self.build_chrome_user_context_with_full_sync(&[], false)
    }

    /// `PaymentsRequest::BuildChromeUserContext(client_behavior_signals)`.
    fn build_chrome_user_context_with_signals(
        &self,
        client_behavior_signals: &[ClientBehaviorConstants],
    ) -> Dict {
        self.build_chrome_user_context_with_full_sync(client_behavior_signals, false)
    }

    /// `PaymentsRequest::BuildChromeUserContext(client_behavior_signals,
    /// full_sync_enabled)`.
    fn build_chrome_user_context_with_full_sync(
        &self,
        client_behavior_signals: &[ClientBehaviorConstants],
        full_sync_enabled: bool,
    ) -> Dict {
        let mut chrome_user_context = Dict::new();
        // Set client type and major version metadata.
        chrome_user_context.insert(
            "client_type".to_string(),
            Value::Int(get_chrome_user_context_client_type() as i32),
        );
        chrome_user_context.insert(
            "chrome_major_version".to_string(),
            Value::Int(self.chrome_major_version()),
        );
        // Set client behavior signals, if they exist.
        if !client_behavior_signals.is_empty() {
            let mut signals: Vec<i32> = client_behavior_signals
                .iter()
                .map(|signal| *signal as i32)
                .collect();
            // `std::ranges::sort` on the values, which are all integers.
            signals.sort_unstable();
            let active_client_signals: List = signals.into_iter().map(Value::Int).collect();
            chrome_user_context.insert(
                "client_behavior_signals".to_string(),
                Value::List(active_client_signals),
            );
        }
        // Set full sync vs. Butter sync status. Note that this value is being
        // deprecated and may not be trustworthy in new code.
        chrome_user_context.insert(
            "full_sync_enabled".to_string(),
            Value::Bool(full_sync_enabled),
        );
        chrome_user_context
    }
}

/// `PaymentsRequest::PaymentsRequest()`: the check of the constructor. A
/// request with a client-side timeout must name its histogram.
///
/// # Panics
/// If `request.get_timeout()` has a value and `get_histogram_name()` is empty.
/// The C++ `CHECK` does the same.
pub fn check_timeout_has_histogram_name<R: PaymentsRequest + ?Sized>(request: &R) {
    if request.get_timeout().is_some() {
        assert!(
            !request.get_histogram_name().is_empty(),
            "If a PaymentsRequest subclass sets a client-side timeout, it must also provide a \
             GetHistogram implementation."
        );
    }
}

/// `PaymentsRequest::BuildRiskDictionary`. The Linux branch: browser
/// fingerprinting, encoded in BASE_64.
pub fn build_risk_dictionary(encoded_risk_data: &str) -> Dict {
    let mut risk_data = Dict::new();
    risk_data.insert(
        "message_type".to_string(),
        Value::from("BROWSER_NATIVE_FINGERPRINTING"),
    );
    risk_data.insert("encoding_type".to_string(), Value::from("BASE_64"));
    risk_data.insert("value".to_string(), Value::from(encoded_risk_data));
    risk_data
}

/// `PaymentsRequest::BuildCustomerContextDictionary`.
pub fn build_customer_context_dictionary(external_customer_id: i64) -> Dict {
    let mut customer_context = Dict::new();
    customer_context.insert(
        "external_customer_id".to_string(),
        Value::from(external_customer_id.to_string()),
    );
    customer_context
}

/// `PaymentsRequest::BuildAddressDictionary`.
pub fn build_address_dictionary<P: AutofillProfile + ?Sized>(
    profile: &P,
    app_locale: &str,
    include_non_location_data: bool,
) -> Dict {
    let mut postal_address = Dict::new();
    if include_non_location_data {
        set_string_if_not_empty(
            profile,
            FieldType::NAME_FULL,
            app_locale,
            RECIPIENT_NAME,
            &mut postal_address,
        );
    }

    let mut address_lines: List = Vec::new();
    append_string_if_not_empty(
        profile,
        FieldType::ADDRESS_HOME_LINE1,
        app_locale,
        &mut address_lines,
    );
    append_string_if_not_empty(
        profile,
        FieldType::ADDRESS_HOME_LINE2,
        app_locale,
        &mut address_lines,
    );
    append_string_if_not_empty(
        profile,
        FieldType::ADDRESS_HOME_LINE3,
        app_locale,
        &mut address_lines,
    );
    if !address_lines.is_empty() {
        postal_address.insert("address_line".to_string(), Value::List(address_lines));
    }

    set_string_if_not_empty(
        profile,
        FieldType::ADDRESS_HOME_CITY,
        app_locale,
        "locality_name",
        &mut postal_address,
    );
    set_string_if_not_empty(
        profile,
        FieldType::ADDRESS_HOME_STATE,
        app_locale,
        "administrative_area_name",
        &mut postal_address,
    );
    set_string_if_not_empty(
        profile,
        FieldType::ADDRESS_HOME_ZIP,
        app_locale,
        "postal_code_number",
        &mut postal_address,
    );

    // Use GetRawInfo to get a country code instead of the country name.
    let country_code = profile.get_raw_info(FieldType::ADDRESS_HOME_COUNTRY);
    if !country_code.is_empty() {
        postal_address.insert(
            "country_name_code".to_string(),
            Value::from(utf16_to_utf8(&country_code)),
        );
    }

    let mut address = Dict::new();
    address.insert("postal_address".to_string(), Value::Dict(postal_address));

    if include_non_location_data {
        set_string_if_not_empty(
            profile,
            FieldType::PHONE_HOME_WHOLE_NUMBER,
            app_locale,
            PHONE_NUMBER,
            &mut address,
        );
    }
    address
}

/// `PaymentsRequest::BuildCreditCardDictionary`.
pub fn build_credit_card_dictionary<C: CreditCard + ?Sized>(
    credit_card: &C,
    app_locale: &str,
    pan_field_name: &str,
) -> Dict {
    let mut card = Dict::new();
    card.insert("unique_id".to_string(), Value::from(credit_card.guid()));

    let exp_month = credit_card.get_info(FieldType::CREDIT_CARD_EXP_MONTH, app_locale);
    let exp_year = credit_card.get_info(FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR, app_locale);
    if let Some(value) = string_to_int_utf16(&exp_month) {
        card.insert("expiration_month".to_string(), Value::Int(value));
    }
    if let Some(value) = string_to_int_utf16(&exp_year) {
        card.insert("expiration_year".to_string(), Value::Int(value));
    }

    set_string_if_not_empty(
        credit_card,
        FieldType::CREDIT_CARD_NAME_FULL,
        app_locale,
        "cardholder_name",
        &mut card,
    );

    if credit_card.has_non_empty_valid_nickname() {
        card.insert(
            "nickname".to_string(),
            Value::from(utf16_to_utf8(credit_card.nickname())),
        );
    }

    card.insert(
        "encrypted_pan".to_string(),
        Value::from(format!("__param:{pan_field_name}")),
    );
    card
}

/// `PaymentsRequest::AppendStringIfNotEmpty`.
pub fn append_string_if_not_empty<F: FormGroup + ?Sized>(
    form_group: &F,
    field_type: FieldType,
    app_locale: &str,
    list: &mut List,
) {
    let value = form_group.get_info(field_type, app_locale);
    if !value.is_empty() {
        list.push(Value::from(utf16_to_utf8(&value)));
    }
}

/// `PaymentsRequest::SetStringIfNotEmpty`.
pub fn set_string_if_not_empty<F: FormGroup + ?Sized>(
    form_group: &F,
    field_type: FieldType,
    app_locale: &str,
    path: &str,
    dictionary: &mut Dict,
) {
    let value = form_group.get_info(field_type, app_locale);
    if !value.is_empty() {
        dictionary.insert(path.to_string(), Value::from(utf16_to_utf8(&value)));
    }
}

/// `PaymentsRequest::ParseSupportedCardBinRangesString`. The input format is
/// `"1234,30000-55555,765"`: ranges separated by commas, and a range with one
/// number has the same start and end. A range that does not parse, that has
/// more than two numbers, or that starts after it ends is skipped.
pub fn parse_supported_card_bin_ranges_string(
    supported_card_bin_ranges_string: &str,
) -> Vec<(i32, i32)> {
    let mut supported_card_bin_ranges = Vec::new();
    for range_string in supported_card_bin_ranges_string.split(',') {
        let range_string = trim_ascii_whitespace(range_string);
        if range_string.is_empty() {
            continue;
        }
        let range: Vec<&str> = range_string.split('-').map(trim_ascii_whitespace).collect();
        if range.len() > 2 {
            continue;
        }
        let (Some(first), Some(last)) = (range.first(), range.last()) else {
            continue;
        };
        let (Some(start), Some(end)) = (
            chromium_base::strings::string_to_int::<i32>(first),
            chromium_base::strings::string_to_int::<i32>(last),
        ) else {
            continue;
        };
        if start < 0 || start > end {
            continue;
        }
        supported_card_bin_ranges.push((start, end));
    }
    supported_card_bin_ranges
}

/// `PaymentsRequest::GetChromeUserContextClientType`, the Linux branch.
pub fn get_chrome_user_context_client_type() -> ClientType {
    ClientType::Linux
}

/// Converts UTF-16 to UTF-8 as `base::UTF16ToUTF8` does: an unpaired surrogate
/// becomes U+FFFD.
fn utf16_to_utf8(value: &[u16]) -> String {
    String::from_utf16_lossy(value)
}

/// `base::StringToInt` on a `std::u16string`. A string that is not an integer
/// gives `None`; the C++ returns false for it.
fn string_to_int_utf16(value: &[u16]) -> Option<i32> {
    chromium_base::strings::string_to_int::<i32>(&utf16_to_utf8(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request that is only used in the tests: it has the same overrides as
    /// the `CreateCardRequest` subclass that the C++ tests use, which is in no
    /// crate yet.
    struct TestRequest;

    impl PaymentsRequest for TestRequest {
        fn get_request_url_path(&mut self) -> String {
            String::new()
        }
        fn get_request_content_type(&mut self) -> String {
            String::new()
        }
        fn get_request_content(&mut self) -> String {
            String::new()
        }
        fn parse_response(&mut self, _response: &Dict) {}
        fn is_response_complete(&mut self) -> bool {
            false
        }
        fn respond_to_delegate(&mut self, _result: PaymentsRpcResult) {}
        fn chrome_major_version(&self) -> i32 {
            // The C++ test compares with `version_info::GetMajorVersionNumberAsInt()`.
            // This is the value that the test request reports for the build.
            120
        }
    }

    fn int_of(dict: &Dict, key: &str) -> Option<i32> {
        match dict.get(key) {
            Some(Value::Int(value)) => Some(*value),
            _ => None,
        }
    }

    #[test]
    fn build_chrome_user_context_contains_client_type() {
        let request = TestRequest;
        let chrome_user_context = request.build_chrome_user_context();
        assert_eq!(
            int_of(&chrome_user_context, "client_type"),
            Some(get_chrome_user_context_client_type() as i32)
        );
    }

    #[test]
    fn build_chrome_user_context_contains_major_version() {
        let request = TestRequest;
        let chrome_user_context = request.build_chrome_user_context();
        assert_eq!(
            int_of(&chrome_user_context, "chrome_major_version"),
            Some(request.chrome_major_version())
        );
    }

    #[test]
    fn build_chrome_user_context_sorts_client_behavior_signals() {
        let request = TestRequest;
        let chrome_user_context = request.build_chrome_user_context_with_full_sync(
            &[
                ClientBehaviorConstants::ShowingCardBenefits,
                ClientBehaviorConstants::OfferingToSaveCvc,
            ],
            true,
        );
        assert_eq!(
            chrome_user_context.get("client_behavior_signals"),
            Some(&Value::List(vec![Value::Int(3), Value::Int(5)]))
        );
        assert_eq!(
            chrome_user_context.get("full_sync_enabled"),
            Some(&Value::Bool(true))
        );
    }

    #[test]
    fn parse_supported_card_bin_ranges_string_valid() {
        assert_eq!(
            parse_supported_card_bin_ranges_string("400000-499999, 511111"),
            vec![(400000, 499999), (511111, 511111)]
        );
        assert!(parse_supported_card_bin_ranges_string("").is_empty());
    }

    #[test]
    fn parse_supported_card_bin_ranges_string_malformed() {
        assert_eq!(
            parse_supported_card_bin_ranges_string(
                "-, --, , 1-2-3, abc, 4000-, -4000, 4000-abc, abc-4000, \
                 499999-400000, 400000-499999"
            ),
            vec![(400000, 499999)]
        );
    }

    #[test]
    fn risk_dictionary_uses_fingerprinting_on_linux() {
        let risk = build_risk_dictionary("abc");
        assert_eq!(
            risk.get("message_type"),
            Some(&Value::from("BROWSER_NATIVE_FINGERPRINTING"))
        );
        assert_eq!(risk.get("encoding_type"), Some(&Value::from("BASE_64")));
        assert_eq!(risk.get("value"), Some(&Value::from("abc")));
    }
}
