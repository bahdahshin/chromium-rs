// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/field_data_manager.{h,cc}`.
//!
//! The C++ class is a `base::RefCounted`. Shared ownership is left to the caller
//! (for example an `Rc<RefCell<FieldDataManager>>`), and the updates take
//! `&mut self`.

use components_autofill_s3::unique_ids::FieldRendererId;
use components_autofill_s8::form_field_data::{
    field_properties_flags, FieldPropertiesMask, U16String,
};
use std::collections::BTreeMap;
use third_party_api::icu::TextServices;

/// `FieldDataManager::FieldDataMap`: the typed or autofilled value (absent when
/// only the properties are known) and the properties of each field.
pub type FieldDataMap = BTreeMap<FieldRendererId, (Option<U16String>, FieldPropertiesMask)>;

/// Mirrors `FieldDataManager`: the user typed value and the properties of each
/// field that the renderer reported.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldDataManager {
    field_value_and_properties_map: FieldDataMap,
}

/// The minimum length of a value that [`FieldDataManager::find_matched_value`]
/// looks for in the text.
const MIN_MATCH_SIZE: usize = 3;

/// Whether `needle` occurs in `haystack`, as `std::u16string::find` does.
fn contains_subslice(haystack: &[u16], needle: &[u16]) -> bool {
    needle.is_empty()
        || haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

impl FieldDataManager {
    /// `FieldDataManager()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `ClearData()`.
    pub fn clear_data(&mut self) {
        self.field_value_and_properties_map.clear();
    }

    /// `HasFieldData(id)`.
    pub fn has_field_data(&self, id: FieldRendererId) -> bool {
        self.field_value_and_properties_map.contains_key(&id)
    }

    /// `UpdateFieldDataMap(id, value, mask)`: sets the value of the field and
    /// adds `mask` to its flags. If `value` is empty, `kUserTyped` and
    /// `kAutofilled` are cleared.
    pub fn update_field_data_map(
        &mut self,
        id: FieldRendererId,
        value: U16String,
        mask: FieldPropertiesMask,
    ) {
        let is_empty = value.is_empty();
        let entry = self
            .field_value_and_properties_map
            .entry(id)
            .or_insert((None, 0));
        entry.0 = Some(value);
        entry.1 |= mask;
        // Reset kUserTyped and kAutofilled flags if the value is empty.
        if is_empty {
            entry.1 &= !(field_properties_flags::USER_TYPED | field_properties_flags::AUTOFILLED);
        }
    }

    /// `UpdateFieldDataMapWithNullValue(id, mask)`: adds `mask` to the flags of
    /// the field, without a value.
    pub fn update_field_data_map_with_null_value(
        &mut self,
        id: FieldRendererId,
        mask: FieldPropertiesMask,
    ) {
        let entry = self
            .field_value_and_properties_map
            .entry(id)
            .or_insert((None, 0));
        entry.1 |= mask;
    }

    /// `GetUserInput(id)`: the value that was typed or manually autofilled into
    /// the field. The entry's value is empty when the entry has no value.
    ///
    /// # Panics
    ///
    /// Panics if the field has no data, as the C++ `map::at()` does.
    pub fn get_user_input(&self, id: FieldRendererId) -> U16String {
        assert!(self.has_field_data(id), "GetUserInput() needs field data");
        self.field_value_and_properties_map
            .get(&id)
            .and_then(|(value, _)| value.clone())
            .unwrap_or_default()
    }

    /// `GetFieldPropertiesMask(id)`.
    ///
    /// # Panics
    ///
    /// Panics if the field has no data, as the C++ `map::at()` does.
    pub fn get_field_properties_mask(&self, id: FieldRendererId) -> FieldPropertiesMask {
        assert!(
            self.has_field_data(id),
            "GetFieldPropertiesMask() needs field data"
        );
        self.field_value_and_properties_map
            .get(&id)
            .map_or(field_properties_flags::NO_FLAGS, |(_, mask)| *mask)
    }

    /// `FindMatchedValue(value)`: whether a value that was typed into a field,
    /// of at least three code units, occurs in `value`, ignoring case.
    pub fn find_matched_value(&self, value: &[u16], text: &dyn TextServices) -> bool {
        let lowercase = text.to_lower(value);
        for (typed_value, _) in self.field_value_and_properties_map.values() {
            let typed_from_key = typed_value.clone().unwrap_or_default();
            if typed_from_key.is_empty() {
                continue;
            }
            if typed_from_key.len() >= MIN_MATCH_SIZE
                && contains_subslice(&lowercase, &text.to_lower(&typed_from_key))
            {
                return true;
            }
        }
        false
    }

    /// `DidUserType(id)`.
    pub fn did_user_type(&self, id: FieldRendererId) -> bool {
        self.has_field_data(id)
            && (self.get_field_properties_mask(id) & field_properties_flags::USER_TYPED) != 0
    }

    /// `WasAutofilledOnUserTrigger(id)`.
    pub fn was_autofilled_on_user_trigger(&self, id: FieldRendererId) -> bool {
        self.has_field_data(id)
            && (self.get_field_properties_mask(id)
                & (field_properties_flags::AUTOFILLED_ON_USER_TRIGGER
                    | field_properties_flags::AUTOFILLED_CHANGE_PASSWORD_FORM_ON_PAGE_LOAD))
                != 0
    }

    /// `field_data_map()`.
    pub fn field_data_map(&self) -> &FieldDataMap {
        &self.field_value_and_properties_map
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
    use components_autofill_s8::form_field_data::FormFieldData;

    /// `ToLower` with the Rust `str` functions, for the lower-casing of the
    /// test strings. ICU is not in the crate.
    struct LowerCaseText;

    impl TextServices for LowerCaseText {
        fn word_segments(&self, _text: &[u16]) -> Option<Vec<third_party_api::icu::WordSegment>> {
            None
        }

        fn to_lower(&self, text: &[u16]) -> Vec<u16> {
            String::from_utf16_lossy(text)
                .to_lowercase()
                .encode_utf16()
                .collect()
        }

        fn string_search_ignoring_case_and_accents(
            &self,
            _find_this: &[u16],
            _in_this: &[u16],
        ) -> Option<(usize, usize)> {
            None
        }
    }

    fn utf16(text: &str) -> U16String {
        text.encode_utf16().collect()
    }

    fn control_elements() -> Vec<FormFieldData> {
        let mut field1 = FormFieldData::new();
        field1.set_id_attribute(utf16("name1"));
        field1.set_value(utf16("first"));
        field1.set_form_control_type(FormControlType::kInputText);
        field1.set_renderer_id(FieldRendererId::new(1));
        let mut field2 = FormFieldData::new();
        field2.set_id_attribute(utf16("name2"));
        field2.set_form_control_type(FormControlType::kInputPassword);
        field2.set_renderer_id(FieldRendererId::new(2));
        vec![field1, field2]
    }

    #[test]
    fn update_field_data_map() {
        let elements = control_elements();
        let mut manager = FieldDataManager::new();
        manager.update_field_data_map(
            elements[0].renderer_id(),
            elements[0].value().to_vec(),
            field_properties_flags::USER_TYPED,
        );
        let id = elements[0].renderer_id();
        assert!(manager.has_field_data(id));
        assert_eq!(manager.get_user_input(id), utf16("first"));
        assert_eq!(
            manager.get_field_properties_mask(id),
            field_properties_flags::USER_TYPED
        );
        manager.update_field_data_map(
            elements[0].renderer_id(),
            utf16("newvalue"),
            field_properties_flags::AUTOFILLED,
        );
        assert_eq!(manager.get_user_input(id), utf16("newvalue"));
        let mask = field_properties_flags::USER_TYPED | field_properties_flags::AUTOFILLED;
        assert_eq!(manager.get_field_properties_mask(id), mask);
        manager.update_field_data_map(
            elements[1].renderer_id(),
            elements[1].value().to_vec(),
            field_properties_flags::AUTOFILLED,
        );
        // An empty value clears the user typed and autofilled flags.
        assert_eq!(
            manager.get_field_properties_mask(elements[1].renderer_id()),
            field_properties_flags::NO_FLAGS
        );
        manager.clear_data();
        assert!(!manager.has_field_data(id));
    }

    #[test]
    fn update_field_data_map_with_null_value() {
        let elements = control_elements();
        let mut manager = FieldDataManager::new();
        let id = elements[0].renderer_id();
        manager.update_field_data_map_with_null_value(id, field_properties_flags::USER_TYPED);
        assert!(manager.has_field_data(id));
        assert_eq!(manager.get_user_input(id), U16String::new());
        assert_eq!(
            manager.get_field_properties_mask(id),
            field_properties_flags::USER_TYPED
        );
        manager.update_field_data_map_with_null_value(id, field_properties_flags::AUTOFILLED);
        assert_eq!(manager.get_user_input(id), U16String::new());
        let mask = field_properties_flags::USER_TYPED | field_properties_flags::AUTOFILLED;
        assert_eq!(manager.get_field_properties_mask(id), mask);
        manager.update_field_data_map(
            id,
            elements[0].value().to_vec(),
            field_properties_flags::AUTOFILLED,
        );
        assert_eq!(manager.get_user_input(id), utf16("first"));
    }

    #[test]
    fn find_matched_value() {
        let elements = control_elements();
        let mut manager = FieldDataManager::new();
        manager.update_field_data_map(
            elements[0].renderer_id(),
            elements[0].value().to_vec(),
            field_properties_flags::USER_TYPED,
        );
        assert!(manager.find_matched_value(&utf16("first_element"), &LowerCaseText));
        assert!(!manager.find_matched_value(&utf16("second_element"), &LowerCaseText));
    }

    #[test]
    #[should_panic(expected = "needs field data")]
    fn get_user_input_without_data_panics() {
        let manager = FieldDataManager::new();
        let _ = manager.get_user_input(FieldRendererId::new(7));
    }

    #[test]
    #[should_panic(expected = "needs field data")]
    fn get_field_properties_mask_without_data_panics() {
        let manager = FieldDataManager::new();
        let _ = manager.get_field_properties_mask(FieldRendererId::new(7));
    }

    #[test]
    fn change_password_form_filling_is_user_trigger() {
        let elements = control_elements();
        let mut manager = FieldDataManager::new();
        manager.update_field_data_map(
            elements[0].renderer_id(),
            elements[0].value().to_vec(),
            field_properties_flags::AUTOFILLED_CHANGE_PASSWORD_FORM_ON_PAGE_LOAD,
        );
        assert!(manager.was_autofilled_on_user_trigger(elements[0].renderer_id()));
    }
}
