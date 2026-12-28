// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_data_validation.h` and
//! `.cc`: sanity checks on Autofill objects, capped to the maximum constants.

use std::collections::BTreeSet;

use components_autofill_s12::password_form_fill_data::PasswordFormFillData;
use components_autofill_s3::autofill_constants::{
    K_MAX_LIST_SIZE, K_MAX_SELECTED_TEXT_LENGTH, K_MAX_STRING_LENGTH,
};
use components_autofill_s3::unique_ids::FieldGlobalId;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::{FormFieldData, SelectOption};
use url_s2::gurl::GURL;

/// `IsValidString(std::string_view)`: the bytes are at most
/// `kMaxStringLength` long.
pub fn is_valid_string(str: &[u8]) -> bool {
    str.len() <= K_MAX_STRING_LENGTH as usize
}

/// `IsValidString16(std::u16string_view)`: at most `kMaxStringLength` units.
pub fn is_valid_string16(str: &[u16]) -> bool {
    str.len() <= K_MAX_STRING_LENGTH as usize
}

/// `IsValidGURL`: the URL is empty or valid.
pub fn is_valid_gurl(url: &GURL) -> bool {
    url.is_empty() || url.is_valid()
}

/// `IsValidOption`.
pub fn is_valid_option(option: &SelectOption) -> bool {
    is_valid_string16(&option.text) && is_valid_string16(&option.value)
}

/// `IsValidFormFieldData`.
///
/// The C++ also checks `mojom::IsKnownEnumValue(form_control_type)`. A Rust
/// `FormControlType` is always one of its enumerators, because the Mojo
/// decoding rejects any other number, so that check is not repeated here.
pub fn is_valid_form_field_data(field: &FormFieldData) -> bool {
    let selected_option_text_ok = match field.selected_option_text() {
        None => true,
        Some(text) => is_valid_string16(text),
    };
    is_valid_string16(field.label())
        && is_valid_string16(field.name())
        && is_valid_string16(field.value())
        && field.selected_text().len() <= K_MAX_SELECTED_TEXT_LENGTH
        && selected_option_text_ok
        && (!field.is_select_element() || field.max_length() == 0)
        && is_valid_string(field.autocomplete_attribute())
        && is_valid_option_vector(field.options())
}

/// `IsValidFormFields`: at most `kMaxListSize` fields, all valid, with
/// distinct global ids.
pub fn is_valid_form_fields(fields: &[FormFieldData]) -> bool {
    if fields.len() > K_MAX_LIST_SIZE || !fields.iter().all(is_valid_form_field_data) {
        // Return early to avoid the construction of the set if the fields are
        // invalid anyway.
        return false;
    }
    let unique_global_ids: BTreeSet<FieldGlobalId> =
        fields.iter().map(FormFieldData::global_id).collect();
    unique_global_ids.len() == fields.len()
}

/// `IsValidFormData`.
pub fn is_valid_form_data(form: &FormData) -> bool {
    is_valid_string16(form.name())
        && is_valid_gurl(form.url())
        && is_valid_gurl(form.action())
        && is_valid_form_fields(form.fields())
}

/// `IsValidPasswordFormFillData`.
pub fn is_valid_password_form_fill_data(form: &PasswordFormFillData) -> bool {
    is_valid_gurl(&form.url)
        && is_valid_string16(&form.preferred_login.username_value)
        && is_valid_string16(&form.preferred_login.password_value)
        && is_valid_string(form.preferred_login.realm.as_bytes())
        && form.additional_logins.iter().all(|login| {
            is_valid_string16(&login.username_value)
                && is_valid_string16(&login.password_value)
                && is_valid_string(login.realm.as_bytes())
        })
}

/// `IsValidOptionVector`.
pub fn is_valid_option_vector(options: &[SelectOption]) -> bool {
    options.len() <= K_MAX_LIST_SIZE && options.iter().all(is_valid_option)
}

/// `IsValidString16Vector`.
pub fn is_valid_string16_vector(strings: &[Vec<u16>]) -> bool {
    strings.len() <= K_MAX_LIST_SIZE && strings.iter().all(|s| is_valid_string16(s))
}

/// `IsValidFormDataVector`.
pub fn is_valid_form_data_vector(forms: &[FormData]) -> bool {
    forms.len() <= K_MAX_LIST_SIZE && forms.iter().all(is_valid_form_data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::UnguessableToken;
    use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
    use components_autofill_s3::unique_ids::{FieldRendererId, LocalFrameToken};

    /// The test environment hands out frame tokens and renderer ids that are
    /// distinct within a test (`AutofillUnitTestEnvironment::NextLocalFrameToken`
    /// and `NextFieldRendererId`).
    struct UnitTestEnvironment {
        next_frame: u64,
        next_renderer_id: u64,
    }

    impl UnitTestEnvironment {
        fn new() -> Self {
            Self {
                next_frame: 0,
                next_renderer_id: 0,
            }
        }

        fn next_local_frame_token(&mut self) -> LocalFrameToken {
            self.next_frame += 1;
            match UnguessableToken::deserialize(1, self.next_frame) {
                Some(token) => LocalFrameToken::from_unguessable(token),
                None => LocalFrameToken::empty(),
            }
        }

        fn next_field_renderer_id(&mut self) -> FieldRendererId {
            self.next_renderer_id += 1;
            FieldRendererId::new(self.next_renderer_id)
        }
    }

    /// The fields of `CreateTestSignupFormData()`: a username and two
    /// password fields, on https://www.foo.com. The C++ builds them with
    /// `GetFormData()` of `autofill_test_util.cc`, which is not ported; this
    /// builds the same labels, names and control types, with unique ids.
    fn create_test_signup_form_data(env: &mut UnitTestEnvironment) -> FormData {
        let specs: [(&str, &str, FormControlType); 3] = [
            ("Username:", "username", FormControlType::kContentEditable),
            ("Password:", "password", FormControlType::kInputPassword),
            (
                "Password (confirm)",
                "password_2",
                FormControlType::kInputPassword,
            ),
        ];
        let frame = env.next_local_frame_token();
        let fields = specs
            .iter()
            .map(|(label, name, control_type)| {
                let mut field = FormFieldData::default();
                field.set_host_frame(frame);
                field.set_renderer_id(env.next_field_renderer_id());
                field.set_label(label.encode_utf16().collect());
                field.set_name(name.encode_utf16().collect());
                field.set_form_control_type(*control_type);
                field
            })
            .collect();
        let mut form = FormData::new();
        form.set_host_frame(frame);
        form.set_url(url_parse_s1::gurl("https://www.foo.com"));
        form.set_fields(fields);
        form
    }

    #[test]
    fn unique_field_global_ids_are_valid() {
        let mut env = UnitTestEnvironment::new();
        let fields: Vec<FormFieldData> = (0..10)
            .map(|_| {
                let mut field = FormFieldData::default();
                field.set_host_frame(env.next_local_frame_token());
                field.set_renderer_id(env.next_field_renderer_id());
                field
            })
            .collect();
        assert!(is_valid_form_fields(&fields));
    }

    #[test]
    fn duplicate_field_global_ids_are_invalid() {
        let mut env = UnitTestEnvironment::new();
        let mut fields: Vec<FormFieldData> = (0..10)
            .map(|_| {
                let mut field = FormFieldData::default();
                field.set_host_frame(env.next_local_frame_token());
                field.set_renderer_id(env.next_field_renderer_id());
                field
            })
            .collect();
        fields.push(fields[0].clone());
        assert!(!is_valid_form_fields(&fields));
    }

    #[test]
    fn form_data_with_unique_field_global_ids_is_valid() {
        let mut env = UnitTestEnvironment::new();
        let form = create_test_signup_form_data(&mut env);
        assert!(form.fields().len() >= 3);
        assert!(is_valid_form_data(&form));
    }

    #[test]
    fn form_data_with_duplicate_field_global_ids_is_invalid() {
        let mut env = UnitTestEnvironment::new();
        let mut form = create_test_signup_form_data(&mut env);
        // Insert one duplicate field.
        let mut fields = form.extract_fields();
        assert!(!fields.is_empty());
        fields.push(fields[0].clone());
        form.set_fields(fields);
        assert!(!is_valid_form_data(&form));
    }

    #[test]
    fn selected_option_text_validation() {
        let mut field = FormFieldData::default();
        field.set_form_control_type(FormControlType::kSelectOne);
        field.set_max_length(0);
        assert!(is_valid_form_field_data(&field));

        field.set_selected_option_text(vec![u16::from(b'a'); K_MAX_STRING_LENGTH as usize]);
        assert!(is_valid_form_field_data(&field));

        field.set_selected_option_text(vec![u16::from(b'a'); K_MAX_STRING_LENGTH as usize + 1]);
        assert!(!is_valid_form_field_data(&field));
    }

    #[test]
    fn selected_text_validation() {
        let mut field = FormFieldData::default();
        assert!(is_valid_form_field_data(&field));

        field.set_selected_text(vec![u16::from(b'a'); K_MAX_SELECTED_TEXT_LENGTH]);
        assert!(is_valid_form_field_data(&field));

        field.set_selected_text(vec![u16::from(b'a'); K_MAX_SELECTED_TEXT_LENGTH + 1]);
        assert!(!is_valid_form_field_data(&field));
    }
}
