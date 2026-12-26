// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/field_types.h` and `.cc`: the
//! `FieldType` enum with its values, the groups of field types, and the
//! conversions between field types, their names and HTML field types.
//!
//! The values of `FieldType` are sent to and stored by the Autofill server, so
//! they must not change. Deprecated values are not enumerators, as in the C++.
//! [`FieldType::ALL`] lists the enumerators in the order of their values.

use std::fmt;

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::HtmlFieldType;
use components_autofill_s2::dense_set::{DenseEnum, DenseSet, DenseSetBounds};

/// Defines `FieldType` with its values, and `FieldType::ALL`.
macro_rules! field_type_enum {
    ($( $(#[$doc:meta])* $name:ident = $value:literal, )*) => {
        /// The field types that the Autofill server understands. A subset of
        /// these is used to store Autofill data in the user's profile.
        ///
        /// NOTE: This list must not be modified except to keep it synchronized
        /// with the Autofill server's version.
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(i32)]
        pub enum FieldType {
            $( $(#[$doc])* $name = $value, )*
        }

        impl FieldType {
            /// Every enumerator, in the order of their values.
            pub const ALL: &'static [FieldType] = &[ $( FieldType::$name, )* ];
        }
    };
}

field_type_enum! {
    /// Server indication that it has no data for the requested field.
    NO_SERVER_DATA = 0,
    /// Client indication that the text entered did not match anything in the
    /// personal data.
    UNKNOWN_TYPE = 1,
    /// The user has not entered anything in this field.
    EMPTY_TYPE = 2,
    /// Personal Information categorization types.
    NAME_FIRST = 3,
    NAME_MIDDLE = 4,
    NAME_LAST = 5,
    NAME_MIDDLE_INITIAL = 6,
    NAME_FULL = 7,
    NAME_SUFFIX = 8,
    EMAIL_ADDRESS = 9,
    /// Local number without country code and city/area code.
    PHONE_HOME_NUMBER = 10,
    /// Never includes a trunk prefix. Used in combination with a
    /// PHONE_HOME_COUNTRY_CODE field.
    PHONE_HOME_CITY_CODE = 11,
    PHONE_HOME_COUNTRY_CODE = 12,
    /// A number in national format and with a trunk prefix, if applicable in
    /// the number's region.
    PHONE_HOME_CITY_AND_NUMBER = 13,
    PHONE_HOME_WHOLE_NUMBER = 14,
    ADDRESS_HOME_LINE1 = 30,
    ADDRESS_HOME_LINE2 = 31,
    /// The raw number (or identifier) of an apartment (e.g. "5") but without a
    /// prefix.
    ADDRESS_HOME_APT_NUM = 32,
    ADDRESS_HOME_CITY = 33,
    ADDRESS_HOME_STATE = 34,
    ADDRESS_HOME_ZIP = 35,
    /// Internally, Autofill uses ISO 3166-1 country codes.
    ADDRESS_HOME_COUNTRY = 36,
    CREDIT_CARD_NAME_FULL = 51,
    CREDIT_CARD_NUMBER = 52,
    CREDIT_CARD_EXP_MONTH = 53,
    CREDIT_CARD_EXP_2_DIGIT_YEAR = 54,
    CREDIT_CARD_EXP_4_DIGIT_YEAR = 55,
    CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR = 56,
    CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR = 57,
    CREDIT_CARD_TYPE = 58,
    CREDIT_CARD_VERIFICATION_CODE = 59,
    COMPANY_NAME = 60,
    /// Field types for options generally found in merchant buyflows.
    MERCHANT_EMAIL_SIGNUP = 73,
    /// A promo, gift or coupon code, usually entered during checkout.
    MERCHANT_PROMO_CODE = 74,
    /// Field types for the password fields. PASSWORD is the default type for
    /// all password fields.
    PASSWORD = 75,
    /// The first password field in an account creation form. It triggers
    /// password generation.
    ACCOUNT_CREATION_PASSWORD = 76,
    /// Includes all of the lines of a street address, including newlines.
    ADDRESS_HOME_STREET_ADDRESS = 77,
    /// A sorting code is similar to a postal code, but it is often assigned to
    /// an organization, which might be geographically distributed.
    ADDRESS_HOME_SORTING_CODE = 79,
    /// A subunit of a locality, such as an inner-city district or a suburb.
    ADDRESS_HOME_DEPENDENT_LOCALITY = 81,
    /// The third line of the street address.
    ADDRESS_HOME_LINE3 = 83,
    /// Inverse of ACCOUNT_CREATION_PASSWORD.
    NOT_ACCOUNT_CREATION_PASSWORD = 85,
    /// Field types for username fields in password forms.
    USERNAME = 86,
    USERNAME_AND_EMAIL_ADDRESS = 87,
    /// Field types related to new password fields on change password forms.
    NEW_PASSWORD = 88,
    PROBABLY_NEW_PASSWORD = 89,
    NOT_NEW_PASSWORD = 90,
    /// Additional field types for credit card fields.
    CREDIT_CARD_NAME_FIRST = 91,
    CREDIT_CARD_NAME_LAST = 92,
    /// Extensions are detected, but not filled.
    PHONE_HOME_EXTENSION = 93,
    /// The confirmation password field in account creation or change password
    /// forms.
    CONFIRMATION_PASSWORD = 95,
    /// The data entered by the user matches multiple pieces of autofill data,
    /// none of which were predicted by autofill. Used for metrics only.
    AMBIGUOUS_TYPE = 96,
    /// Search term fields are detected, but not filled.
    SEARCH_TERM = 97,
    /// Price fields are detected, but not filled.
    PRICE = 98,
    /// Password-type fields which are not actual passwords.
    NOT_PASSWORD = 99,
    /// Username field when there is no corresponding password field.
    SINGLE_USERNAME = 100,
    /// Text-type fields which are not usernames.
    NOT_USERNAME = 101,
    /// Just the street name of an address, no house number.
    ADDRESS_HOME_STREET_NAME = 103,
    /// House number of an address, may be alphanumeric.
    ADDRESS_HOME_HOUSE_NUMBER = 104,
    /// The floor, the staircase and the apartment number within a building.
    ADDRESS_HOME_SUBPREMISE = 105,
    /// A catch-all for other type of subunits.
    ADDRESS_HOME_OTHER_SUBUNIT = 106,
    /// Types to represent the structure of a Hispanic/Latinx last name.
    NAME_LAST_FIRST = 107,
    NAME_LAST_CONJUNCTION = 108,
    NAME_LAST_SECOND = 109,
    /// Type to catch name additions like "Mr.", "Ms." or "Dr.".
    NAME_HONORIFIC_PREFIX = 110,
    /// The complete formatted address as it would be written on an envelope.
    ADDRESS_HOME_ADDRESS = 114,
    /// The complete formatted address including the name.
    ADDRESS_HOME_ADDRESS_WITH_NAME = 115,
    /// The floor number within a building.
    ADDRESS_HOME_FLOOR = 116,
    /// Like PHONE_HOME_CITY_CODE, but with a trunk prefix, if applicable.
    PHONE_HOME_CITY_CODE_WITH_TRUNK_PREFIX = 121,
    /// Like PHONE_HOME_CITY_AND_NUMBER, but never includes a trunk prefix.
    PHONE_HOME_CITY_AND_NUMBER_WITHOUT_TRUNK_PREFIX = 122,
    /// PHONE_HOME_NUMBER = PHONE_HOME_NUMBER_PREFIX + PHONE_HOME_NUMBER_SUFFIX.
    PHONE_HOME_NUMBER_PREFIX = 123,
    PHONE_HOME_NUMBER_SUFFIX = 124,
    /// International Bank Account Number (IBAN) details.
    IBAN_VALUE = 125,
    /// Standalone card verification code (CVC).
    CREDIT_CARD_STANDALONE_VERIFICATION_CODE = 126,
    /// Type of a field that asks for a numeric quantity. Not fillable.
    NUMERIC_QUANTITY = 128,
    /// One-time code used for verifying user identity.
    ONE_TIME_CODE = 129,
    /// Type for additional delivery instructions to find the address.
    DELIVERY_INSTRUCTIONS = 133,
    /// Additional information for describing the location within a building
    /// or gated community.
    ADDRESS_HOME_OVERFLOW = 135,
    /// A well-known object or feature of the landscape near the building.
    ADDRESS_HOME_LANDMARK = 136,
    /// Combination of types ADDRESS_HOME_OVERFLOW and ADDRESS_HOME_LANDMARK.
    ADDRESS_HOME_OVERFLOW_AND_LANDMARK = 140,
    /// Administrative area level 2, e.g. a Municipio in Brazil or Mexico.
    ADDRESS_HOME_ADMIN_LEVEL2 = 141,
    /// Street name and house number in structured address forms.
    ADDRESS_HOME_STREET_LOCATION = 142,
    /// The address is at the intersection between two streets.
    ADDRESS_HOME_BETWEEN_STREETS = 143,
    /// Combination of types ADDRESS_HOME_BETWEEN_STREETS or
    /// ADDRESS_HOME_LANDMARK.
    ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK = 144,
    /// Combination of types ADDRESS_HOME_STREET_LOCATION and
    /// ADDRESS_HOME_DEPENDENT_LOCALITY.
    ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY = 145,
    /// Combination of types ADDRESS_HOME_STREET_LOCATION and
    /// ADDRESS_HOME_LANDMARK. One of the synthesized types in India.
    ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK = 146,
    /// Combination of types ADDRESS_HOME_DEPENDENT_LOCALITY and
    /// ADDRESS_HOME_LANDMARK. One of the synthesized types in India.
    ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK = 150,
    /// "Entre calle 1" in MX forms which also contain "Entre calle 2".
    ADDRESS_HOME_BETWEEN_STREETS_1 = 151,
    /// "Entre calle 2" in MX forms which also contain "Entre calle 1".
    ADDRESS_HOME_BETWEEN_STREETS_2 = 152,
    /// House number and apartment.
    ADDRESS_HOME_HOUSE_NUMBER_AND_APT = 153,
    /// Username field in a password-less forgot password form.
    SINGLE_USERNAME_FORGOT_PASSWORD = 154,
    /// All the information related to the apartment. Normally a combination
    /// of the apartment type and number, e.g. "Apt 5".
    ADDRESS_HOME_APT = 156,
    /// Information describing the type of apartment, e.g. Apt or Sala.
    ADDRESS_HOME_APT_TYPE = 157,
    /// Loyalty program card or membership ID.
    LOYALTY_MEMBERSHIP_ID = 158,
    /// Similar to `SINGLE_USERNAME`, but for the case when there are
    /// additional fields between single username and password forms.
    SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES = 160,
    /// Types to represent alternative names (e.g. phonetic name in Japanese).
    ALTERNATIVE_FULL_NAME = 163,
    ALTERNATIVE_GIVEN_NAME = 164,
    ALTERNATIVE_FAMILY_NAME = 165,
    /// Types corresponding to the "Passport" entity.
    PASSPORT_NUMBER = 169,
    PASSPORT_ISSUING_COUNTRY = 170,
    PASSPORT_EXPIRATION_DATE = 171,
    PASSPORT_ISSUE_DATE = 172,
    /// Types corresponding to the "Loyalty card" entity.
    LOYALTY_MEMBERSHIP_PROGRAM = 173,
    LOYALTY_MEMBERSHIP_PROVIDER = 174,
    /// Types corresponding to the "Car" entity.
    VEHICLE_LICENSE_PLATE = 176,
    VEHICLE_VIN = 177,
    VEHICLE_MAKE = 178,
    VEHICLE_MODEL = 179,
    /// Types corresponding to the "Drivers license" entity.
    DRIVERS_LICENSE_REGION = 181,
    DRIVERS_LICENSE_NUMBER = 182,
    DRIVERS_LICENSE_EXPIRATION_DATE = 183,
    DRIVERS_LICENSE_ISSUE_DATE = 184,
    VEHICLE_YEAR = 185,
    VEHICLE_PLATE_STATE = 186,
    /// For fields that can contain either email or loyalty membership ID. The
    /// client builds this joined type; it is neither voted for nor emitted.
    EMAIL_OR_LOYALTY_MEMBERSHIP_ID = 189,
    /// Types corresponding to the "National Id Card" entity.
    NATIONAL_ID_CARD_NUMBER = 190,
    NATIONAL_ID_CARD_EXPIRATION_DATE = 191,
    NATIONAL_ID_CARD_ISSUE_DATE = 192,
    NATIONAL_ID_CARD_ISSUING_COUNTRY = 193,
    /// Types corresponding to the "Known traveler" entity.
    KNOWN_TRAVELER_NUMBER = 194,
    /// Types corresponding to the "Redress number" entity.
    REDRESS_NUMBER = 195,
    /// ADDRESS_HOME_ZIP = ADDRESS_HOME_ZIP_PREFIX + separator +
    /// ADDRESS_HOME_ZIP_SUFFIX.
    ADDRESS_HOME_ZIP_PREFIX = 201,
    ADDRESS_HOME_ZIP_SUFFIX = 202,
    /// Types corresponding to the "Flight reservation" entity.
    FLIGHT_RESERVATION_FLIGHT_NUMBER = 198,
    FLIGHT_RESERVATION_CONFIRMATION_CODE = 199,
    FLIGHT_RESERVATION_TICKET_NUMBER = 200,
    KNOWN_TRAVELER_NUMBER_EXPIRATION_DATE = 203,
    FLIGHT_RESERVATION_DEPARTURE_AIRPORT = 204,
    FLIGHT_RESERVATION_ARRIVAL_AIRPORT = 205,
    FLIGHT_RESERVATION_DEPARTURE_DATE = 206,
    /// Combination of types ADDRESS_HOME_ZIP and ADDRESS_HOME_CITY.
    ADDRESS_HOME_ZIP_AND_CITY = 207,
    /// Types corresponding to the "Order" entity.
    ORDER_ID = 208,
    ORDER_DATE = 209,
    ORDER_MERCHANT_NAME = 210,
    /// Types corresponding to the "Shipment" entity. Only the tracking number
    /// is filled.
    SHIPMENT_TRACKING_NUMBER = 218,
    /// A subunit of a dependent locality, roughly a neighbourhood.
    ADDRESS_HOME_DEPENDENT_SUB_LOCALITY = 220,
    /// Not a field type: one more than the largest valid value. No new types
    /// can be added without a corresponding change to the Autofill server.
    MAX_VALID_FIELD_TYPE = 222,
}

/// The groups of field types. The values must stay in sync with the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FieldTypeGroup {
    NoGroup = 0,
    Name = 1,
    Email = 2,
    Company = 3,
    Address = 4,
    Phone = 5,
    CreditCard = 6,
    PasswordField = 7,
    Transaction = 8,
    UsernameField = 9,
    Unfillable = 10,
    Iban = 11,
    StandaloneCvcField = 12,
    AutofillAi = 13,
    LoyaltyCard = 14,
    OneTimePassword = 15,
}

impl FieldTypeGroup {
    /// `FieldTypeGroup::kMaxValue`.
    pub const MAX_VALUE: Self = Self::OneTimePassword;

    /// Every group, in the order of their values.
    pub const ALL: [FieldTypeGroup; 16] = [
        FieldTypeGroup::NoGroup,
        FieldTypeGroup::Name,
        FieldTypeGroup::Email,
        FieldTypeGroup::Company,
        FieldTypeGroup::Address,
        FieldTypeGroup::Phone,
        FieldTypeGroup::CreditCard,
        FieldTypeGroup::PasswordField,
        FieldTypeGroup::Transaction,
        FieldTypeGroup::UsernameField,
        FieldTypeGroup::Unfillable,
        FieldTypeGroup::Iban,
        FieldTypeGroup::StandaloneCvcField,
        FieldTypeGroup::AutofillAi,
        FieldTypeGroup::LoyaltyCard,
        FieldTypeGroup::OneTimePassword,
    ];
}

impl DenseEnum for FieldTypeGroup {
    const MAX: i128 = FieldTypeGroup::MAX_VALUE as i128;

    fn to_i128(self) -> i128 {
        i128::from(self as i32)
    }

    fn from_i128(x: i128) -> Self {
        // Only called with values that were inserted into a set, so every
        // value is a group. The fallback is not reached.
        FieldTypeGroup::ALL
            .iter()
            .copied()
            .find(|group| i128::from(*group as i32) == x)
            .unwrap_or(FieldTypeGroup::NoGroup)
    }
}

/// The bounds of [`FieldType`] in a [`DenseSet`]: `DenseSetTraits<FieldType>`.
pub struct FieldTypeBounds;

impl DenseSetBounds<FieldType> for FieldTypeBounds {
    /// `NO_SERVER_DATA`.
    const MIN: i128 = 0;
    /// `MAX_VALID_FIELD_TYPE`.
    const MAX: i128 = FieldType::MAX_VALID_FIELD_TYPE as i128;

    fn to_underlying(x: FieldType) -> i128 {
        i128::from(x as i32)
    }

    fn from_underlying(x: i128) -> FieldType {
        // Only called with values that were inserted into a set, so every
        // value is an enumerator. The fallback is not reached.
        FieldType::ALL
            .iter()
            .copied()
            .find(|t| i128::from(*t as i32) == x)
            .unwrap_or(FieldType::NO_SERVER_DATA)
    }

    fn is_valid(x: FieldType) -> bool {
        to_safe_field_type(x as i32).is_some()
    }
}

/// The bounds of [`HtmlFieldType`] in a [`DenseSet`]:
/// `DenseSetTraits<HtmlFieldType>`, with `kMinValue` and `kMaxValue` of the
/// generated enum.
pub struct HtmlFieldTypeBounds;

impl DenseSetBounds<HtmlFieldType> for HtmlFieldTypeBounds {
    /// `HtmlFieldType::kMinValue`, which is `kUnspecified`.
    const MIN: i128 = HtmlFieldType::kUnspecified as i128;
    /// `HtmlFieldType::kMaxValue`.
    const MAX: i128 = HtmlFieldType::kMaxValue as i128;

    fn to_underlying(x: HtmlFieldType) -> i128 {
        i128::from(x as i32)
    }

    fn from_underlying(x: i128) -> HtmlFieldType {
        // Only called with values that were inserted into a set, so every
        // value is a known HTML type. The fallback is not reached.
        i32::try_from(x)
            .ok()
            .and_then(HtmlFieldType::from_i32)
            .unwrap_or(HtmlFieldType::kUnspecified)
    }

    fn is_valid(x: HtmlFieldType) -> bool {
        to_safe_html_field_type(x as i32).is_some()
    }
}

/// `FieldTypeSet`: a set of field types.
pub type FieldTypeSet = DenseSet<FieldType, FieldTypeBounds>;

/// `FieldTypeGroupSet`: a set of field type groups.
pub type FieldTypeGroupSet = DenseSet<FieldTypeGroup>;

/// `HtmlFieldTypeSet`: a set of HTML field types.
pub type HtmlFieldTypeSet = DenseSet<HtmlFieldType, HtmlFieldTypeBounds>;

/// Writes the names of the field types of `set` in brackets, separated by
/// commas: `operator<<(std::ostream&, FieldTypeSet)`.
pub fn write_field_type_set<W: fmt::Write>(out: &mut W, set: &FieldTypeSet) -> fmt::Result {
    out.write_str("[")?;
    let mut first = true;
    for field_type in set.iter() {
        if first {
            first = false;
        } else {
            out.write_str(", ")?;
        }
        out.write_str(field_type_to_string_view(field_type))?;
    }
    out.write_str("]")
}

/// `ToSafeFieldType`: returns `raw_value` if it is a known `FieldType`
/// constant, other than `MAX_VALID_FIELD_TYPE`. Validating field types in
/// server responses is important, because old clients may know fewer values
/// than the server does.
///
/// The values that the server has deprecated, and the values that are
/// reserved for the server, are not valid.
pub fn to_safe_field_type(raw_value: i32) -> Option<FieldType> {
    let t = raw_value;
    let is_invalid = !(0..222).contains(&t)
        // Work phone numbers (values [15,19]) are deprecated.
        || (15..=19).contains(&t)
        // Cell phone numbers (values [25,29]) are deprecated.
        || (25..=29).contains(&t)
        // Shipping addresses (values [44,50]) are deprecated.
        || (44..=50).contains(&t)
        // Probably-account creation password (value 94) is deprecated.
        || t == 94
        // Billing addresses (values [37,43], 78, 80, 82, 84) are deprecated.
        || (37..=43).contains(&t)
        || t == 78
        || t == 80
        || t == 82
        || t == 84
        // FIELD_WITH_DEFAULT_VALUE is deprecated.
        || t == 61
        // Billing phone numbers (values [62,66]) are deprecated.
        || (62..=66).contains(&t)
        // Billing names (values [67,72]) are deprecated.
        || (67..=72).contains(&t)
        // Fax numbers (values [20,24]) are deprecated.
        || (20..=24).contains(&t)
        // UPI VPA type (value 102) is deprecated.
        || t == 102
        // Birthdates (values [118, 120], 221) are deprecated.
        || (118..=120).contains(&t)
        || t == 221
        // Reserved for server-side only use.
        || (111..=113).contains(&t)
        || t == 117
        || t == 127
        || (130..=132).contains(&t)
        || t == 134
        || (137..=139).contains(&t)
        || (147..=149).contains(&t)
        || t == 155
        || t == 159
        || t == 161
        // Deprecated Autofill AI types.
        || t == 162
        || t == 166
        || t == 167
        || t == 168
        || t == 175
        || t == 180
        // Types for the country for driver's license and vehicle are not used
        // yet, but will likely be added in the future.
        || (187..=188).contains(&t)
        // Types for date of birth and gender are not used yet, but will likely
        // be added in the future.
        || (196..=197).contains(&t)
        // Unused Forms AI types: these types were never predicted by the
        // Autofill server and never used. They may be recycled in the future.
        || (211..=214).contains(&t)
        || (215..=217).contains(&t)
        || t == 219;
    if is_invalid {
        return None;
    }
    // Every value that is not invalid is an enumerator.
    FieldType::ALL
        .iter()
        .copied()
        .find(|field_type| *field_type as i32 == raw_value)
}

/// `ToSafeHtmlFieldType`: returns `raw_value` if it is a known
/// `HtmlFieldType` constant. Equivalent to `mojom::IsKnownEnumValue()`, but
/// without the generated tables.
pub fn to_safe_html_field_type(raw_value: i32) -> Option<HtmlFieldType> {
    let t = raw_value;
    let is_invalid = t < HtmlFieldType::kUnspecified as i32
        || t > HtmlFieldType::kMaxValue as i32
        // Full address is deprecated.
        || t == 17
        // UPI is deprecated.
        || t == 46;
    if is_invalid {
        return None;
    }
    HtmlFieldType::from_i32(raw_value)
}

/// The name of a field type, as used in the developer tools, the Android
/// WebView and the logs. `None` for the value `MAX_VALID_FIELD_TYPE`, and for
/// values without a name.
const TYPE_NAMES: &[(&str, FieldType)] = &[
    ("NO_SERVER_DATA", FieldType::NO_SERVER_DATA),
    ("UNKNOWN_TYPE", FieldType::UNKNOWN_TYPE),
    ("EMPTY_TYPE", FieldType::EMPTY_TYPE),
    ("NAME_FIRST", FieldType::NAME_FIRST),
    ("NAME_MIDDLE", FieldType::NAME_MIDDLE),
    ("NAME_LAST", FieldType::NAME_LAST),
    ("NAME_MIDDLE_INITIAL", FieldType::NAME_MIDDLE_INITIAL),
    ("NAME_FULL", FieldType::NAME_FULL),
    ("NAME_SUFFIX", FieldType::NAME_SUFFIX),
    ("ALTERNATIVE_FULL_NAME", FieldType::ALTERNATIVE_FULL_NAME),
    ("ALTERNATIVE_GIVEN_NAME", FieldType::ALTERNATIVE_GIVEN_NAME),
    (
        "ALTERNATIVE_FAMILY_NAME",
        FieldType::ALTERNATIVE_FAMILY_NAME,
    ),
    ("EMAIL_ADDRESS", FieldType::EMAIL_ADDRESS),
    ("PHONE_HOME_NUMBER", FieldType::PHONE_HOME_NUMBER),
    ("PHONE_HOME_CITY_CODE", FieldType::PHONE_HOME_CITY_CODE),
    (
        "PHONE_HOME_COUNTRY_CODE",
        FieldType::PHONE_HOME_COUNTRY_CODE,
    ),
    (
        "PHONE_HOME_CITY_AND_NUMBER",
        FieldType::PHONE_HOME_CITY_AND_NUMBER,
    ),
    (
        "PHONE_HOME_WHOLE_NUMBER",
        FieldType::PHONE_HOME_WHOLE_NUMBER,
    ),
    ("ADDRESS_HOME_LINE1", FieldType::ADDRESS_HOME_LINE1),
    ("ADDRESS_HOME_LINE2", FieldType::ADDRESS_HOME_LINE2),
    ("ADDRESS_HOME_APT", FieldType::ADDRESS_HOME_APT),
    ("ADDRESS_HOME_APT_NUM", FieldType::ADDRESS_HOME_APT_NUM),
    ("ADDRESS_HOME_APT_TYPE", FieldType::ADDRESS_HOME_APT_TYPE),
    (
        "ADDRESS_HOME_HOUSE_NUMBER_AND_APT",
        FieldType::ADDRESS_HOME_HOUSE_NUMBER_AND_APT,
    ),
    ("ADDRESS_HOME_CITY", FieldType::ADDRESS_HOME_CITY),
    ("ADDRESS_HOME_STATE", FieldType::ADDRESS_HOME_STATE),
    ("ADDRESS_HOME_ZIP", FieldType::ADDRESS_HOME_ZIP),
    (
        "ADDRESS_HOME_ZIP_PREFIX",
        FieldType::ADDRESS_HOME_ZIP_PREFIX,
    ),
    (
        "ADDRESS_HOME_ZIP_SUFFIX",
        FieldType::ADDRESS_HOME_ZIP_SUFFIX,
    ),
    (
        "ADDRESS_HOME_ZIP_AND_CITY",
        FieldType::ADDRESS_HOME_ZIP_AND_CITY,
    ),
    ("ADDRESS_HOME_COUNTRY", FieldType::ADDRESS_HOME_COUNTRY),
    ("CREDIT_CARD_NAME_FULL", FieldType::CREDIT_CARD_NAME_FULL),
    ("CREDIT_CARD_NUMBER", FieldType::CREDIT_CARD_NUMBER),
    ("CREDIT_CARD_EXP_MONTH", FieldType::CREDIT_CARD_EXP_MONTH),
    (
        "CREDIT_CARD_EXP_2_DIGIT_YEAR",
        FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR,
    ),
    (
        "CREDIT_CARD_EXP_4_DIGIT_YEAR",
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
    ),
    (
        "CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR",
        FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR,
    ),
    (
        "CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR",
        FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR,
    ),
    ("CREDIT_CARD_TYPE", FieldType::CREDIT_CARD_TYPE),
    (
        "CREDIT_CARD_VERIFICATION_CODE",
        FieldType::CREDIT_CARD_VERIFICATION_CODE,
    ),
    ("COMPANY_NAME", FieldType::COMPANY_NAME),
    ("MERCHANT_EMAIL_SIGNUP", FieldType::MERCHANT_EMAIL_SIGNUP),
    ("MERCHANT_PROMO_CODE", FieldType::MERCHANT_PROMO_CODE),
    ("PASSWORD", FieldType::PASSWORD),
    (
        "ACCOUNT_CREATION_PASSWORD",
        FieldType::ACCOUNT_CREATION_PASSWORD,
    ),
    (
        "ADDRESS_HOME_STREET_ADDRESS",
        FieldType::ADDRESS_HOME_STREET_ADDRESS,
    ),
    (
        "ADDRESS_HOME_SORTING_CODE",
        FieldType::ADDRESS_HOME_SORTING_CODE,
    ),
    (
        "ADDRESS_HOME_DEPENDENT_LOCALITY",
        FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY,
    ),
    (
        "ADDRESS_HOME_DEPENDENT_SUB_LOCALITY",
        FieldType::ADDRESS_HOME_DEPENDENT_SUB_LOCALITY,
    ),
    ("ADDRESS_HOME_LINE3", FieldType::ADDRESS_HOME_LINE3),
    (
        "NOT_ACCOUNT_CREATION_PASSWORD",
        FieldType::NOT_ACCOUNT_CREATION_PASSWORD,
    ),
    ("USERNAME", FieldType::USERNAME),
    (
        "USERNAME_AND_EMAIL_ADDRESS",
        FieldType::USERNAME_AND_EMAIL_ADDRESS,
    ),
    ("NEW_PASSWORD", FieldType::NEW_PASSWORD),
    ("PROBABLY_NEW_PASSWORD", FieldType::PROBABLY_NEW_PASSWORD),
    ("NOT_NEW_PASSWORD", FieldType::NOT_NEW_PASSWORD),
    ("CREDIT_CARD_NAME_FIRST", FieldType::CREDIT_CARD_NAME_FIRST),
    ("CREDIT_CARD_NAME_LAST", FieldType::CREDIT_CARD_NAME_LAST),
    ("PHONE_HOME_EXTENSION", FieldType::PHONE_HOME_EXTENSION),
    ("CONFIRMATION_PASSWORD", FieldType::CONFIRMATION_PASSWORD),
    ("AMBIGUOUS_TYPE", FieldType::AMBIGUOUS_TYPE),
    ("SEARCH_TERM", FieldType::SEARCH_TERM),
    ("PRICE", FieldType::PRICE),
    ("NOT_PASSWORD", FieldType::NOT_PASSWORD),
    ("SINGLE_USERNAME", FieldType::SINGLE_USERNAME),
    ("NOT_USERNAME", FieldType::NOT_USERNAME),
    (
        "ADDRESS_HOME_STREET_NAME",
        FieldType::ADDRESS_HOME_STREET_NAME,
    ),
    (
        "ADDRESS_HOME_HOUSE_NUMBER",
        FieldType::ADDRESS_HOME_HOUSE_NUMBER,
    ),
    (
        "ADDRESS_HOME_SUBPREMISE",
        FieldType::ADDRESS_HOME_SUBPREMISE,
    ),
    (
        "ADDRESS_HOME_OTHER_SUBUNIT",
        FieldType::ADDRESS_HOME_OTHER_SUBUNIT,
    ),
    ("NAME_LAST_FIRST", FieldType::NAME_LAST_FIRST),
    ("NAME_LAST_CONJUNCTION", FieldType::NAME_LAST_CONJUNCTION),
    ("NAME_LAST_SECOND", FieldType::NAME_LAST_SECOND),
    ("NAME_HONORIFIC_PREFIX", FieldType::NAME_HONORIFIC_PREFIX),
    ("ADDRESS_HOME_ADDRESS", FieldType::ADDRESS_HOME_ADDRESS),
    (
        "ADDRESS_HOME_ADDRESS_WITH_NAME",
        FieldType::ADDRESS_HOME_ADDRESS_WITH_NAME,
    ),
    ("ADDRESS_HOME_FLOOR", FieldType::ADDRESS_HOME_FLOOR),
    (
        "PHONE_HOME_CITY_CODE_WITH_TRUNK_PREFIX",
        FieldType::PHONE_HOME_CITY_CODE_WITH_TRUNK_PREFIX,
    ),
    (
        "PHONE_HOME_CITY_AND_NUMBER_WITHOUT_TRUNK_PREFIX",
        FieldType::PHONE_HOME_CITY_AND_NUMBER_WITHOUT_TRUNK_PREFIX,
    ),
    (
        "PHONE_HOME_NUMBER_PREFIX",
        FieldType::PHONE_HOME_NUMBER_PREFIX,
    ),
    (
        "PHONE_HOME_NUMBER_SUFFIX",
        FieldType::PHONE_HOME_NUMBER_SUFFIX,
    ),
    ("IBAN_VALUE", FieldType::IBAN_VALUE),
    (
        "CREDIT_CARD_STANDALONE_VERIFICATION_CODE",
        FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE,
    ),
    ("NUMERIC_QUANTITY", FieldType::NUMERIC_QUANTITY),
    ("ONE_TIME_CODE", FieldType::ONE_TIME_CODE),
    ("ADDRESS_HOME_LANDMARK", FieldType::ADDRESS_HOME_LANDMARK),
    (
        "ADDRESS_HOME_BETWEEN_STREETS",
        FieldType::ADDRESS_HOME_BETWEEN_STREETS,
    ),
    (
        "ADDRESS_HOME_ADMIN_LEVEL2",
        FieldType::ADDRESS_HOME_ADMIN_LEVEL2,
    ),
    ("DELIVERY_INSTRUCTIONS", FieldType::DELIVERY_INSTRUCTIONS),
    ("ADDRESS_HOME_OVERFLOW", FieldType::ADDRESS_HOME_OVERFLOW),
    (
        "ADDRESS_HOME_STREET_LOCATION",
        FieldType::ADDRESS_HOME_STREET_LOCATION,
    ),
    (
        "ADDRESS_HOME_BETWEEN_STREETS_1",
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_1,
    ),
    (
        "ADDRESS_HOME_BETWEEN_STREETS_2",
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_2,
    ),
    (
        "ADDRESS_HOME_OVERFLOW_AND_LANDMARK",
        FieldType::ADDRESS_HOME_OVERFLOW_AND_LANDMARK,
    ),
    (
        "ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK",
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK,
    ),
    (
        "SINGLE_USERNAME_FORGOT_PASSWORD",
        FieldType::SINGLE_USERNAME_FORGOT_PASSWORD,
    ),
    (
        "SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES",
        FieldType::SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES,
    ),
    (
        "ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY",
        FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY,
    ),
    (
        "ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK",
        FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK,
    ),
    (
        "ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK",
        FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK,
    ),
    ("PASSPORT_NUMBER", FieldType::PASSPORT_NUMBER),
    (
        "PASSPORT_ISSUING_COUNTRY",
        FieldType::PASSPORT_ISSUING_COUNTRY,
    ),
    (
        "PASSPORT_EXPIRATION_DATE",
        FieldType::PASSPORT_EXPIRATION_DATE,
    ),
    ("PASSPORT_ISSUE_DATE", FieldType::PASSPORT_ISSUE_DATE),
    ("ORDER_ID", FieldType::ORDER_ID),
    ("ORDER_DATE", FieldType::ORDER_DATE),
    ("ORDER_MERCHANT_NAME", FieldType::ORDER_MERCHANT_NAME),
    (
        "SHIPMENT_TRACKING_NUMBER",
        FieldType::SHIPMENT_TRACKING_NUMBER,
    ),
    (
        "LOYALTY_MEMBERSHIP_PROGRAM",
        FieldType::LOYALTY_MEMBERSHIP_PROGRAM,
    ),
    (
        "LOYALTY_MEMBERSHIP_PROVIDER",
        FieldType::LOYALTY_MEMBERSHIP_PROVIDER,
    ),
    ("LOYALTY_MEMBERSHIP_ID", FieldType::LOYALTY_MEMBERSHIP_ID),
    ("VEHICLE_LICENSE_PLATE", FieldType::VEHICLE_LICENSE_PLATE),
    ("VEHICLE_VIN", FieldType::VEHICLE_VIN),
    ("VEHICLE_MAKE", FieldType::VEHICLE_MAKE),
    ("VEHICLE_MODEL", FieldType::VEHICLE_MODEL),
    ("VEHICLE_YEAR", FieldType::VEHICLE_YEAR),
    ("VEHICLE_PLATE_STATE", FieldType::VEHICLE_PLATE_STATE),
    ("DRIVERS_LICENSE_REGION", FieldType::DRIVERS_LICENSE_REGION),
    ("DRIVERS_LICENSE_NUMBER", FieldType::DRIVERS_LICENSE_NUMBER),
    (
        "DRIVERS_LICENSE_EXPIRATION_DATE",
        FieldType::DRIVERS_LICENSE_EXPIRATION_DATE,
    ),
    (
        "DRIVERS_LICENSE_ISSUE_DATE",
        FieldType::DRIVERS_LICENSE_ISSUE_DATE,
    ),
    (
        "NATIONAL_ID_CARD_NUMBER",
        FieldType::NATIONAL_ID_CARD_NUMBER,
    ),
    (
        "NATIONAL_ID_CARD_EXPIRATION_DATE",
        FieldType::NATIONAL_ID_CARD_EXPIRATION_DATE,
    ),
    (
        "NATIONAL_ID_CARD_ISSUE_DATE",
        FieldType::NATIONAL_ID_CARD_ISSUE_DATE,
    ),
    (
        "NATIONAL_ID_CARD_ISSUING_COUNTRY",
        FieldType::NATIONAL_ID_CARD_ISSUING_COUNTRY,
    ),
    ("KNOWN_TRAVELER_NUMBER", FieldType::KNOWN_TRAVELER_NUMBER),
    (
        "KNOWN_TRAVELER_NUMBER_EXPIRATION_DATE",
        FieldType::KNOWN_TRAVELER_NUMBER_EXPIRATION_DATE,
    ),
    ("REDRESS_NUMBER", FieldType::REDRESS_NUMBER),
    (
        "EMAIL_OR_LOYALTY_MEMBERSHIP_ID",
        FieldType::EMAIL_OR_LOYALTY_MEMBERSHIP_ID,
    ),
    (
        "FLIGHT_RESERVATION_FLIGHT_NUMBER",
        FieldType::FLIGHT_RESERVATION_FLIGHT_NUMBER,
    ),
    (
        "FLIGHT_RESERVATION_TICKET_NUMBER",
        FieldType::FLIGHT_RESERVATION_TICKET_NUMBER,
    ),
    (
        "FLIGHT_RESERVATION_CONFIRMATION_CODE",
        FieldType::FLIGHT_RESERVATION_CONFIRMATION_CODE,
    ),
    (
        "FLIGHT_RESERVATION_DEPARTURE_AIRPORT",
        FieldType::FLIGHT_RESERVATION_DEPARTURE_AIRPORT,
    ),
    (
        "FLIGHT_RESERVATION_ARRIVAL_AIRPORT",
        FieldType::FLIGHT_RESERVATION_ARRIVAL_AIRPORT,
    ),
    (
        "FLIGHT_RESERVATION_DEPARTURE_DATE",
        FieldType::FLIGHT_RESERVATION_DEPARTURE_DATE,
    ),
];

/// `TypeNameToFieldType`: the inverse of [`field_type_to_string_view`].
/// Returns `UNKNOWN_TYPE` for unknown names.
pub fn type_name_to_field_type(type_name: &str) -> FieldType {
    TYPE_NAMES
        .iter()
        .find(|(name, _)| *name == type_name)
        .map_or(FieldType::UNKNOWN_TYPE, |(_, field_type)| *field_type)
}

/// `FieldTypeToStringView`: the name of `field_type`. Returns an empty string
/// for `MAX_VALID_FIELD_TYPE`, where the C++ reaches `NOTREACHED()`.
pub fn field_type_to_string_view(field_type: FieldType) -> &'static str {
    TYPE_NAMES
        .iter()
        .find(|(_, t)| *t == field_type)
        .map_or("", |(name, _)| name)
}

/// `FieldTypeToString`.
pub fn field_type_to_string(field_type: FieldType) -> String {
    field_type_to_string_view(field_type).to_owned()
}

/// `FieldTypeSetToString`: the names of the field types, separated by ", ".
pub fn field_type_set_to_string(s: &FieldTypeSet) -> String {
    s.iter()
        .map(field_type_to_string_view)
        .collect::<Vec<_>>()
        .join(", ")
}

/// `IsFillableFieldType`: whether the field can be filled with data. The C++
/// precomputes the same set. `ONE_TIME_CODE` is fillable only on Android; this
/// port has the value of every other platform, `false`.
pub fn is_fillable_field_type(field_type: FieldType) -> bool {
    match field_type {
        FieldType::NAME_HONORIFIC_PREFIX
        | FieldType::NAME_FIRST
        | FieldType::NAME_MIDDLE
        | FieldType::NAME_LAST
        | FieldType::NAME_LAST_FIRST
        | FieldType::NAME_LAST_CONJUNCTION
        | FieldType::NAME_LAST_SECOND
        | FieldType::NAME_MIDDLE_INITIAL
        | FieldType::NAME_FULL
        | FieldType::NAME_SUFFIX
        | FieldType::ALTERNATIVE_FULL_NAME
        | FieldType::ALTERNATIVE_FAMILY_NAME
        | FieldType::ALTERNATIVE_GIVEN_NAME
        | FieldType::EMAIL_ADDRESS
        | FieldType::USERNAME_AND_EMAIL_ADDRESS
        | FieldType::PHONE_HOME_NUMBER
        | FieldType::PHONE_HOME_NUMBER_PREFIX
        | FieldType::PHONE_HOME_NUMBER_SUFFIX
        | FieldType::PHONE_HOME_CITY_CODE
        | FieldType::PHONE_HOME_CITY_CODE_WITH_TRUNK_PREFIX
        | FieldType::PHONE_HOME_COUNTRY_CODE
        | FieldType::PHONE_HOME_CITY_AND_NUMBER
        | FieldType::PHONE_HOME_CITY_AND_NUMBER_WITHOUT_TRUNK_PREFIX
        | FieldType::PHONE_HOME_WHOLE_NUMBER
        | FieldType::PHONE_HOME_EXTENSION
        | FieldType::ADDRESS_HOME_LINE1
        | FieldType::ADDRESS_HOME_LINE2
        | FieldType::ADDRESS_HOME_LINE3
        | FieldType::ADDRESS_HOME_APT
        | FieldType::ADDRESS_HOME_APT_NUM
        | FieldType::ADDRESS_HOME_APT_TYPE
        | FieldType::ADDRESS_HOME_HOUSE_NUMBER_AND_APT
        | FieldType::ADDRESS_HOME_CITY
        | FieldType::ADDRESS_HOME_STATE
        | FieldType::ADDRESS_HOME_ZIP
        | FieldType::ADDRESS_HOME_ZIP_PREFIX
        | FieldType::ADDRESS_HOME_ZIP_SUFFIX
        | FieldType::ADDRESS_HOME_ZIP_AND_CITY
        | FieldType::ADDRESS_HOME_COUNTRY
        | FieldType::ADDRESS_HOME_STREET_ADDRESS
        | FieldType::ADDRESS_HOME_SORTING_CODE
        | FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY
        | FieldType::ADDRESS_HOME_DEPENDENT_SUB_LOCALITY
        | FieldType::ADDRESS_HOME_STREET_NAME
        | FieldType::ADDRESS_HOME_HOUSE_NUMBER
        | FieldType::ADDRESS_HOME_STREET_LOCATION
        | FieldType::ADDRESS_HOME_SUBPREMISE
        | FieldType::ADDRESS_HOME_OTHER_SUBUNIT
        | FieldType::ADDRESS_HOME_ADDRESS
        | FieldType::ADDRESS_HOME_ADDRESS_WITH_NAME
        | FieldType::ADDRESS_HOME_FLOOR
        | FieldType::ADDRESS_HOME_LANDMARK
        | FieldType::ADDRESS_HOME_BETWEEN_STREETS
        | FieldType::ADDRESS_HOME_BETWEEN_STREETS_1
        | FieldType::ADDRESS_HOME_BETWEEN_STREETS_2
        | FieldType::ADDRESS_HOME_ADMIN_LEVEL2
        | FieldType::ADDRESS_HOME_OVERFLOW
        | FieldType::ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK
        | FieldType::ADDRESS_HOME_OVERFLOW_AND_LANDMARK
        | FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY
        | FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK
        | FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK
        | FieldType::DELIVERY_INSTRUCTIONS
        | FieldType::LOYALTY_MEMBERSHIP_PROGRAM
        | FieldType::LOYALTY_MEMBERSHIP_PROVIDER
        | FieldType::LOYALTY_MEMBERSHIP_ID
        | FieldType::EMAIL_OR_LOYALTY_MEMBERSHIP_ID => true,

        FieldType::CREDIT_CARD_NAME_FULL
        | FieldType::CREDIT_CARD_NAME_FIRST
        | FieldType::CREDIT_CARD_NAME_LAST
        | FieldType::CREDIT_CARD_NUMBER
        | FieldType::CREDIT_CARD_EXP_MONTH
        | FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR
        | FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR
        | FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR
        | FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR
        | FieldType::CREDIT_CARD_TYPE
        | FieldType::CREDIT_CARD_VERIFICATION_CODE
        | FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE => true,

        FieldType::IBAN_VALUE => true,
        FieldType::COMPANY_NAME => true,
        FieldType::MERCHANT_PROMO_CODE => true,

        // Fillable credential fields.
        FieldType::USERNAME
        | FieldType::PASSWORD
        | FieldType::ACCOUNT_CREATION_PASSWORD
        | FieldType::CONFIRMATION_PASSWORD
        | FieldType::SINGLE_USERNAME
        | FieldType::SINGLE_USERNAME_FORGOT_PASSWORD
        | FieldType::SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES => true,

        // Feature is not applicable on Linux and ChromeOS. Fillable on Android.
        FieldType::ONE_TIME_CODE => false,

        // Autofill AI types.
        FieldType::DRIVERS_LICENSE_EXPIRATION_DATE
        | FieldType::DRIVERS_LICENSE_ISSUE_DATE
        | FieldType::DRIVERS_LICENSE_NUMBER
        | FieldType::DRIVERS_LICENSE_REGION
        | FieldType::PASSPORT_EXPIRATION_DATE
        | FieldType::PASSPORT_ISSUE_DATE
        | FieldType::PASSPORT_ISSUING_COUNTRY
        | FieldType::PASSPORT_NUMBER
        | FieldType::VEHICLE_LICENSE_PLATE
        | FieldType::VEHICLE_MAKE
        | FieldType::VEHICLE_MODEL
        | FieldType::VEHICLE_PLATE_STATE
        | FieldType::VEHICLE_VIN
        | FieldType::VEHICLE_YEAR
        | FieldType::NATIONAL_ID_CARD_NUMBER
        | FieldType::NATIONAL_ID_CARD_EXPIRATION_DATE
        | FieldType::NATIONAL_ID_CARD_ISSUE_DATE
        | FieldType::NATIONAL_ID_CARD_ISSUING_COUNTRY
        | FieldType::REDRESS_NUMBER
        | FieldType::KNOWN_TRAVELER_NUMBER
        | FieldType::KNOWN_TRAVELER_NUMBER_EXPIRATION_DATE
        | FieldType::FLIGHT_RESERVATION_FLIGHT_NUMBER
        | FieldType::FLIGHT_RESERVATION_TICKET_NUMBER
        | FieldType::FLIGHT_RESERVATION_CONFIRMATION_CODE
        | FieldType::FLIGHT_RESERVATION_DEPARTURE_AIRPORT
        | FieldType::FLIGHT_RESERVATION_ARRIVAL_AIRPORT
        | FieldType::ORDER_ID
        | FieldType::ORDER_DATE
        | FieldType::ORDER_MERCHANT_NAME
        | FieldType::SHIPMENT_TRACKING_NUMBER => true,

        // Autofill AI types that are not fillable.
        FieldType::FLIGHT_RESERVATION_DEPARTURE_DATE => false,

        // Not fillable credential fields.
        FieldType::NOT_PASSWORD | FieldType::NOT_USERNAME => false,

        // Credential field types that the server should never return as
        // classifications.
        FieldType::NOT_ACCOUNT_CREATION_PASSWORD
        | FieldType::NEW_PASSWORD
        | FieldType::PROBABLY_NEW_PASSWORD
        | FieldType::NOT_NEW_PASSWORD
        | FieldType::NO_SERVER_DATA
        | FieldType::EMPTY_TYPE
        | FieldType::AMBIGUOUS_TYPE
        | FieldType::MERCHANT_EMAIL_SIGNUP
        | FieldType::PRICE
        | FieldType::NUMERIC_QUANTITY
        | FieldType::SEARCH_TERM
        | FieldType::UNKNOWN_TYPE
        | FieldType::MAX_VALID_FIELD_TYPE => false,
    }
}

/// `FieldTypeToDeveloperRepresentationString`: the string that the devtools UI
/// shows for the decision of filling. Different types can share a string.
/// Returns an empty string if the type is not supported.
pub fn field_type_to_developer_representation_string(field_type: FieldType) -> &'static str {
    match field_type {
        FieldType::NO_SERVER_DATA
        | FieldType::UNKNOWN_TYPE
        | FieldType::EMPTY_TYPE
        | FieldType::NOT_ACCOUNT_CREATION_PASSWORD
        | FieldType::NOT_NEW_PASSWORD
        | FieldType::NOT_PASSWORD
        | FieldType::NOT_USERNAME
        | FieldType::AMBIGUOUS_TYPE
        | FieldType::NAME_SUFFIX
        | FieldType::ADDRESS_HOME_ADDRESS
        | FieldType::ADDRESS_HOME_ADDRESS_WITH_NAME
        | FieldType::PASSPORT_NUMBER
        | FieldType::PASSPORT_ISSUING_COUNTRY
        | FieldType::PASSPORT_EXPIRATION_DATE
        | FieldType::PASSPORT_ISSUE_DATE
        | FieldType::LOYALTY_MEMBERSHIP_PROGRAM
        | FieldType::LOYALTY_MEMBERSHIP_PROVIDER
        | FieldType::LOYALTY_MEMBERSHIP_ID
        | FieldType::EMAIL_OR_LOYALTY_MEMBERSHIP_ID
        | FieldType::VEHICLE_LICENSE_PLATE
        | FieldType::VEHICLE_VIN
        | FieldType::VEHICLE_MAKE
        | FieldType::VEHICLE_MODEL
        | FieldType::VEHICLE_YEAR
        | FieldType::VEHICLE_PLATE_STATE
        | FieldType::DRIVERS_LICENSE_REGION
        | FieldType::DRIVERS_LICENSE_NUMBER
        | FieldType::DRIVERS_LICENSE_EXPIRATION_DATE
        | FieldType::DRIVERS_LICENSE_ISSUE_DATE
        | FieldType::NATIONAL_ID_CARD_NUMBER
        | FieldType::NATIONAL_ID_CARD_EXPIRATION_DATE
        | FieldType::NATIONAL_ID_CARD_ISSUE_DATE
        | FieldType::NATIONAL_ID_CARD_ISSUING_COUNTRY
        | FieldType::REDRESS_NUMBER
        | FieldType::KNOWN_TRAVELER_NUMBER
        | FieldType::KNOWN_TRAVELER_NUMBER_EXPIRATION_DATE
        | FieldType::FLIGHT_RESERVATION_FLIGHT_NUMBER
        | FieldType::FLIGHT_RESERVATION_TICKET_NUMBER
        | FieldType::FLIGHT_RESERVATION_CONFIRMATION_CODE
        | FieldType::FLIGHT_RESERVATION_DEPARTURE_AIRPORT
        | FieldType::FLIGHT_RESERVATION_ARRIVAL_AIRPORT
        | FieldType::FLIGHT_RESERVATION_DEPARTURE_DATE
        | FieldType::ORDER_ID
        | FieldType::ORDER_DATE
        | FieldType::ORDER_MERCHANT_NAME
        | FieldType::SHIPMENT_TRACKING_NUMBER => "",
        FieldType::NUMERIC_QUANTITY => "Numeric quantity",
        FieldType::MERCHANT_EMAIL_SIGNUP => "Merchant email signup",
        FieldType::MERCHANT_PROMO_CODE => "Merchant promo code",
        FieldType::PASSWORD => "Password",
        FieldType::ACCOUNT_CREATION_PASSWORD => "Account creation password",
        FieldType::USERNAME
        | FieldType::SINGLE_USERNAME
        | FieldType::SINGLE_USERNAME_FORGOT_PASSWORD
        | FieldType::SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES => "Username",
        FieldType::USERNAME_AND_EMAIL_ADDRESS => "Username and email",
        FieldType::PROBABLY_NEW_PASSWORD | FieldType::NEW_PASSWORD => "New password",
        FieldType::CONFIRMATION_PASSWORD => "Confirmation password",
        FieldType::SEARCH_TERM => "Search term",
        FieldType::PRICE => "Price",
        FieldType::NAME_HONORIFIC_PREFIX => "Honorific prefix",
        FieldType::NAME_FIRST => "First name",
        FieldType::NAME_MIDDLE => "Middle name",
        FieldType::NAME_LAST => "Last name",
        FieldType::NAME_LAST_FIRST => "First last name",
        FieldType::NAME_LAST_CONJUNCTION => "Last name conjunction",
        FieldType::NAME_LAST_SECOND => "Second last name",
        FieldType::NAME_MIDDLE_INITIAL => "Middle name initial",
        FieldType::NAME_FULL => "Full name",
        FieldType::ALTERNATIVE_FULL_NAME => "Alternative full name",
        FieldType::ALTERNATIVE_FAMILY_NAME => "Alternative family name",
        FieldType::ALTERNATIVE_GIVEN_NAME => "Alternative given name",
        FieldType::EMAIL_ADDRESS => "Email address",
        FieldType::PHONE_HOME_NUMBER
        | FieldType::PHONE_HOME_WHOLE_NUMBER
        | FieldType::PHONE_HOME_CITY_AND_NUMBER
        | FieldType::PHONE_HOME_CITY_AND_NUMBER_WITHOUT_TRUNK_PREFIX => "Phone number",
        FieldType::PHONE_HOME_NUMBER_PREFIX => "Phone number prefix",
        FieldType::PHONE_HOME_NUMBER_SUFFIX => "Phone number suffix",
        FieldType::PHONE_HOME_CITY_CODE | FieldType::PHONE_HOME_CITY_CODE_WITH_TRUNK_PREFIX => {
            "Phone number city code"
        }
        FieldType::PHONE_HOME_COUNTRY_CODE => "Phone number country code",
        FieldType::PHONE_HOME_EXTENSION => "Phone number extension",
        FieldType::ADDRESS_HOME_FLOOR => "Floor",
        FieldType::ADDRESS_HOME_LANDMARK => "Landmark",
        FieldType::ADDRESS_HOME_STREET_NAME => "Street name",
        FieldType::ADDRESS_HOME_HOUSE_NUMBER => "House number",
        FieldType::ADDRESS_HOME_BETWEEN_STREETS => "Address between-streets",
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_1 => "Address between-streets 1",
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_2 => "Address between-streets 2",
        FieldType::ADDRESS_HOME_LINE1 => "Address line 1",
        FieldType::ADDRESS_HOME_LINE2 => "Address line 2",
        FieldType::ADDRESS_HOME_LINE3 => "Address line 3",
        FieldType::ADDRESS_HOME_SUBPREMISE => "Address subpremise",
        FieldType::ADDRESS_HOME_OTHER_SUBUNIT => "Address subunit",
        FieldType::ADDRESS_HOME_ADMIN_LEVEL2 => "Administrative area level 2",
        FieldType::ADDRESS_HOME_STREET_LOCATION => "Street location",
        FieldType::ADDRESS_HOME_STREET_ADDRESS => "Street address",
        FieldType::ADDRESS_HOME_SORTING_CODE => "Sorting code",
        FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY => "Dependent locality",
        FieldType::ADDRESS_HOME_DEPENDENT_SUB_LOCALITY => "Dependent sub locality",
        FieldType::ADDRESS_HOME_APT => "Apt",
        FieldType::ADDRESS_HOME_APT_NUM => "Apt num",
        FieldType::ADDRESS_HOME_APT_TYPE => "Apt type",
        FieldType::ADDRESS_HOME_CITY => "City",
        FieldType::ADDRESS_HOME_STATE => "State",
        FieldType::ADDRESS_HOME_ZIP => "ZIP code",
        FieldType::ADDRESS_HOME_ZIP_PREFIX => "ZIP code prefix",
        FieldType::ADDRESS_HOME_ZIP_SUFFIX => "ZIP code suffix",
        FieldType::ADDRESS_HOME_ZIP_AND_CITY => "ZIP code and city",
        FieldType::ADDRESS_HOME_COUNTRY => "Country",
        FieldType::ADDRESS_HOME_OVERFLOW => "Address overflow",
        FieldType::ADDRESS_HOME_OVERFLOW_AND_LANDMARK => "Address overflow and landmark",
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK => {
            "Address between-streets and landmark"
        }
        FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY => {
            "Address street location and locality"
        }
        FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK => {
            "Address street location and landmark"
        }
        FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK => "Address locality and landmark",
        FieldType::ADDRESS_HOME_HOUSE_NUMBER_AND_APT => "House number and apartment number",
        FieldType::DELIVERY_INSTRUCTIONS => "Delivery instructions",
        FieldType::CREDIT_CARD_NAME_FULL => "Credit card full name",
        FieldType::CREDIT_CARD_NAME_FIRST => "Credit card first name",
        FieldType::CREDIT_CARD_NAME_LAST => "Credit card last name",
        FieldType::CREDIT_CARD_NUMBER => "Credit card number",
        FieldType::CREDIT_CARD_EXP_MONTH => "Credit card exp month",
        FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR
        | FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR
        | FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR
        | FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR => "Credit card exp year",
        FieldType::CREDIT_CARD_TYPE => "Credit card type",
        FieldType::CREDIT_CARD_VERIFICATION_CODE => "Credit card verification code",
        FieldType::COMPANY_NAME => "Company name",
        FieldType::IBAN_VALUE => "IBAN",
        FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE | FieldType::ONE_TIME_CODE => {
            "One time code"
        }
        FieldType::MAX_VALID_FIELD_TYPE => "",
    }
}

/// `GroupTypeOfHtmlFieldType`.
pub fn group_type_of_html_field_type(field_type: HtmlFieldType) -> FieldTypeGroup {
    match field_type {
        HtmlFieldType::kName
        | HtmlFieldType::kHonorificPrefix
        | HtmlFieldType::kGivenName
        | HtmlFieldType::kAdditionalName
        | HtmlFieldType::kAdditionalNameInitial
        | HtmlFieldType::kFamilyName => FieldTypeGroup::Name,

        HtmlFieldType::kOrganization => FieldTypeGroup::Company,

        HtmlFieldType::kStreetAddress
        | HtmlFieldType::kAddressLine1
        | HtmlFieldType::kAddressLine2
        | HtmlFieldType::kAddressLine3
        | HtmlFieldType::kAddressLevel1
        | HtmlFieldType::kAddressLevel2
        | HtmlFieldType::kAddressLevel3
        | HtmlFieldType::kCountryCode
        | HtmlFieldType::kCountryName
        | HtmlFieldType::kPostalCode => FieldTypeGroup::Address,

        HtmlFieldType::kCreditCardNameFull
        | HtmlFieldType::kCreditCardNameFirst
        | HtmlFieldType::kCreditCardNameLast
        | HtmlFieldType::kCreditCardNumber
        | HtmlFieldType::kCreditCardExp
        | HtmlFieldType::kCreditCardExpDate2DigitYear
        | HtmlFieldType::kCreditCardExpDate4DigitYear
        | HtmlFieldType::kCreditCardExpMonth
        | HtmlFieldType::kCreditCardExpYear
        | HtmlFieldType::kCreditCardExp2DigitYear
        | HtmlFieldType::kCreditCardExp4DigitYear
        | HtmlFieldType::kCreditCardVerificationCode
        | HtmlFieldType::kCreditCardType => FieldTypeGroup::CreditCard,

        HtmlFieldType::kTransactionAmount | HtmlFieldType::kTransactionCurrency => {
            FieldTypeGroup::Transaction
        }

        HtmlFieldType::kTel
        | HtmlFieldType::kTelCountryCode
        | HtmlFieldType::kTelNational
        | HtmlFieldType::kTelAreaCode
        | HtmlFieldType::kTelLocal
        | HtmlFieldType::kTelLocalPrefix
        | HtmlFieldType::kTelLocalSuffix
        | HtmlFieldType::kTelExtension => FieldTypeGroup::Phone,

        HtmlFieldType::kEmail => FieldTypeGroup::Email,

        HtmlFieldType::kBirthdateDay
        | HtmlFieldType::kBirthdateMonth
        | HtmlFieldType::kBirthdateYear => FieldTypeGroup::NoGroup,

        HtmlFieldType::kOneTimeCode => FieldTypeGroup::OneTimePassword,

        HtmlFieldType::kMerchantPromoCode => FieldTypeGroup::NoGroup,

        HtmlFieldType::kIban => FieldTypeGroup::Iban,

        HtmlFieldType::kUnspecified | HtmlFieldType::kUnrecognized => FieldTypeGroup::NoGroup,
    }
}

/// `HtmlFieldTypeToBestCorrespondingFieldType`. Not all HTML field types have
/// a corresponding field type.
pub fn html_field_type_to_best_corresponding_field_type(field_type: HtmlFieldType) -> FieldType {
    match field_type {
        HtmlFieldType::kUnspecified => FieldType::UNKNOWN_TYPE,
        HtmlFieldType::kName => FieldType::NAME_FULL,
        HtmlFieldType::kHonorificPrefix => FieldType::NAME_HONORIFIC_PREFIX,
        HtmlFieldType::kGivenName => FieldType::NAME_FIRST,
        HtmlFieldType::kAdditionalName => FieldType::NAME_MIDDLE,
        HtmlFieldType::kFamilyName => FieldType::NAME_LAST,
        HtmlFieldType::kOrganization => FieldType::COMPANY_NAME,
        HtmlFieldType::kStreetAddress => FieldType::ADDRESS_HOME_STREET_ADDRESS,
        HtmlFieldType::kAddressLine1 => FieldType::ADDRESS_HOME_LINE1,
        HtmlFieldType::kAddressLine2 => FieldType::ADDRESS_HOME_LINE2,
        HtmlFieldType::kAddressLine3 => FieldType::ADDRESS_HOME_LINE3,
        HtmlFieldType::kAddressLevel1 => FieldType::ADDRESS_HOME_STATE,
        HtmlFieldType::kAddressLevel2 => FieldType::ADDRESS_HOME_CITY,
        HtmlFieldType::kAddressLevel3 => FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY,
        HtmlFieldType::kCountryCode | HtmlFieldType::kCountryName => {
            FieldType::ADDRESS_HOME_COUNTRY
        }
        HtmlFieldType::kPostalCode => FieldType::ADDRESS_HOME_ZIP,
        HtmlFieldType::kCreditCardNameFull => FieldType::CREDIT_CARD_NAME_FULL,
        HtmlFieldType::kCreditCardNameFirst => FieldType::CREDIT_CARD_NAME_FIRST,
        HtmlFieldType::kCreditCardNameLast => FieldType::CREDIT_CARD_NAME_LAST,
        HtmlFieldType::kCreditCardNumber => FieldType::CREDIT_CARD_NUMBER,
        HtmlFieldType::kCreditCardExp => FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR,
        HtmlFieldType::kCreditCardExpMonth => FieldType::CREDIT_CARD_EXP_MONTH,
        HtmlFieldType::kCreditCardExpYear => FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        HtmlFieldType::kCreditCardVerificationCode => FieldType::CREDIT_CARD_VERIFICATION_CODE,
        HtmlFieldType::kCreditCardType => FieldType::CREDIT_CARD_TYPE,
        HtmlFieldType::kTel => FieldType::PHONE_HOME_WHOLE_NUMBER,
        HtmlFieldType::kTelCountryCode => FieldType::PHONE_HOME_COUNTRY_CODE,
        HtmlFieldType::kTelNational => FieldType::PHONE_HOME_CITY_AND_NUMBER,
        HtmlFieldType::kTelAreaCode => FieldType::PHONE_HOME_CITY_CODE,
        HtmlFieldType::kTelLocal => FieldType::PHONE_HOME_NUMBER,
        HtmlFieldType::kTelLocalPrefix => FieldType::PHONE_HOME_NUMBER_PREFIX,
        HtmlFieldType::kTelLocalSuffix => FieldType::PHONE_HOME_NUMBER_SUFFIX,
        HtmlFieldType::kTelExtension => FieldType::PHONE_HOME_EXTENSION,
        HtmlFieldType::kEmail => FieldType::EMAIL_ADDRESS,
        HtmlFieldType::kAdditionalNameInitial => FieldType::NAME_MIDDLE_INITIAL,
        HtmlFieldType::kCreditCardExpDate2DigitYear => FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR,
        HtmlFieldType::kCreditCardExpDate4DigitYear => FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR,
        HtmlFieldType::kCreditCardExp2DigitYear => FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR,
        HtmlFieldType::kCreditCardExp4DigitYear => FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        HtmlFieldType::kOneTimeCode => FieldType::ONE_TIME_CODE,
        HtmlFieldType::kIban => FieldType::IBAN_VALUE,
        // These types aren't stored; they're transient.
        HtmlFieldType::kBirthdateDay
        | HtmlFieldType::kBirthdateMonth
        | HtmlFieldType::kBirthdateYear
        | HtmlFieldType::kTransactionAmount
        | HtmlFieldType::kTransactionCurrency
        | HtmlFieldType::kMerchantPromoCode => FieldType::UNKNOWN_TYPE,
        HtmlFieldType::kUnrecognized => FieldType::UNKNOWN_TYPE,
    }
}

/// `GroupTypeOfFieldType`. Returns `NoGroup` for `MAX_VALID_FIELD_TYPE`, where
/// the C++ reaches `NOTREACHED()`.
pub const fn group_type_of_field_type(field_type: FieldType) -> FieldTypeGroup {
    match field_type {
        FieldType::NAME_HONORIFIC_PREFIX
        | FieldType::NAME_FIRST
        | FieldType::NAME_MIDDLE
        | FieldType::NAME_LAST
        | FieldType::NAME_LAST_FIRST
        | FieldType::NAME_LAST_SECOND
        | FieldType::NAME_LAST_CONJUNCTION
        | FieldType::NAME_MIDDLE_INITIAL
        | FieldType::NAME_FULL
        | FieldType::NAME_SUFFIX
        | FieldType::ALTERNATIVE_FAMILY_NAME
        | FieldType::ALTERNATIVE_GIVEN_NAME
        | FieldType::ALTERNATIVE_FULL_NAME => FieldTypeGroup::Name,

        FieldType::EMAIL_ADDRESS
        | FieldType::USERNAME_AND_EMAIL_ADDRESS
        | FieldType::EMAIL_OR_LOYALTY_MEMBERSHIP_ID => FieldTypeGroup::Email,

        FieldType::PHONE_HOME_NUMBER
        | FieldType::PHONE_HOME_NUMBER_PREFIX
        | FieldType::PHONE_HOME_NUMBER_SUFFIX
        | FieldType::PHONE_HOME_CITY_CODE
        | FieldType::PHONE_HOME_CITY_CODE_WITH_TRUNK_PREFIX
        | FieldType::PHONE_HOME_COUNTRY_CODE
        | FieldType::PHONE_HOME_CITY_AND_NUMBER
        | FieldType::PHONE_HOME_CITY_AND_NUMBER_WITHOUT_TRUNK_PREFIX
        | FieldType::PHONE_HOME_WHOLE_NUMBER
        | FieldType::PHONE_HOME_EXTENSION => FieldTypeGroup::Phone,

        FieldType::ADDRESS_HOME_LINE1
        | FieldType::ADDRESS_HOME_LINE2
        | FieldType::ADDRESS_HOME_LINE3
        | FieldType::ADDRESS_HOME_APT
        | FieldType::ADDRESS_HOME_APT_NUM
        | FieldType::ADDRESS_HOME_APT_TYPE
        | FieldType::ADDRESS_HOME_CITY
        | FieldType::ADDRESS_HOME_STATE
        | FieldType::ADDRESS_HOME_ZIP
        | FieldType::ADDRESS_HOME_ZIP_AND_CITY
        | FieldType::ADDRESS_HOME_ZIP_PREFIX
        | FieldType::ADDRESS_HOME_ZIP_SUFFIX
        | FieldType::ADDRESS_HOME_COUNTRY
        | FieldType::ADDRESS_HOME_STREET_ADDRESS
        | FieldType::ADDRESS_HOME_SORTING_CODE
        | FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY
        | FieldType::ADDRESS_HOME_DEPENDENT_SUB_LOCALITY
        | FieldType::ADDRESS_HOME_STREET_NAME
        | FieldType::ADDRESS_HOME_HOUSE_NUMBER
        | FieldType::ADDRESS_HOME_SUBPREMISE
        | FieldType::ADDRESS_HOME_OTHER_SUBUNIT
        | FieldType::ADDRESS_HOME_ADDRESS
        | FieldType::ADDRESS_HOME_ADDRESS_WITH_NAME
        | FieldType::ADDRESS_HOME_FLOOR
        | FieldType::ADDRESS_HOME_LANDMARK
        | FieldType::ADDRESS_HOME_BETWEEN_STREETS
        | FieldType::ADDRESS_HOME_BETWEEN_STREETS_1
        | FieldType::ADDRESS_HOME_BETWEEN_STREETS_2
        | FieldType::ADDRESS_HOME_ADMIN_LEVEL2
        | FieldType::ADDRESS_HOME_STREET_LOCATION
        | FieldType::ADDRESS_HOME_OVERFLOW
        | FieldType::ADDRESS_HOME_OVERFLOW_AND_LANDMARK
        | FieldType::ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK
        | FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY
        | FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK
        | FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK
        | FieldType::DELIVERY_INSTRUCTIONS
        | FieldType::ADDRESS_HOME_HOUSE_NUMBER_AND_APT => FieldTypeGroup::Address,

        FieldType::CREDIT_CARD_NAME_FULL
        | FieldType::CREDIT_CARD_NAME_FIRST
        | FieldType::CREDIT_CARD_NAME_LAST
        | FieldType::CREDIT_CARD_NUMBER
        | FieldType::CREDIT_CARD_EXP_MONTH
        | FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR
        | FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR
        | FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR
        | FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR
        | FieldType::CREDIT_CARD_TYPE
        | FieldType::CREDIT_CARD_VERIFICATION_CODE => FieldTypeGroup::CreditCard,

        FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE => FieldTypeGroup::StandaloneCvcField,

        FieldType::IBAN_VALUE => FieldTypeGroup::Iban,

        FieldType::COMPANY_NAME => FieldTypeGroup::Company,

        FieldType::PASSPORT_NUMBER
        | FieldType::PASSPORT_ISSUING_COUNTRY
        | FieldType::PASSPORT_EXPIRATION_DATE
        | FieldType::PASSPORT_ISSUE_DATE
        | FieldType::VEHICLE_LICENSE_PLATE
        | FieldType::VEHICLE_VIN
        | FieldType::VEHICLE_MAKE
        | FieldType::VEHICLE_MODEL
        | FieldType::VEHICLE_YEAR
        | FieldType::VEHICLE_PLATE_STATE
        | FieldType::DRIVERS_LICENSE_REGION
        | FieldType::DRIVERS_LICENSE_NUMBER
        | FieldType::DRIVERS_LICENSE_EXPIRATION_DATE
        | FieldType::DRIVERS_LICENSE_ISSUE_DATE
        | FieldType::NATIONAL_ID_CARD_NUMBER
        | FieldType::NATIONAL_ID_CARD_ISSUE_DATE
        | FieldType::NATIONAL_ID_CARD_EXPIRATION_DATE
        | FieldType::NATIONAL_ID_CARD_ISSUING_COUNTRY
        | FieldType::REDRESS_NUMBER
        | FieldType::KNOWN_TRAVELER_NUMBER
        | FieldType::KNOWN_TRAVELER_NUMBER_EXPIRATION_DATE
        | FieldType::FLIGHT_RESERVATION_FLIGHT_NUMBER
        | FieldType::FLIGHT_RESERVATION_TICKET_NUMBER
        | FieldType::FLIGHT_RESERVATION_CONFIRMATION_CODE
        | FieldType::FLIGHT_RESERVATION_DEPARTURE_AIRPORT
        | FieldType::FLIGHT_RESERVATION_ARRIVAL_AIRPORT
        | FieldType::FLIGHT_RESERVATION_DEPARTURE_DATE
        | FieldType::ORDER_ID
        | FieldType::ORDER_DATE
        | FieldType::ORDER_MERCHANT_NAME
        | FieldType::SHIPMENT_TRACKING_NUMBER => FieldTypeGroup::AutofillAi,

        FieldType::PASSWORD
        | FieldType::ACCOUNT_CREATION_PASSWORD
        | FieldType::NOT_ACCOUNT_CREATION_PASSWORD
        | FieldType::NEW_PASSWORD
        | FieldType::PROBABLY_NEW_PASSWORD
        | FieldType::NOT_NEW_PASSWORD
        | FieldType::CONFIRMATION_PASSWORD
        | FieldType::NOT_PASSWORD
        | FieldType::SINGLE_USERNAME
        | FieldType::NOT_USERNAME
        | FieldType::SINGLE_USERNAME_FORGOT_PASSWORD
        | FieldType::SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES => FieldTypeGroup::PasswordField,

        FieldType::NO_SERVER_DATA
        | FieldType::EMPTY_TYPE
        | FieldType::AMBIGUOUS_TYPE
        | FieldType::MERCHANT_EMAIL_SIGNUP
        | FieldType::MERCHANT_PROMO_CODE => FieldTypeGroup::NoGroup,

        FieldType::ONE_TIME_CODE => FieldTypeGroup::OneTimePassword,

        FieldType::LOYALTY_MEMBERSHIP_ID
        | FieldType::LOYALTY_MEMBERSHIP_PROGRAM
        | FieldType::LOYALTY_MEMBERSHIP_PROVIDER => FieldTypeGroup::LoyaltyCard,

        FieldType::USERNAME => FieldTypeGroup::UsernameField,

        FieldType::PRICE | FieldType::SEARCH_TERM | FieldType::NUMERIC_QUANTITY => {
            FieldTypeGroup::Unfillable
        }

        FieldType::UNKNOWN_TYPE => FieldTypeGroup::NoGroup,

        // `MAX_VALID_FIELD_TYPE` is not a field type. The C++ reaches
        // `NOTREACHED()` here.
        FieldType::MAX_VALID_FIELD_TYPE => FieldTypeGroup::NoGroup,
    }
}

/// `FieldTypesOfGroup`: the field types of `group`. The C++ precomputes the
/// same table.
pub fn field_types_of_group(group: FieldTypeGroup) -> FieldTypeSet {
    let mut set = FieldTypeSet::default();
    for field_type in FieldTypeSet::all().iter() {
        if group_type_of_field_type(field_type) == group {
            set.insert(field_type);
        }
    }
    set
}

/// `DetermineExpirationYearLength` of `field_type_util.cc`, which is not in
/// this slice. It returns the number of digits of the expiration year for
/// `assumed_field_type`: 2 or 4. For any other field type the C++ reaches
/// `NOTREACHED()`, and this returns `None`.
pub fn determine_expiration_year_length(assumed_field_type: FieldType) -> Option<usize> {
    match assumed_field_type {
        FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR => Some(2),
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR => Some(4),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
