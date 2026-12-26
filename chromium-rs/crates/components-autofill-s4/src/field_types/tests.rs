// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/field_types_unittest.cc`. The two
//! expiration year tests call [`determine_expiration_year_length`], which is
//! defined in the parent module.

use std::collections::{BTreeMap, BTreeSet};

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::HtmlFieldType;

use super::*;

#[test]
fn type_string_conversion() {
    assert_eq!(
        type_name_to_field_type(field_type_to_string_view(FieldType::NO_SERVER_DATA)),
        FieldType::NO_SERVER_DATA
    );
    for raw in 0..FieldType::MAX_VALID_FIELD_TYPE as i32 {
        if let Some(field_type) = to_safe_field_type(raw) {
            assert_eq!(
                type_name_to_field_type(field_type_to_string_view(field_type)),
                field_type
            );
        }
    }
}

#[test]
fn is_valid_field_type() {
    let k_valid_field_types: BTreeSet<i32> = [
        FieldType::NO_SERVER_DATA,
        FieldType::UNKNOWN_TYPE,
        FieldType::EMPTY_TYPE,
        FieldType::NAME_FIRST,
        FieldType::NAME_MIDDLE,
        FieldType::NAME_LAST,
        FieldType::NAME_MIDDLE_INITIAL,
        FieldType::NAME_FULL,
        FieldType::NAME_SUFFIX,
        FieldType::ALTERNATIVE_FULL_NAME,
        FieldType::ALTERNATIVE_GIVEN_NAME,
        FieldType::ALTERNATIVE_FAMILY_NAME,
        FieldType::EMAIL_ADDRESS,
        FieldType::PHONE_HOME_NUMBER,
        FieldType::PHONE_HOME_NUMBER_PREFIX,
        FieldType::PHONE_HOME_NUMBER_SUFFIX,
        FieldType::PHONE_HOME_CITY_CODE,
        FieldType::PHONE_HOME_CITY_CODE_WITH_TRUNK_PREFIX,
        FieldType::PHONE_HOME_COUNTRY_CODE,
        FieldType::PHONE_HOME_CITY_AND_NUMBER,
        FieldType::PHONE_HOME_CITY_AND_NUMBER_WITHOUT_TRUNK_PREFIX,
        FieldType::PHONE_HOME_WHOLE_NUMBER,
        FieldType::ADDRESS_HOME_LINE1,
        FieldType::ADDRESS_HOME_LINE2,
        FieldType::ADDRESS_HOME_APT,
        FieldType::ADDRESS_HOME_APT_NUM,
        FieldType::ADDRESS_HOME_APT_TYPE,
        FieldType::ADDRESS_HOME_CITY,
        FieldType::ADDRESS_HOME_STATE,
        FieldType::ADDRESS_HOME_ZIP,
        FieldType::ADDRESS_HOME_COUNTRY,
        FieldType::CREDIT_CARD_NAME_FULL,
        FieldType::CREDIT_CARD_NUMBER,
        FieldType::CREDIT_CARD_EXP_MONTH,
        FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR,
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
        FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR,
        FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR,
        FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE,
        FieldType::CREDIT_CARD_TYPE,
        FieldType::CREDIT_CARD_VERIFICATION_CODE,
        FieldType::COMPANY_NAME,
        FieldType::MERCHANT_EMAIL_SIGNUP,
        FieldType::MERCHANT_PROMO_CODE,
        FieldType::PASSWORD,
        FieldType::ACCOUNT_CREATION_PASSWORD,
        FieldType::ADDRESS_HOME_STREET_ADDRESS,
        FieldType::ADDRESS_HOME_SORTING_CODE,
        FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY,
        FieldType::ADDRESS_HOME_LINE3,
        FieldType::NOT_ACCOUNT_CREATION_PASSWORD,
        FieldType::USERNAME,
        FieldType::USERNAME_AND_EMAIL_ADDRESS,
        FieldType::NEW_PASSWORD,
        FieldType::PROBABLY_NEW_PASSWORD,
        FieldType::NOT_NEW_PASSWORD,
        FieldType::CREDIT_CARD_NAME_FIRST,
        FieldType::CREDIT_CARD_NAME_LAST,
        FieldType::PHONE_HOME_EXTENSION,
        FieldType::CONFIRMATION_PASSWORD,
        FieldType::AMBIGUOUS_TYPE,
        FieldType::SEARCH_TERM,
        FieldType::PRICE,
        FieldType::NOT_PASSWORD,
        FieldType::SINGLE_USERNAME,
        FieldType::NOT_USERNAME,
        FieldType::IBAN_VALUE,
        FieldType::ADDRESS_HOME_STREET_NAME,
        FieldType::ADDRESS_HOME_HOUSE_NUMBER,
        FieldType::ADDRESS_HOME_HOUSE_NUMBER_AND_APT,
        FieldType::ADDRESS_HOME_SUBPREMISE,
        FieldType::ADDRESS_HOME_OTHER_SUBUNIT,
        FieldType::NAME_LAST_FIRST,
        FieldType::NAME_LAST_CONJUNCTION,
        FieldType::NAME_LAST_SECOND,
        FieldType::NAME_HONORIFIC_PREFIX,
        FieldType::ADDRESS_HOME_ADDRESS,
        FieldType::ADDRESS_HOME_ADDRESS_WITH_NAME,
        FieldType::ADDRESS_HOME_FLOOR,
        FieldType::NUMERIC_QUANTITY,
        FieldType::ONE_TIME_CODE,
        FieldType::ADDRESS_HOME_LANDMARK,
        FieldType::ADDRESS_HOME_BETWEEN_STREETS,
        FieldType::ADDRESS_HOME_ADMIN_LEVEL2,
        FieldType::DELIVERY_INSTRUCTIONS,
        FieldType::ADDRESS_HOME_OVERFLOW,
        FieldType::ADDRESS_HOME_STREET_LOCATION,
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_1,
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_2,
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK,
        FieldType::ADDRESS_HOME_OVERFLOW_AND_LANDMARK,
        FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY,
        FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK,
        FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK,
        FieldType::ADDRESS_HOME_DEPENDENT_SUB_LOCALITY,
        FieldType::SINGLE_USERNAME_FORGOT_PASSWORD,
        FieldType::SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES,
        FieldType::PASSPORT_NUMBER,
        FieldType::PASSPORT_ISSUING_COUNTRY,
        FieldType::PASSPORT_EXPIRATION_DATE,
        FieldType::PASSPORT_ISSUE_DATE,
        FieldType::LOYALTY_MEMBERSHIP_PROGRAM,
        FieldType::LOYALTY_MEMBERSHIP_PROVIDER,
        FieldType::LOYALTY_MEMBERSHIP_ID,
        FieldType::VEHICLE_LICENSE_PLATE,
        FieldType::VEHICLE_VIN,
        FieldType::VEHICLE_MAKE,
        FieldType::VEHICLE_MODEL,
        FieldType::DRIVERS_LICENSE_REGION,
        FieldType::DRIVERS_LICENSE_NUMBER,
        FieldType::DRIVERS_LICENSE_EXPIRATION_DATE,
        FieldType::DRIVERS_LICENSE_ISSUE_DATE,
        FieldType::VEHICLE_YEAR,
        FieldType::VEHICLE_PLATE_STATE,
        FieldType::EMAIL_OR_LOYALTY_MEMBERSHIP_ID,
        FieldType::NATIONAL_ID_CARD_NUMBER,
        FieldType::NATIONAL_ID_CARD_EXPIRATION_DATE,
        FieldType::NATIONAL_ID_CARD_ISSUE_DATE,
        FieldType::NATIONAL_ID_CARD_ISSUING_COUNTRY,
        FieldType::REDRESS_NUMBER,
        FieldType::KNOWN_TRAVELER_NUMBER,
        FieldType::KNOWN_TRAVELER_NUMBER_EXPIRATION_DATE,
        FieldType::ADDRESS_HOME_ZIP_PREFIX,
        FieldType::ADDRESS_HOME_ZIP_SUFFIX,
        FieldType::FLIGHT_RESERVATION_FLIGHT_NUMBER,
        FieldType::FLIGHT_RESERVATION_CONFIRMATION_CODE,
        FieldType::FLIGHT_RESERVATION_TICKET_NUMBER,
        FieldType::FLIGHT_RESERVATION_DEPARTURE_AIRPORT,
        FieldType::FLIGHT_RESERVATION_ARRIVAL_AIRPORT,
        FieldType::FLIGHT_RESERVATION_DEPARTURE_DATE,
        FieldType::ADDRESS_HOME_ZIP_AND_CITY,
        FieldType::ORDER_ID,
        FieldType::ORDER_DATE,
        FieldType::ORDER_MERCHANT_NAME,
        FieldType::SHIPMENT_TRACKING_NUMBER,
    ]
    .into_iter()
    .map(|t| t as i32)
    .collect();

    assert_eq!(FieldType::MAX_VALID_FIELD_TYPE as i32, 222);
    let k_invalid_value = 123456;
    assert!(!k_valid_field_types.contains(&k_invalid_value));
    for raw in -10..(FieldType::MAX_VALID_FIELD_TYPE as i32 + 10) {
        if k_valid_field_types.contains(&raw) {
            assert_eq!(to_safe_field_type(raw).map(|t| t as i32), Some(raw));
        } else {
            assert_eq!(to_safe_field_type(raw), None, "raw value {raw}");
        }
    }
}

#[test]
fn to_safe_html_field_type_matches_known_enum_values() {
    // `ToSafeHtmlFieldType()` is equivalent to `mojom::IsKnownEnumValue()`.
    // The mojom tables are not in the crate, so this compares with the
    // generated `HtmlFieldType::from_i32()`, which lists the known numbers.
    let min = HtmlFieldType::kUnspecified as i32;
    let max = HtmlFieldType::kMaxValue as i32;
    for raw in (min - 1)..=(max + 1) {
        assert_eq!(
            to_safe_html_field_type(raw).is_some(),
            HtmlFieldType::from_i32(raw).is_some(),
            "raw value {raw}"
        );
    }
}

#[test]
fn every_enumerator_except_max_has_a_unique_name() {
    // `FieldTypeToStringView` relies on the names being unique and complete.
    let mut names: BTreeMap<&str, FieldType> = BTreeMap::new();
    let mut values: BTreeSet<FieldType> = BTreeSet::new();
    for (name, field_type) in TYPE_NAMES {
        assert!(
            names.insert(name, *field_type).is_none(),
            "duplicate {name}"
        );
        assert!(values.insert(*field_type), "duplicate value for {name}");
    }
    for field_type in FieldType::ALL {
        if *field_type != FieldType::MAX_VALID_FIELD_TYPE {
            assert!(
                !field_type_to_string_view(*field_type).is_empty(),
                "{field_type:?} has no name"
            );
        }
    }
    assert_eq!(
        field_type_to_string_view(FieldType::MAX_VALID_FIELD_TYPE),
        ""
    );
}

#[test]
fn field_types_of_group_partitions_valid_types() {
    let mut total = 0;
    for group in FieldTypeGroup::ALL {
        let set = field_types_of_group(group);
        total += set.size();
        for field_type in set.iter() {
            assert_eq!(group_type_of_field_type(field_type), group);
        }
    }
    assert_eq!(total, FieldTypeSet::all().size());
}

#[test]
fn test_with_2_digit_expiration_year() {
    let assumed_field_type = to_safe_field_type(FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR as i32)
        .unwrap_or(FieldType::NO_SERVER_DATA);
    assert_eq!(
        determine_expiration_year_length(assumed_field_type),
        Some(2)
    );
}

#[test]
fn test_with_4_digit_expiration_year() {
    let assumed_field_type = to_safe_field_type(FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR as i32)
        .unwrap_or(FieldType::NO_SERVER_DATA);
    assert_eq!(
        determine_expiration_year_length(assumed_field_type),
        Some(4)
    );
}
