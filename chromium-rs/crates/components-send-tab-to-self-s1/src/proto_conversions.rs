// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/send_tab_to_self/proto_conversions.h` and `.cc`.

use chromium_proto::components::sync::protocol::send_tab_to_self_specifics as pb;
use chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormField_AutofillFieldType;
use chromium_proto::wire::Message;
use components_autofill_s4::field_types::{is_fillable_field_type, FieldType};
use components_autofill_s8::form_field_data::{
    form_control_type_to_string, string_to_form_control_type_discouraged,
};
use components_autofill_s8::signatures::{FieldSignature, FormSignature};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::page_context::{
    FormField, FormFieldAutofillSignature, FormFieldInfo, PageContext, ScrollPosition,
    TextFragmentData,
};

/// `send_tab_to_self::AutofillFieldTypeToProto`: the proto value of a fillable
/// field type, or `None` for a type that is not fillable.
pub fn autofill_field_type_to_proto(field_type: FieldType) -> Option<FormField_AutofillFieldType> {
    if !is_fillable_field_type(field_type) {
        return None;
    }
    match field_type {
        FieldType::NAME_HONORIFIC_PREFIX => {
            Some(FormField_AutofillFieldType::NAME_HONORIFIC_PREFIX)
        }
        FieldType::NAME_FIRST => Some(FormField_AutofillFieldType::NAME_FIRST),
        FieldType::NAME_MIDDLE => Some(FormField_AutofillFieldType::NAME_MIDDLE),
        FieldType::NAME_LAST => Some(FormField_AutofillFieldType::NAME_LAST),
        FieldType::NAME_LAST_FIRST => Some(FormField_AutofillFieldType::NAME_LAST_FIRST),
        FieldType::NAME_LAST_CONJUNCTION => {
            Some(FormField_AutofillFieldType::NAME_LAST_CONJUNCTION)
        }
        FieldType::NAME_LAST_SECOND => Some(FormField_AutofillFieldType::NAME_LAST_SECOND),
        FieldType::NAME_MIDDLE_INITIAL => Some(FormField_AutofillFieldType::NAME_MIDDLE_INITIAL),
        FieldType::NAME_FULL => Some(FormField_AutofillFieldType::NAME_FULL),
        FieldType::NAME_SUFFIX => Some(FormField_AutofillFieldType::NAME_SUFFIX),
        FieldType::ALTERNATIVE_FULL_NAME => {
            Some(FormField_AutofillFieldType::ALTERNATIVE_FULL_NAME)
        }
        FieldType::ALTERNATIVE_FAMILY_NAME => {
            Some(FormField_AutofillFieldType::ALTERNATIVE_FAMILY_NAME)
        }
        FieldType::ALTERNATIVE_GIVEN_NAME => {
            Some(FormField_AutofillFieldType::ALTERNATIVE_GIVEN_NAME)
        }
        FieldType::EMAIL_ADDRESS => Some(FormField_AutofillFieldType::EMAIL_ADDRESS),
        FieldType::USERNAME_AND_EMAIL_ADDRESS => {
            Some(FormField_AutofillFieldType::USERNAME_AND_EMAIL_ADDRESS)
        }
        FieldType::PHONE_HOME_NUMBER => Some(FormField_AutofillFieldType::PHONE_HOME_NUMBER),
        FieldType::PHONE_HOME_NUMBER_PREFIX => {
            Some(FormField_AutofillFieldType::PHONE_HOME_NUMBER_PREFIX)
        }
        FieldType::PHONE_HOME_NUMBER_SUFFIX => {
            Some(FormField_AutofillFieldType::PHONE_HOME_NUMBER_SUFFIX)
        }
        FieldType::PHONE_HOME_CITY_CODE => Some(FormField_AutofillFieldType::PHONE_HOME_CITY_CODE),
        FieldType::PHONE_HOME_CITY_CODE_WITH_TRUNK_PREFIX => {
            Some(FormField_AutofillFieldType::PHONE_HOME_CITY_CODE_WITH_TRUNK_PREFIX)
        }
        FieldType::PHONE_HOME_COUNTRY_CODE => {
            Some(FormField_AutofillFieldType::PHONE_HOME_COUNTRY_CODE)
        }
        FieldType::PHONE_HOME_CITY_AND_NUMBER => {
            Some(FormField_AutofillFieldType::PHONE_HOME_CITY_AND_NUMBER)
        }
        FieldType::PHONE_HOME_CITY_AND_NUMBER_WITHOUT_TRUNK_PREFIX => {
            Some(FormField_AutofillFieldType::PHONE_HOME_CITY_AND_NUMBER_WITHOUT_TRUNK_PREFIX)
        }
        FieldType::PHONE_HOME_WHOLE_NUMBER => {
            Some(FormField_AutofillFieldType::PHONE_HOME_WHOLE_NUMBER)
        }
        FieldType::PHONE_HOME_EXTENSION => Some(FormField_AutofillFieldType::PHONE_HOME_EXTENSION),
        FieldType::ADDRESS_HOME_LINE1 => Some(FormField_AutofillFieldType::ADDRESS_HOME_LINE1),
        FieldType::ADDRESS_HOME_LINE2 => Some(FormField_AutofillFieldType::ADDRESS_HOME_LINE2),
        FieldType::ADDRESS_HOME_LINE3 => Some(FormField_AutofillFieldType::ADDRESS_HOME_LINE3),
        FieldType::ADDRESS_HOME_APT => Some(FormField_AutofillFieldType::ADDRESS_HOME_APT),
        FieldType::ADDRESS_HOME_APT_NUM => Some(FormField_AutofillFieldType::ADDRESS_HOME_APT_NUM),
        FieldType::ADDRESS_HOME_APT_TYPE => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_APT_TYPE)
        }
        FieldType::ADDRESS_HOME_HOUSE_NUMBER_AND_APT => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_HOUSE_NUMBER_AND_APT)
        }
        FieldType::ADDRESS_HOME_CITY => Some(FormField_AutofillFieldType::ADDRESS_HOME_CITY),
        FieldType::ADDRESS_HOME_STATE => Some(FormField_AutofillFieldType::ADDRESS_HOME_STATE),
        FieldType::ADDRESS_HOME_ZIP => Some(FormField_AutofillFieldType::ADDRESS_HOME_ZIP),
        FieldType::ADDRESS_HOME_ZIP_PREFIX => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_ZIP_PREFIX)
        }
        FieldType::ADDRESS_HOME_ZIP_SUFFIX => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_ZIP_SUFFIX)
        }
        FieldType::ADDRESS_HOME_ZIP_AND_CITY => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_ZIP_AND_CITY)
        }
        FieldType::ADDRESS_HOME_COUNTRY => Some(FormField_AutofillFieldType::ADDRESS_HOME_COUNTRY),
        FieldType::ADDRESS_HOME_STREET_ADDRESS => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_STREET_ADDRESS)
        }
        FieldType::ADDRESS_HOME_SORTING_CODE => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_SORTING_CODE)
        }
        FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_DEPENDENT_LOCALITY)
        }
        FieldType::ADDRESS_HOME_DEPENDENT_SUB_LOCALITY => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_DEPENDENT_SUB_LOCALITY)
        }
        FieldType::ADDRESS_HOME_STREET_NAME => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_STREET_NAME)
        }
        FieldType::ADDRESS_HOME_HOUSE_NUMBER => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_HOUSE_NUMBER)
        }
        FieldType::ADDRESS_HOME_STREET_LOCATION => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_STREET_LOCATION)
        }
        FieldType::ADDRESS_HOME_SUBPREMISE => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_SUBPREMISE)
        }
        FieldType::ADDRESS_HOME_OTHER_SUBUNIT => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_OTHER_SUBUNIT)
        }
        FieldType::ADDRESS_HOME_ADDRESS => Some(FormField_AutofillFieldType::ADDRESS_HOME_ADDRESS),
        FieldType::ADDRESS_HOME_ADDRESS_WITH_NAME => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_ADDRESS_WITH_NAME)
        }
        FieldType::ADDRESS_HOME_FLOOR => Some(FormField_AutofillFieldType::ADDRESS_HOME_FLOOR),
        FieldType::ADDRESS_HOME_LANDMARK => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_LANDMARK)
        }
        FieldType::ADDRESS_HOME_BETWEEN_STREETS => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_BETWEEN_STREETS)
        }
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_1 => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_BETWEEN_STREETS_1)
        }
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_2 => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_BETWEEN_STREETS_2)
        }
        FieldType::ADDRESS_HOME_ADMIN_LEVEL2 => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_ADMIN_LEVEL2)
        }
        FieldType::ADDRESS_HOME_OVERFLOW => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_OVERFLOW)
        }
        FieldType::ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_BETWEEN_STREETS_OR_LANDMARK)
        }
        FieldType::ADDRESS_HOME_OVERFLOW_AND_LANDMARK => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_OVERFLOW_AND_LANDMARK)
        }
        FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_STREET_LOCATION_AND_LOCALITY)
        }
        FieldType::ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_STREET_LOCATION_AND_LANDMARK)
        }
        FieldType::ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK => {
            Some(FormField_AutofillFieldType::ADDRESS_HOME_DEPENDENT_LOCALITY_AND_LANDMARK)
        }
        FieldType::DELIVERY_INSTRUCTIONS => {
            Some(FormField_AutofillFieldType::DELIVERY_INSTRUCTIONS)
        }
        FieldType::LOYALTY_MEMBERSHIP_PROGRAM => {
            Some(FormField_AutofillFieldType::LOYALTY_MEMBERSHIP_PROGRAM)
        }
        FieldType::LOYALTY_MEMBERSHIP_PROVIDER => {
            Some(FormField_AutofillFieldType::LOYALTY_MEMBERSHIP_PROVIDER)
        }
        FieldType::LOYALTY_MEMBERSHIP_ID => {
            Some(FormField_AutofillFieldType::LOYALTY_MEMBERSHIP_ID)
        }
        FieldType::EMAIL_OR_LOYALTY_MEMBERSHIP_ID => {
            Some(FormField_AutofillFieldType::EMAIL_OR_LOYALTY_MEMBERSHIP_ID)
        }
        FieldType::CREDIT_CARD_NAME_FULL => {
            Some(FormField_AutofillFieldType::CREDIT_CARD_NAME_FULL)
        }
        FieldType::CREDIT_CARD_NAME_FIRST => {
            Some(FormField_AutofillFieldType::CREDIT_CARD_NAME_FIRST)
        }
        FieldType::CREDIT_CARD_NAME_LAST => {
            Some(FormField_AutofillFieldType::CREDIT_CARD_NAME_LAST)
        }
        FieldType::CREDIT_CARD_NUMBER => Some(FormField_AutofillFieldType::CREDIT_CARD_NUMBER),
        FieldType::CREDIT_CARD_EXP_MONTH => {
            Some(FormField_AutofillFieldType::CREDIT_CARD_EXP_MONTH)
        }
        FieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR => {
            Some(FormField_AutofillFieldType::CREDIT_CARD_EXP_2_DIGIT_YEAR)
        }
        FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR => {
            Some(FormField_AutofillFieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR)
        }
        FieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR => {
            Some(FormField_AutofillFieldType::CREDIT_CARD_EXP_DATE_2_DIGIT_YEAR)
        }
        FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR => {
            Some(FormField_AutofillFieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR)
        }
        FieldType::CREDIT_CARD_TYPE => Some(FormField_AutofillFieldType::CREDIT_CARD_TYPE),
        FieldType::CREDIT_CARD_VERIFICATION_CODE => {
            Some(FormField_AutofillFieldType::CREDIT_CARD_VERIFICATION_CODE)
        }
        FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE => {
            Some(FormField_AutofillFieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE)
        }
        FieldType::IBAN_VALUE => Some(FormField_AutofillFieldType::IBAN_VALUE),
        FieldType::COMPANY_NAME => Some(FormField_AutofillFieldType::COMPANY_NAME),
        FieldType::MERCHANT_PROMO_CODE => Some(FormField_AutofillFieldType::MERCHANT_PROMO_CODE),
        FieldType::USERNAME => Some(FormField_AutofillFieldType::USERNAME),
        FieldType::PASSWORD => Some(FormField_AutofillFieldType::PASSWORD),
        FieldType::ACCOUNT_CREATION_PASSWORD => {
            Some(FormField_AutofillFieldType::ACCOUNT_CREATION_PASSWORD)
        }
        FieldType::CONFIRMATION_PASSWORD => {
            Some(FormField_AutofillFieldType::CONFIRMATION_PASSWORD)
        }
        FieldType::SINGLE_USERNAME => Some(FormField_AutofillFieldType::SINGLE_USERNAME),
        FieldType::SINGLE_USERNAME_FORGOT_PASSWORD => {
            Some(FormField_AutofillFieldType::SINGLE_USERNAME_FORGOT_PASSWORD)
        }
        FieldType::SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES => {
            Some(FormField_AutofillFieldType::SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES)
        }
        FieldType::ONE_TIME_CODE => Some(FormField_AutofillFieldType::ONE_TIME_CODE),
        FieldType::DRIVERS_LICENSE_EXPIRATION_DATE => {
            Some(FormField_AutofillFieldType::DRIVERS_LICENSE_EXPIRATION_DATE)
        }
        FieldType::DRIVERS_LICENSE_ISSUE_DATE => {
            Some(FormField_AutofillFieldType::DRIVERS_LICENSE_ISSUE_DATE)
        }
        FieldType::DRIVERS_LICENSE_NUMBER => {
            Some(FormField_AutofillFieldType::DRIVERS_LICENSE_NUMBER)
        }
        FieldType::DRIVERS_LICENSE_REGION => {
            Some(FormField_AutofillFieldType::DRIVERS_LICENSE_REGION)
        }
        FieldType::PASSPORT_EXPIRATION_DATE => {
            Some(FormField_AutofillFieldType::PASSPORT_EXPIRATION_DATE)
        }
        FieldType::PASSPORT_ISSUE_DATE => Some(FormField_AutofillFieldType::PASSPORT_ISSUE_DATE),
        FieldType::PASSPORT_ISSUING_COUNTRY => {
            Some(FormField_AutofillFieldType::PASSPORT_ISSUING_COUNTRY)
        }
        FieldType::PASSPORT_NUMBER => Some(FormField_AutofillFieldType::PASSPORT_NUMBER),
        FieldType::VEHICLE_LICENSE_PLATE => {
            Some(FormField_AutofillFieldType::VEHICLE_LICENSE_PLATE)
        }
        FieldType::VEHICLE_MAKE => Some(FormField_AutofillFieldType::VEHICLE_MAKE),
        FieldType::VEHICLE_MODEL => Some(FormField_AutofillFieldType::VEHICLE_MODEL),
        FieldType::VEHICLE_PLATE_STATE => Some(FormField_AutofillFieldType::VEHICLE_PLATE_STATE),
        FieldType::VEHICLE_VIN => Some(FormField_AutofillFieldType::VEHICLE_VIN),
        FieldType::VEHICLE_YEAR => Some(FormField_AutofillFieldType::VEHICLE_YEAR),
        FieldType::NATIONAL_ID_CARD_NUMBER => {
            Some(FormField_AutofillFieldType::NATIONAL_ID_CARD_NUMBER)
        }
        FieldType::NATIONAL_ID_CARD_EXPIRATION_DATE => {
            Some(FormField_AutofillFieldType::NATIONAL_ID_CARD_EXPIRATION_DATE)
        }
        FieldType::NATIONAL_ID_CARD_ISSUE_DATE => {
            Some(FormField_AutofillFieldType::NATIONAL_ID_CARD_ISSUE_DATE)
        }
        FieldType::NATIONAL_ID_CARD_ISSUING_COUNTRY => {
            Some(FormField_AutofillFieldType::NATIONAL_ID_CARD_ISSUING_COUNTRY)
        }
        FieldType::REDRESS_NUMBER => Some(FormField_AutofillFieldType::REDRESS_NUMBER),
        FieldType::KNOWN_TRAVELER_NUMBER => {
            Some(FormField_AutofillFieldType::KNOWN_TRAVELER_NUMBER)
        }
        FieldType::KNOWN_TRAVELER_NUMBER_EXPIRATION_DATE => {
            Some(FormField_AutofillFieldType::KNOWN_TRAVELER_NUMBER_EXPIRATION_DATE)
        }
        FieldType::FLIGHT_RESERVATION_FLIGHT_NUMBER => {
            Some(FormField_AutofillFieldType::FLIGHT_RESERVATION_FLIGHT_NUMBER)
        }
        FieldType::FLIGHT_RESERVATION_TICKET_NUMBER => {
            Some(FormField_AutofillFieldType::FLIGHT_RESERVATION_TICKET_NUMBER)
        }
        FieldType::FLIGHT_RESERVATION_CONFIRMATION_CODE => {
            Some(FormField_AutofillFieldType::FLIGHT_RESERVATION_CONFIRMATION_CODE)
        }
        FieldType::FLIGHT_RESERVATION_DEPARTURE_AIRPORT => {
            Some(FormField_AutofillFieldType::FLIGHT_RESERVATION_DEPARTURE_AIRPORT)
        }
        FieldType::FLIGHT_RESERVATION_ARRIVAL_AIRPORT => {
            Some(FormField_AutofillFieldType::FLIGHT_RESERVATION_ARRIVAL_AIRPORT)
        }
        FieldType::ORDER_ID => Some(FormField_AutofillFieldType::ORDER_ID),
        FieldType::ORDER_DATE => Some(FormField_AutofillFieldType::ORDER_DATE),
        FieldType::ORDER_MERCHANT_NAME => Some(FormField_AutofillFieldType::ORDER_MERCHANT_NAME),
        FieldType::SHIPMENT_TRACKING_NUMBER => {
            Some(FormField_AutofillFieldType::SHIPMENT_TRACKING_NUMBER)
        }
        // Every fillable type is listed above. The other types returned `None`
        // already.
        _ => None,
    }
}

/// `FormFieldToProto`.
fn form_field_to_proto(field: &FormField) -> pb::FormField {
    let mut pb_field = pb::FormField {
        id_attribute: Some(String::from_utf16_lossy(&field.id_attribute)),
        name_attribute: Some(String::from_utf16_lossy(&field.name_attribute)),
        form_control_type: Some(form_control_type_to_string(field.form_control_type).to_string()),
        value: Some(String::from_utf16_lossy(&field.value)),
        form_signature: Some(field.autofill_signature.form_signature.value()),
        field_signature: Some(field.autofill_signature.field_signature.value()),
        ..Default::default()
    };
    pb_field
        .autofill_types
        .extend(field.autofill_types.iter().copied());
    pb_field
}

/// `FormFieldFromProto`: `None` if the form control type is not known.
fn form_field_from_proto(pb_field: &pb::FormField) -> Option<FormField> {
    let form_control_type =
        string_to_form_control_type_discouraged(pb_field.form_control_type().as_bytes())?;
    let mut field = FormField {
        id_attribute: pb_field.id_attribute().encode_utf16().collect(),
        name_attribute: pb_field.name_attribute().encode_utf16().collect(),
        form_control_type,
        value: pb_field.value().encode_utf16().collect(),
        autofill_signature: FormFieldAutofillSignature {
            form_signature: FormSignature::new(pb_field.form_signature()),
            field_signature: FieldSignature::new(pb_field.field_signature()),
        },
        ..Default::default()
    };
    field
        .autofill_types
        .extend(pb_field.autofill_types.iter().copied());
    Some(field)
}

/// `FormFieldInfoToProto`.
fn form_field_info_to_proto(info: &FormFieldInfo) -> pb::FormFieldInfo {
    pb::FormFieldInfo {
        fields: info.fields.iter().map(form_field_to_proto).collect(),
        ..Default::default()
    }
}

/// `FormFieldInfoFromProto`: fields with an unknown form control type are
/// skipped.
fn form_field_info_from_proto(pb_info: &pb::FormFieldInfo) -> FormFieldInfo {
    FormFieldInfo {
        fields: pb_info
            .fields
            .iter()
            .filter_map(form_field_from_proto)
            .collect(),
    }
}

/// `TextFragmentDataToProto`.
fn text_fragment_data_to_proto(text_fragment: &TextFragmentData) -> pb::TextFragmentData {
    pb::TextFragmentData {
        text_start: Some(text_fragment.text_start.clone()),
        text_end: Some(text_fragment.text_end.clone()),
        prefix: Some(text_fragment.prefix.clone()),
        suffix: Some(text_fragment.suffix.clone()),
        ..Default::default()
    }
}

/// `TextFragmentDataFromProto`.
fn text_fragment_data_from_proto(pb_text_fragment: &pb::TextFragmentData) -> TextFragmentData {
    TextFragmentData::new(
        pb_text_fragment.text_start(),
        pb_text_fragment.text_end(),
        pb_text_fragment.prefix(),
        pb_text_fragment.suffix(),
    )
}

/// `ScrollPositionToProto`: an empty text fragment is not set.
fn scroll_position_to_proto(scroll_position: &ScrollPosition) -> pb::ScrollPosition {
    let mut pb_scroll_position = pb::ScrollPosition::default();
    if !scroll_position.text_fragment.is_empty() {
        pb_scroll_position.text_fragment =
            Some(text_fragment_data_to_proto(&scroll_position.text_fragment));
    }
    pb_scroll_position
}

/// `ScrollPositionFromProto`.
fn scroll_position_from_proto(pb_scroll_position: &pb::ScrollPosition) -> ScrollPosition {
    let mut scroll_position = ScrollPosition::default();
    if pb_scroll_position.has_text_fragment() {
        scroll_position.text_fragment =
            text_fragment_data_from_proto(pb_scroll_position.text_fragment());
    }
    scroll_position
}

/// `send_tab_to_self::PageContextToProto`.
pub fn page_context_to_proto(context: &PageContext, url: &GURL) -> pb::PageContext {
    let mut pb_page_context = pb::PageContext::default();
    if !context.form_field_info.fields.is_empty() {
        pb_page_context.form_field_info = Some(form_field_info_to_proto(&context.form_field_info));
    }
    if !context.scroll_position.is_empty() {
        pb_page_context.scroll_position = Some(scroll_position_to_proto(&context.scroll_position));
    }
    // Avoid populating the page URL (and thus making the proto non-empty) if
    // it's otherwise empty.
    let mut encoded = Vec::new();
    pb_page_context.encode_to(&mut encoded);
    if !encoded.is_empty() {
        // A canonical GURL spec is ASCII.
        pb_page_context.url = Some(String::from_utf8_lossy(url.spec()).into_owned());
    }
    pb_page_context
}

/// `send_tab_to_self::PageContextFromProto`. A page context whose URL is not
/// the URL of the entry is dropped: it returns an empty page context.
pub fn page_context_from_proto(pb_page_context: &pb::PageContext, url: &GURL) -> PageContext {
    if pb_page_context.has_url() && gurl(pb_page_context.url()) != *url {
        return PageContext::default();
    }

    let mut page_context = PageContext {
        form_field_info: form_field_info_from_proto(pb_page_context.form_field_info()),
        ..Default::default()
    };
    if pb_page_context.has_scroll_position() {
        page_context.scroll_position =
            scroll_position_from_proto(pb_page_context.scroll_position());
    }
    page_context
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_proto_form_field(
        id: &str,
        name: &str,
        control_type: &str,
        value: &str,
    ) -> pb::FormField {
        pb::FormField {
            id_attribute: Some(id.to_string()),
            name_attribute: Some(name.to_string()),
            form_control_type: Some(control_type.to_string()),
            value: Some(value.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn autofill_field_type_to_proto_fillable_type() {
        assert_eq!(
            autofill_field_type_to_proto(FieldType::EMAIL_ADDRESS),
            Some(FormField_AutofillFieldType::EMAIL_ADDRESS)
        );
        assert_eq!(
            autofill_field_type_to_proto(FieldType::USERNAME),
            Some(FormField_AutofillFieldType::USERNAME)
        );
    }

    #[test]
    fn autofill_field_type_to_proto_non_fillable_type() {
        assert_eq!(autofill_field_type_to_proto(FieldType::UNKNOWN_TYPE), None);
        assert_eq!(
            autofill_field_type_to_proto(FieldType::MERCHANT_EMAIL_SIGNUP),
            None
        );
    }

    #[test]
    fn page_context_from_proto_invalid_control_type() {
        let pb_context = pb::PageContext {
            form_field_info: Some(pb::FormFieldInfo {
                fields: vec![create_proto_form_field(
                    "id",
                    "name",
                    "invalid_type",
                    "value",
                )],
                ..Default::default()
            }),
            ..Default::default()
        };
        let context = page_context_from_proto(&pb_context, &gurl("https://example.com/page"));
        // The invalid field should have been skipped.
        assert!(context.form_field_info.fields.is_empty());
    }

    #[test]
    fn page_context_to_proto_populates_url() {
        let mut context = PageContext::default();
        context.scroll_position.text_fragment.text_start = "fragment".to_string();
        let pb_context = page_context_to_proto(&context, &gurl("https://example.com/page"));
        assert_eq!(pb_context.url(), "https://example.com/page");
    }

    #[test]
    fn page_context_to_proto_empty_context_remains_empty() {
        let pb_context =
            page_context_to_proto(&PageContext::default(), &gurl("https://example.com/page"));
        assert!(!pb_context.has_url());
        let mut encoded = Vec::new();
        pb_context.encode_to(&mut encoded);
        assert_eq!(encoded.len(), 0);
    }

    #[test]
    fn page_context_from_proto_matching_url() {
        let pb_context = pb::PageContext {
            url: Some("https://example.com/page".to_string()),
            scroll_position: Some(pb::ScrollPosition {
                text_fragment: Some(pb::TextFragmentData {
                    text_start: Some("fragment".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let context = page_context_from_proto(&pb_context, &gurl("https://example.com/page"));
        assert_eq!(context.scroll_position.text_fragment.text_start, "fragment");
    }

    #[test]
    fn page_context_from_proto_mismatched_url() {
        let pb_context = pb::PageContext {
            url: Some("https://example.com/page".to_string()),
            scroll_position: Some(pb::ScrollPosition {
                text_fragment: Some(pb::TextFragmentData {
                    text_start: Some("fragment".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let context = page_context_from_proto(&pb_context, &gurl("https://other.example.com/page"));
        assert!(context.scroll_position.is_empty());
    }

    #[test]
    fn page_context_from_proto_missing_url() {
        let pb_context = pb::PageContext {
            scroll_position: Some(pb::ScrollPosition {
                text_fragment: Some(pb::TextFragmentData {
                    text_start: Some("fragment".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let context = page_context_from_proto(&pb_context, &gurl("https://example.com/page"));
        assert_eq!(context.scroll_position.text_fragment.text_start, "fragment");
    }
}
