// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/send_tab_to_self/page_context.h` and `.cc`.
//!
//! The C++ nests `FormFieldAutofillSignature`, `FormField` and `FormFieldInfo`
//! inside `PageContext`. Rust has no nested types in a struct, so they are
//! module-level types here, with the same names and fields.

use std::collections::BTreeSet;

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormField_AutofillFieldType;
use components_autofill_s8::signatures::{FieldSignature, FormSignature};
use components_reporting_s1::text_fragment::TextFragment;

/// `send_tab_to_self::IsSensitiveFieldType`: whether the field type is a
/// password or another sensitive type.
pub fn is_sensitive_field_type(field_type: FormControlType) -> bool {
    match field_type {
        FormControlType::kInputPassword => true,
        FormControlType::kContentEditable
        | FormControlType::kInputDate
        | FormControlType::kInputEmail
        | FormControlType::kInputMonth
        | FormControlType::kInputNumber
        | FormControlType::kInputSearch
        | FormControlType::kInputTelephone
        | FormControlType::kInputText
        | FormControlType::kInputUrl
        | FormControlType::kSelectOne
        | FormControlType::kSyntheticSelectOne
        | FormControlType::kTextArea => false,
    }
}

/// `send_tab_to_self::TextFragmentData`: a text fragment used for scroll
/// position restoration. The strings are the unescaped text parts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextFragmentData {
    /// The exact text to match. Corresponds to `textStart`.
    pub text_start: String,
    /// Optional: the end text for a range selection. Corresponds to `textEnd`.
    pub text_end: String,
    /// Optional: prefix to ensure uniqueness of the match.
    pub prefix: String,
    /// Optional: suffix to ensure uniqueness of the match.
    pub suffix: String,
}

impl TextFragmentData {
    /// The four-string constructor of the C++ class.
    pub fn new(
        text_start: impl Into<String>,
        text_end: impl Into<String>,
        prefix: impl Into<String>,
        suffix: impl Into<String>,
    ) -> Self {
        Self {
            text_start: text_start.into(),
            text_end: text_end.into(),
            prefix: prefix.into(),
            suffix: suffix.into(),
        }
    }

    /// The `explicit TextFragmentData(const TextFragment&)` constructor.
    pub fn from_text_fragment(fragment: &TextFragment) -> Self {
        Self::new(
            fragment.text_start(),
            fragment.text_end(),
            fragment.prefix(),
            fragment.suffix(),
        )
    }

    /// `ToSharedHighlightingTextFragment`.
    pub fn to_shared_highlighting_text_fragment(&self) -> TextFragment {
        TextFragment::with_parts(
            self.text_start.clone(),
            self.text_end.clone(),
            self.prefix.clone(),
            self.suffix.clone(),
        )
    }

    /// `IsEmpty`: all four strings are empty.
    pub fn is_empty(&self) -> bool {
        self.text_start.is_empty()
            && self.text_end.is_empty()
            && self.prefix.is_empty()
            && self.suffix.is_empty()
    }
}

/// `send_tab_to_self::ScrollPosition`: information about the scroll position
/// on the page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScrollPosition {
    pub text_fragment: TextFragmentData,
}

impl ScrollPosition {
    /// `IsEmpty`.
    pub fn is_empty(&self) -> bool {
        self.text_fragment.is_empty()
    }
}

/// `PageContext::FormFieldAutofillSignature`: a form and field signature
/// combination for identification.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FormFieldAutofillSignature {
    pub form_signature: FormSignature,
    pub field_signature: FieldSignature,
}

/// `PageContext::FormField`: a single form field and its value.
///
/// The C++ `std::u16string` fields are `Vec<u16>`, as in the autofill crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormField {
    pub id_attribute: Vec<u16>,
    pub name_attribute: Vec<u16>,
    pub form_control_type: FormControlType,
    pub value: Vec<u16>,
    pub autofill_signature: FormFieldAutofillSignature,
    /// `base::flat_set`: a sorted set of unique values.
    pub autofill_types: BTreeSet<FormField_AutofillFieldType>,
}

impl Default for FormField {
    fn default() -> Self {
        Self {
            id_attribute: Vec::new(),
            name_attribute: Vec::new(),
            form_control_type: FormControlType::kInputText,
            value: Vec::new(),
            autofill_signature: FormFieldAutofillSignature::default(),
            autofill_types: BTreeSet::new(),
        }
    }
}

/// `PageContext::FormFieldInfo`: the form fields of a page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormFieldInfo {
    pub fields: Vec<FormField>,
}

/// `send_tab_to_self::PageContext`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageContext {
    pub form_field_info: FormFieldInfo,
    pub scroll_position: ScrollPosition,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_fragment_data_is_empty_only_when_all_parts_are_empty() {
        assert!(TextFragmentData::default().is_empty());
        assert!(!TextFragmentData::new("", "", "", "x").is_empty());
        assert!(!TextFragmentData::new("", "", "p", "").is_empty());
        assert!(!TextFragmentData::new("", "e", "", "").is_empty());
        assert!(!TextFragmentData::new("s", "", "", "").is_empty());
    }

    #[test]
    fn scroll_position_is_empty_follows_its_text_fragment() {
        assert!(ScrollPosition::default().is_empty());
        let position = ScrollPosition {
            text_fragment: TextFragmentData::new("text", "", "", ""),
        };
        assert!(!position.is_empty());
    }

    #[test]
    fn text_fragment_round_trips_through_shared_highlighting() {
        let data = TextFragmentData::new("start", "end", "pre", "suf");
        let fragment = data.to_shared_highlighting_text_fragment();
        assert_eq!(TextFragmentData::from_text_fragment(&fragment), data);
    }

    #[test]
    fn only_password_fields_are_sensitive() {
        assert!(is_sensitive_field_type(FormControlType::kInputPassword));
        assert!(!is_sensitive_field_type(FormControlType::kInputText));
        assert!(!is_sensitive_field_type(FormControlType::kTextArea));
        assert!(!is_sensitive_field_type(FormControlType::kInputEmail));
    }

    #[test]
    fn default_form_field_is_a_text_input() {
        let field = FormField::default();
        assert_eq!(field.form_control_type, FormControlType::kInputText);
        assert!(field.autofill_types.is_empty());
    }
}
