// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/form_field_data.h` and `.cc`.
//!
//! [`FormFieldData`] is one form control as the renderer reports it. Strings
//! that are `std::u16string` in C++ are `Vec<u16>` here, and strings that are
//! `std::string` are `Vec<u8>`, because the C++ strings may hold any bytes.

use crate::autocomplete_parsing_result::AutocompleteParsingResult;
use crate::signatures::FormSignature;
use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::time::TimeTicks;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::{
    FormControlType, FormFieldData_LabelSource, FormFieldData_RoleAttribute,
    JavaScriptModificationType,
};
use chromium_mojom::mojo::public::mojom::base::text_direction::TextDirection;
use components_autofill_s2::dense_set::{DenseEnum, DenseSet};
use components_autofill_s3::logging::log_buffer::LogBuffer;
use components_autofill_s3::unique_ids::{
    FieldGlobalId, FieldRendererId, FormGlobalId, FormRendererId, LocalFrameToken,
};
use ui_gfx_s2::geometry::rect_f::RectF;
use url_s3::origin::Origin;

/// `std::u16string`, which may hold any sequence of UTF-16 code units.
pub type U16String = Vec<u16>;

/// `JavaScriptFieldModification`: a change that a script made to a field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JavaScriptFieldModification {
    pub field_id: FieldGlobalId,
    pub modification_type: JavaScriptModificationType,
    pub timestamp: TimeTicks,
}

/// `FieldPropertiesFlags`: bits of [`FormFieldData::properties_mask`].
pub mod field_properties_flags {
    /// `kNoFlags`.
    pub const NO_FLAGS: u32 = 0;
    /// `kUserTyped`.
    pub const USER_TYPED: u32 = 1 << 0;
    /// `kAutofilledOnUserTrigger`.
    pub const AUTOFILLED_ON_USER_TRIGGER: u32 = 1 << 1;
    /// `kHadFocus`.
    pub const HAD_FOCUS: u32 = 1 << 2;
    /// `kErrorOccurred`.
    pub const ERROR_OCCURRED: u32 = 1 << 3;
    /// `kKnownValue`.
    pub const KNOWN_VALUE: u32 = 1 << 4;
    /// `kAutofilledOnPageLoad`.
    pub const AUTOFILLED_ON_PAGE_LOAD: u32 = 1 << 5;
    /// `kAutofilledPasswordFormFilledViaManualFallback`.
    pub const AUTOFILLED_PASSWORD_FORM_FILLED_VIA_MANUAL_FALLBACK: u32 = 1 << 6;
    /// `kAutofilledChangePasswordFormOnPageLoad`.
    pub const AUTOFILLED_CHANGE_PASSWORD_FORM_ON_PAGE_LOAD: u32 = 1 << 7;
    /// `kAutofilledActorLogin`.
    pub const AUTOFILLED_ACTOR_LOGIN: u32 = 1 << 8;
    /// `kAutofilled`: every flag that means the field was autofilled.
    pub const AUTOFILLED: u32 = AUTOFILLED_ON_USER_TRIGGER
        | AUTOFILLED_ON_PAGE_LOAD
        | AUTOFILLED_PASSWORD_FORM_FILLED_VIA_MANUAL_FALLBACK
        | AUTOFILLED_CHANGE_PASSWORD_FORM_ON_PAGE_LOAD
        | AUTOFILLED_ACTOR_LOGIN;
}

/// `FieldPropertiesMask`.
pub type FieldPropertiesMask = u32;

/// `SelectOption`: one option of a select element, or one datalist entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectOption {
    pub value: U16String,
    pub text: U16String,
}

/// `FormFieldData::Exclusion`: what [`FormFieldData::identical_and_equivalent_dom_elements`]
/// leaves out of the comparison.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exclusion {
    kValue = 0,
    kNotRefillRelated = 1,
}

impl DenseEnum for Exclusion {
    const MAX: i128 = 1;

    fn to_i128(self) -> i128 {
        self as i128
    }

    fn from_i128(x: i128) -> Self {
        if x == 0 {
            Self::kValue
        } else {
            Self::kNotRefillRelated
        }
    }
}

/// `FormFieldData::FillData`: what a fill operation writes into one field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FillData {
    pub value: U16String,
    pub selected_option_text: Option<U16String>,
    pub renderer_id: FieldRendererId,
    pub host_form_id: FormRendererId,
    pub is_autofilled: bool,
    pub force_override: bool,
}

impl FillData {
    /// `FillData(const FormFieldData&)`.
    pub fn from_field(field: &FormFieldData) -> Self {
        Self {
            value: field.value().to_vec(),
            selected_option_text: field.selected_option_text().clone(),
            renderer_id: field.renderer_id(),
            host_form_id: field.host_form_id(),
            is_autofilled: field.is_autofilled_according_to_renderer(),
            force_override: field.force_override(),
        }
    }
}

/// `FormFieldData`.
#[derive(Clone, Debug, PartialEq)]
pub struct FormFieldData {
    name: U16String,
    id_attribute: U16String,
    name_attribute: U16String,
    label: U16String,
    value: U16String,
    selected_option_text: Option<U16String>,
    selected_text: U16String,
    form_control_type: FormControlType,
    autocomplete_attribute: Vec<u8>,
    parsed_autocomplete: Option<AutocompleteParsingResult>,
    pattern: U16String,
    placeholder: U16String,
    placeholder_attribute: U16String,
    css_classes: U16String,
    aria_label: U16String,
    aria_description: U16String,
    nonce: U16String,
    host_frame: LocalFrameToken,
    renderer_id: FieldRendererId,
    host_form_id: FormRendererId,
    host_form_signature: FormSignature,
    host_form_structural_signature: FormSignature,
    origin: Origin,
    form_control_ax_id: i32,
    max_length: u64,
    is_autofilled_according_to_renderer: bool,
    is_focusable: bool,
    is_visible: bool,
    should_autocomplete: bool,
    role: FormFieldData_RoleAttribute,
    text_direction: TextDirection,
    properties_mask: FieldPropertiesMask,
    is_enabled: bool,
    is_readonly: bool,
    user_input: U16String,
    allows_writing_suggestions: bool,
    options: Vec<SelectOption>,
    label_source: FormFieldData_LabelSource,
    bounds: RectF,
    datalist_options: Vec<SelectOption>,
    force_override: bool,
}

/// `FormFieldData::kDefaultMaxLength`.
pub const DEFAULT_MAX_LENGTH: u64 = u32::MAX as u64;

impl Default for FormFieldData {
    fn default() -> Self {
        Self {
            name: Vec::new(),
            id_attribute: Vec::new(),
            name_attribute: Vec::new(),
            label: Vec::new(),
            value: Vec::new(),
            selected_option_text: None,
            selected_text: Vec::new(),
            form_control_type: FormControlType::kInputText,
            autocomplete_attribute: Vec::new(),
            parsed_autocomplete: None,
            pattern: Vec::new(),
            placeholder: Vec::new(),
            placeholder_attribute: Vec::new(),
            css_classes: Vec::new(),
            aria_label: Vec::new(),
            aria_description: Vec::new(),
            nonce: Vec::new(),
            host_frame: LocalFrameToken::default(),
            renderer_id: FieldRendererId::default(),
            host_form_id: FormRendererId::default(),
            host_form_signature: FormSignature::default(),
            host_form_structural_signature: FormSignature::default(),
            origin: Origin::default(),
            form_control_ax_id: 0,
            max_length: DEFAULT_MAX_LENGTH,
            is_autofilled_according_to_renderer: false,
            is_focusable: true,
            is_visible: true,
            should_autocomplete: true,
            role: FormFieldData_RoleAttribute::kOther,
            text_direction: TextDirection::UNKNOWN_DIRECTION,
            properties_mask: 0,
            is_enabled: false,
            is_readonly: false,
            user_input: Vec::new(),
            allows_writing_suggestions: true,
            options: Vec::new(),
            label_source: FormFieldData_LabelSource::kUnknown,
            bounds: RectF::default(),
            datalist_options: Vec::new(),
            force_override: false,
        }
    }
}

/// The text direction of a number from a pickle, as `static_cast` would give
/// it. `None` for a number that is not a value of the enum. The port does not
/// store such a number, so the pickle is rejected.
fn text_direction_from_int(number: i32) -> Option<TextDirection> {
    match number {
        0 => Some(TextDirection::UNKNOWN_DIRECTION),
        1 => Some(TextDirection::RIGHT_TO_LEFT),
        2 => Some(TextDirection::LEFT_TO_RIGHT),
        _ => None,
    }
}

/// `form_field_data.cc`: `FormFieldData::IdenticalAndEquivalentDomElements`
/// compares this view of each field, with the exclusions applied.
#[derive(PartialEq)]
struct EqualityView<'a> {
    name: &'a [u16],
    id_attribute: &'a [u16],
    name_attribute: &'a [u16],
    label: &'a [u16],
    value: &'a [u16],
    selected_option_text: Option<&'a [u16]>,
    selected_text: &'a [u16],
    form_control_type: FormControlType,
    autocomplete_attribute: &'a [u8],
    parsed_autocomplete: Option<&'a AutocompleteParsingResult>,
    pattern: &'a [u16],
    placeholder: &'a [u16],
    placeholder_attribute: &'a [u16],
    css_classes: &'a [u16],
    aria_label: &'a [u16],
    aria_description: &'a [u16],
    nonce: &'a [u16],
    host_frame: LocalFrameToken,
    renderer_id: FieldRendererId,
    host_form_id: FormRendererId,
    form_control_ax_id: i32,
    max_length: u64,
    is_autofilled_according_to_renderer: bool,
    is_focusable: bool,
    is_visible: bool,
    should_autocomplete: bool,
    role: FormFieldData_RoleAttribute,
    text_direction: TextDirection,
    is_enabled: bool,
    is_readonly: bool,
    user_input: &'a [u16],
    allows_writing_suggestions: bool,
    options: &'a [SelectOption],
    label_source: FormFieldData_LabelSource,
    datalist_options: &'a [SelectOption],
}

fn equality_view<'a>(f: &'a FormFieldData, e: &DenseSet<Exclusion>) -> EqualityView<'a> {
    let not_refill_related = e.contains(Exclusion::kNotRefillRelated);
    let value_or_not_refill_related = e.contains(Exclusion::kValue) || not_refill_related;
    EqualityView {
        name: &f.name,
        id_attribute: if !not_refill_related {
            &f.id_attribute
        } else {
            &[]
        },
        name_attribute: if !not_refill_related {
            &f.name_attribute
        } else {
            &[]
        },
        label: &f.label,
        value: if !value_or_not_refill_related {
            &f.value
        } else {
            &[]
        },
        selected_option_text: if !value_or_not_refill_related {
            f.selected_option_text.as_deref()
        } else {
            None
        },
        selected_text: if !value_or_not_refill_related {
            &f.selected_text
        } else {
            &[]
        },
        form_control_type: f.form_control_type,
        autocomplete_attribute: &f.autocomplete_attribute,
        parsed_autocomplete: if !not_refill_related {
            f.parsed_autocomplete.as_ref()
        } else {
            None
        },
        pattern: if !not_refill_related { &f.pattern } else { &[] },
        placeholder: &f.placeholder,
        placeholder_attribute: &f.placeholder_attribute,
        css_classes: if !not_refill_related {
            &f.css_classes
        } else {
            &[]
        },
        aria_label: if !not_refill_related {
            &f.aria_label
        } else {
            &[]
        },
        aria_description: if !not_refill_related {
            &f.aria_description
        } else {
            &[]
        },
        nonce: if !not_refill_related { &f.nonce } else { &[] },
        host_frame: f.host_frame,
        renderer_id: f.renderer_id,
        host_form_id: if !not_refill_related {
            f.host_form_id
        } else {
            FormRendererId::default()
        },
        form_control_ax_id: if !not_refill_related {
            f.form_control_ax_id
        } else {
            0
        },
        max_length: f.max_length,
        is_autofilled_according_to_renderer: if !value_or_not_refill_related {
            f.is_autofilled_according_to_renderer
        } else {
            false
        },
        is_focusable: f.is_focusable,
        is_visible: if !not_refill_related {
            f.is_visible
        } else {
            false
        },
        should_autocomplete: if !not_refill_related {
            f.should_autocomplete
        } else {
            false
        },
        role: if !not_refill_related {
            f.role
        } else {
            FormFieldData_RoleAttribute::kOther
        },
        text_direction: if !not_refill_related {
            f.text_direction
        } else {
            TextDirection::UNKNOWN_DIRECTION
        },
        is_enabled: if !not_refill_related {
            f.is_enabled
        } else {
            false
        },
        is_readonly: if !not_refill_related {
            f.is_readonly
        } else {
            false
        },
        user_input: if !value_or_not_refill_related {
            &f.user_input
        } else {
            &[]
        },
        allows_writing_suggestions: if !not_refill_related {
            f.allows_writing_suggestions
        } else {
            false
        },
        options: &f.options,
        label_source: if !not_refill_related {
            f.label_source
        } else {
            FormFieldData_LabelSource::kUnknown
        },
        datalist_options: if !not_refill_related {
            &f.datalist_options
        } else {
            &[]
        },
    }
}

/// The part of a field that the sections of a pickle fill in: the sections of
/// `DeserializeFormFieldData`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    S1,
    S2,
    S3,
    S4,
    S5,
    S6,
    S7,
    S8,
    S9,
    S10,
    S11,
    S12,
    S13,
}

/// The sections that each pickle version reads, in order.
fn sections_of_version(version: i32) -> Option<&'static [Section]> {
    use Section::*;
    Some(match version {
        1 => &[S1, S5, S7, S3],
        2 => &[S1, S5, S7, S2, S3],
        3 => &[S1, S5, S7, S2, S3, S4],
        4 => &[S1, S6, S7, S2, S3, S4],
        5 => &[S1, S6, S7, S2, S3, S4, S8],
        6 => &[S1, S6, S7, S2, S3, S4, S8, S9],
        7 => &[S1, S6, S7, S2, S3, S4, S8, S9, S10],
        8 => &[S1, S6, S7, S2, S3, S4, S8, S9, S10, S11],
        9 => &[S1, S6, S7, S2, S12, S4, S8, S9, S10, S11],
        10 => &[S1, S6, S7, S2, S12, S4, S8, S9, S10, S11, S13],
        11 => &[S1, S7, S2, S12, S4, S8, S9, S10, S11, S13],
        _ => return None,
    })
}

/// `ReadAsInt`: an `int` from the pickle, converted to the enum or type `T`.
/// `None` if the data is cut off or the number is not a value of `T`.
fn read_as_int<T>(
    iter: &mut PickleIterator<'_>,
    convert: impl FnOnce(i32) -> Option<T>,
) -> Option<T> {
    iter.read_int().and_then(convert)
}

/// Reads one section of a pickle into the field. `false` if the data is cut
/// off, or if a number is not a value of its enum.
fn deserialize_section(
    section: Section,
    iter: &mut PickleIterator<'_>,
    field: &mut FormFieldData,
) -> bool {
    match section {
        Section::S1 => deserialize_section1(iter, field),
        Section::S2 => deserialize_section2(iter, field),
        Section::S3 => deserialize_section3(iter, field),
        Section::S4 => deserialize_section4(iter, field),
        Section::S5 => deserialize_section5(iter, field),
        Section::S6 => deserialize_section6(iter, field),
        Section::S7 => deserialize_section7(iter, field),
        Section::S8 => deserialize_section8(iter, field),
        Section::S9 => deserialize_section9(iter, field),
        Section::S10 => deserialize_section10(iter, field),
        Section::S11 => deserialize_section11(iter, field),
        Section::S12 => deserialize_section12(iter, field),
        Section::S13 => deserialize_section13(iter, field),
    }
}

/// `DeserializeSection1`: the label, name, value, control type, autocomplete
/// attribute, maximum length and renderer autofill flag. Sets nothing if any
/// of them is missing.
fn deserialize_section1(iter: &mut PickleIterator<'_>, field: &mut FormFieldData) -> bool {
    let Some(label) = iter.read_string16() else {
        return false;
    };
    let Some(name) = iter.read_string16() else {
        return false;
    };
    let Some(value) = iter.read_string16() else {
        return false;
    };
    let Some(form_control_type) = iter.read_string() else {
        return false;
    };
    let Some(autocomplete_attribute) = iter.read_string() else {
        return false;
    };
    let Some(max_length) = iter.read_u64() else {
        return false;
    };
    let Some(is_autofilled_according_to_renderer) = iter.read_bool() else {
        return false;
    };
    field.label = label;
    field.name = name;
    field.value = value;
    field.autocomplete_attribute = autocomplete_attribute.to_vec();
    field.max_length = max_length;
    field.is_autofilled_according_to_renderer = is_autofilled_according_to_renderer;
    // Form control types are serialized as strings for legacy reasons.
    field.form_control_type = string_to_form_control_type_discouraged(form_control_type)
        .unwrap_or(FormControlType::kInputText);
    true
}

/// `DeserializeSection2`: the role.
fn deserialize_section2(iter: &mut PickleIterator<'_>, field: &mut FormFieldData) -> bool {
    let Some(role) = read_as_int(iter, FormFieldData_RoleAttribute::from_i32) else {
        return false;
    };
    field.role = role;
    true
}

/// `DeserializeSection3`: the text direction, then the option values and texts.
fn deserialize_section3(iter: &mut PickleIterator<'_>, field: &mut FormFieldData) -> bool {
    let Some(text_direction) = read_as_int(iter, text_direction_from_int) else {
        return false;
    };
    let Some(option_values) = read_string_vector(iter) else {
        return false;
    };
    let Some(option_texts) = read_string_vector(iter) else {
        return false;
    };
    if option_values.len() != option_texts.len() {
        return false;
    }
    field.text_direction = text_direction;
    field.options = option_values
        .into_iter()
        .zip(option_texts)
        .map(|(value, text)| SelectOption { value, text })
        .collect();
    true
}

/// `DeserializeSection4`: the placeholder.
fn deserialize_section4(iter: &mut PickleIterator<'_>, field: &mut FormFieldData) -> bool {
    let Some(placeholder) = iter.read_string16() else {
        return false;
    };
    field.placeholder = placeholder;
    true
}

/// `DeserializeSection5`: two flags, which the port reads and drops.
fn deserialize_section5(iter: &mut PickleIterator<'_>, _field: &mut FormFieldData) -> bool {
    let Some(_is_checked) = iter.read_bool() else {
        return false;
    };
    iter.read_bool().is_some()
}

/// `DeserializeSection6`: a check status, which the port reads and drops.
fn deserialize_section6(iter: &mut PickleIterator<'_>, _field: &mut FormFieldData) -> bool {
    iter.read_int().is_some()
}

/// `DeserializeSection7`: focusable and should_autocomplete.
fn deserialize_section7(iter: &mut PickleIterator<'_>, field: &mut FormFieldData) -> bool {
    let Some(is_focusable) = iter.read_bool() else {
        return false;
    };
    let Some(should_autocomplete) = iter.read_bool() else {
        return false;
    };
    field.is_focusable = is_focusable;
    field.should_autocomplete = should_autocomplete;
    true
}

/// `DeserializeSection8`: the CSS classes.
fn deserialize_section8(iter: &mut PickleIterator<'_>, field: &mut FormFieldData) -> bool {
    let Some(css_classes) = iter.read_string16() else {
        return false;
    };
    field.css_classes = css_classes;
    true
}

/// `DeserializeSection9`: the properties mask.
fn deserialize_section9(iter: &mut PickleIterator<'_>, field: &mut FormFieldData) -> bool {
    let Some(properties_mask) = iter.read_u32() else {
        return false;
    };
    field.properties_mask = properties_mask;
    true
}

/// `DeserializeSection10`: the id attribute.
fn deserialize_section10(iter: &mut PickleIterator<'_>, field: &mut FormFieldData) -> bool {
    let Some(id_attribute) = iter.read_string16() else {
        return false;
    };
    field.id_attribute = id_attribute;
    true
}

/// `DeserializeSection11`: the name attribute.
fn deserialize_section11(iter: &mut PickleIterator<'_>, field: &mut FormFieldData) -> bool {
    let Some(name_attribute) = iter.read_string16() else {
        return false;
    };
    field.name_attribute = name_attribute;
    true
}

/// `DeserializeSection12`: the text direction, then the options as value and
/// text pairs.
fn deserialize_section12(iter: &mut PickleIterator<'_>, field: &mut FormFieldData) -> bool {
    let Some(text_direction) = read_as_int(iter, text_direction_from_int) else {
        return false;
    };
    let Some(options) = read_select_option_vector(iter) else {
        return false;
    };
    field.text_direction = text_direction;
    field.options = options;
    true
}

/// `DeserializeSection13`: the nonce.
fn deserialize_section13(iter: &mut PickleIterator<'_>, field: &mut FormFieldData) -> bool {
    let Some(nonce) = iter.read_string16() else {
        return false;
    };
    field.nonce = nonce;
    true
}

/// `ReadStringVector`: an `int` count, then that many strings. A negative
/// count reads no strings.
fn read_string_vector(iter: &mut PickleIterator<'_>) -> Option<Vec<U16String>> {
    let size = iter.read_int()?;
    let mut strings = Vec::new();
    for _ in 0..size.max(0) {
        strings.push(iter.read_string16()?);
    }
    Some(strings)
}

/// `WriteSelectOption`: the value, then the text.
fn write_select_option(option: &SelectOption, pickle: &mut Pickle) {
    pickle.write_string16(&option.value);
    pickle.write_string16(&option.text);
}

/// `ReadSelectOption`.
fn read_select_option(iter: &mut PickleIterator<'_>) -> Option<SelectOption> {
    let value = iter.read_string16()?;
    let text = iter.read_string16()?;
    Some(SelectOption { value, text })
}

/// `ReadSelectOptionVector`: a count, then that many options.
fn read_select_option_vector(iter: &mut PickleIterator<'_>) -> Option<Vec<SelectOption>> {
    let size = iter.read_int()?;
    let mut options = Vec::new();
    for _ in 0..size.max(0) {
        options.push(read_select_option(iter)?);
    }
    Some(options)
}

/// `WriteSelectOptionVector`: a count, then the options.
fn write_select_option_vector(options: &[SelectOption], pickle: &mut Pickle) {
    pickle.write_int(options.len() as i32);
    for option in options {
        write_select_option(option, pickle);
    }
}

/// `FormControlTypeToString`: the name that the HTML form control has.
pub fn form_control_type_to_string(r#type: FormControlType) -> &'static str {
    match r#type {
        FormControlType::kContentEditable => "contenteditable",
        FormControlType::kInputDate => "date",
        FormControlType::kInputEmail => "email",
        FormControlType::kInputMonth => "month",
        FormControlType::kInputNumber => "number",
        FormControlType::kInputPassword => "password",
        FormControlType::kInputSearch => "search",
        FormControlType::kInputTelephone => "tel",
        FormControlType::kInputText => "text",
        FormControlType::kInputUrl => "url",
        FormControlType::kSelectOne => "select-one",
        FormControlType::kSyntheticSelectOne => "synthetic-select-one",
        FormControlType::kTextArea => "textarea",
    }
}

/// `StringToFormControlTypeDiscouraged`: the control type with this name, if
/// there is one. Only the known values are looked at.
pub fn string_to_form_control_type_discouraged(type_string: &[u8]) -> Option<FormControlType> {
    FormControlType::ALL
        .iter()
        .copied()
        .find(|&r#type| form_control_type_to_string(r#type).as_bytes() == type_string)
}

/// `operator<<(LogBuffer&, FormControlType)`: writes the name of the type.
pub fn write_form_control_type_to_log(buffer: &mut LogBuffer, r#type: FormControlType) {
    buffer.text(form_control_type_to_string(r#type));
}

impl FormFieldData {
    /// `FormFieldData::FormFieldData()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `FormFieldData::global_id()`.
    pub fn global_id(&self) -> FieldGlobalId {
        FieldGlobalId {
            frame_token: self.host_frame(),
            renderer_id: self.renderer_id(),
        }
    }

    /// `FormFieldData::renderer_form_id()`.
    pub fn renderer_form_id(&self) -> FormGlobalId {
        FormGlobalId {
            frame_token: self.host_frame(),
            renderer_id: self.host_form_id(),
        }
    }

    /// `FormFieldData::IsTextInputElement()`.
    pub fn is_text_input_element(&self) -> bool {
        matches!(
            self.form_control_type(),
            FormControlType::kInputText
                | FormControlType::kInputPassword
                | FormControlType::kInputSearch
                | FormControlType::kInputTelephone
                | FormControlType::kInputUrl
                | FormControlType::kInputEmail
                | FormControlType::kInputNumber
        )
    }

    /// `FormFieldData::IsPasswordInputElement()`.
    pub fn is_password_input_element(&self) -> bool {
        self.form_control_type() == FormControlType::kInputPassword
    }

    /// `FormFieldData::IsSelectElement()`.
    pub fn is_select_element(&self) -> bool {
        matches!(
            self.form_control_type(),
            FormControlType::kSelectOne | FormControlType::kSyntheticSelectOne
        )
    }

    /// `FormFieldData::IdenticalAndEquivalentDomElements`. The fields are
    /// compared in the order of the C++ tuple. Members that the C++ does not
    /// compare are left out here as well.
    pub fn identical_and_equivalent_dom_elements(
        a: &FormFieldData,
        b: &FormFieldData,
        exclusions: DenseSet<Exclusion>,
    ) -> bool {
        equality_view(a, &exclusions) == equality_view(b, &exclusions)
    }

    pub fn name(&self) -> &[u16] {
        &self.name
    }
    pub fn set_name(&mut self, name: U16String) {
        self.name = name;
    }
    pub fn id_attribute(&self) -> &[u16] {
        &self.id_attribute
    }
    pub fn set_id_attribute(&mut self, id_attribute: U16String) {
        self.id_attribute = id_attribute;
    }
    pub fn name_attribute(&self) -> &[u16] {
        &self.name_attribute
    }
    pub fn set_name_attribute(&mut self, name_attribute: U16String) {
        self.name_attribute = name_attribute;
    }
    pub fn label(&self) -> &[u16] {
        &self.label
    }
    pub fn set_label(&mut self, label: U16String) {
        self.label = label;
    }
    pub fn value(&self) -> &[u16] {
        &self.value
    }
    pub fn set_value(&mut self, value: U16String) {
        self.value = value;
    }
    pub fn selected_option_text(&self) -> &Option<U16String> {
        &self.selected_option_text
    }
    pub fn set_selected_option_text(&mut self, selected_option_text: U16String) {
        self.selected_option_text = Some(selected_option_text);
    }
    pub fn selected_text(&self) -> &[u16] {
        &self.selected_text
    }
    pub fn set_selected_text(&mut self, selected_text: U16String) {
        self.selected_text = selected_text;
    }
    pub fn form_control_type(&self) -> FormControlType {
        self.form_control_type
    }
    pub fn set_form_control_type(&mut self, form_control_type: FormControlType) {
        self.form_control_type = form_control_type;
    }
    pub fn autocomplete_attribute(&self) -> &[u8] {
        &self.autocomplete_attribute
    }
    pub fn set_autocomplete_attribute(&mut self, autocomplete_attribute: Vec<u8>) {
        self.autocomplete_attribute = autocomplete_attribute;
    }
    pub fn parsed_autocomplete(&self) -> &Option<AutocompleteParsingResult> {
        &self.parsed_autocomplete
    }
    pub fn set_parsed_autocomplete(
        &mut self,
        parsed_autocomplete: Option<AutocompleteParsingResult>,
    ) {
        self.parsed_autocomplete = parsed_autocomplete;
    }
    pub fn pattern(&self) -> &[u16] {
        &self.pattern
    }
    pub fn set_pattern(&mut self, pattern: U16String) {
        self.pattern = pattern;
    }
    pub fn placeholder(&self) -> &[u16] {
        &self.placeholder
    }
    pub fn set_placeholder(&mut self, placeholder: U16String) {
        self.placeholder = placeholder;
    }
    pub fn placeholder_attribute(&self) -> &[u16] {
        &self.placeholder_attribute
    }
    pub fn set_placeholder_attribute(&mut self, placeholder_attribute: U16String) {
        self.placeholder_attribute = placeholder_attribute;
    }
    pub fn css_classes(&self) -> &[u16] {
        &self.css_classes
    }
    pub fn set_css_classes(&mut self, css_classes: U16String) {
        self.css_classes = css_classes;
    }
    pub fn aria_label(&self) -> &[u16] {
        &self.aria_label
    }
    pub fn set_aria_label(&mut self, aria_label: U16String) {
        self.aria_label = aria_label;
    }
    pub fn aria_description(&self) -> &[u16] {
        &self.aria_description
    }
    pub fn set_aria_description(&mut self, aria_description: U16String) {
        self.aria_description = aria_description;
    }
    pub fn nonce(&self) -> &[u16] {
        &self.nonce
    }
    pub fn set_nonce(&mut self, nonce: U16String) {
        self.nonce = nonce;
    }
    pub fn host_frame(&self) -> LocalFrameToken {
        self.host_frame
    }
    pub fn set_host_frame(&mut self, host_frame: LocalFrameToken) {
        self.host_frame = host_frame;
    }
    pub fn renderer_id(&self) -> FieldRendererId {
        self.renderer_id
    }
    pub fn set_renderer_id(&mut self, renderer_id: FieldRendererId) {
        self.renderer_id = renderer_id;
    }
    pub fn host_form_id(&self) -> FormRendererId {
        self.host_form_id
    }
    pub fn set_host_form_id(&mut self, host_form_id: FormRendererId) {
        self.host_form_id = host_form_id;
    }
    pub fn host_form_signature(&self) -> FormSignature {
        self.host_form_signature
    }
    pub fn set_host_form_signature(&mut self, host_form_signature: FormSignature) {
        self.host_form_signature = host_form_signature;
    }
    pub fn host_form_structural_signature(&self) -> FormSignature {
        self.host_form_structural_signature
    }
    pub fn set_host_form_structural_signature(
        &mut self,
        host_form_structural_signature: FormSignature,
    ) {
        self.host_form_structural_signature = host_form_structural_signature;
    }
    pub fn origin(&self) -> &Origin {
        &self.origin
    }
    pub fn set_origin(&mut self, origin: Origin) {
        self.origin = origin;
    }
    pub fn form_control_ax_id(&self) -> i32 {
        self.form_control_ax_id
    }
    pub fn set_form_control_ax_id(&mut self, form_control_ax_id: i32) {
        self.form_control_ax_id = form_control_ax_id;
    }
    pub fn max_length(&self) -> u64 {
        self.max_length
    }
    pub fn set_max_length(&mut self, max_length: u64) {
        self.max_length = max_length;
    }
    pub fn is_autofilled_according_to_renderer(&self) -> bool {
        self.is_autofilled_according_to_renderer
    }
    pub fn set_is_autofilled_according_to_renderer(&mut self, value: bool) {
        self.is_autofilled_according_to_renderer = value;
    }
    pub fn is_focusable(&self) -> bool {
        self.is_focusable
    }
    pub fn set_is_focusable(&mut self, is_focusable: bool) {
        self.is_focusable = is_focusable;
    }
    pub fn is_visible(&self) -> bool {
        self.is_visible
    }
    pub fn set_is_visible(&mut self, is_visible: bool) {
        self.is_visible = is_visible;
    }
    pub fn should_autocomplete(&self) -> bool {
        self.should_autocomplete
    }
    pub fn set_should_autocomplete(&mut self, should_autocomplete: bool) {
        self.should_autocomplete = should_autocomplete;
    }
    pub fn role(&self) -> FormFieldData_RoleAttribute {
        self.role
    }
    pub fn set_role(&mut self, role: FormFieldData_RoleAttribute) {
        self.role = role;
    }
    pub fn text_direction(&self) -> TextDirection {
        self.text_direction
    }
    pub fn set_text_direction(&mut self, text_direction: TextDirection) {
        self.text_direction = text_direction;
    }
    pub fn properties_mask(&self) -> FieldPropertiesMask {
        self.properties_mask
    }
    pub fn set_properties_mask(&mut self, properties_mask: FieldPropertiesMask) {
        self.properties_mask = properties_mask;
    }
    pub fn is_enabled(&self) -> bool {
        self.is_enabled
    }
    pub fn set_is_enabled(&mut self, is_enabled: bool) {
        self.is_enabled = is_enabled;
    }
    pub fn is_readonly(&self) -> bool {
        self.is_readonly
    }
    pub fn set_is_readonly(&mut self, is_readonly: bool) {
        self.is_readonly = is_readonly;
    }
    pub fn user_input(&self) -> &[u16] {
        &self.user_input
    }
    pub fn set_user_input(&mut self, user_input: U16String) {
        self.user_input = user_input;
    }
    pub fn allows_writing_suggestions(&self) -> bool {
        self.allows_writing_suggestions
    }
    pub fn set_allows_writing_suggestions(&mut self, value: bool) {
        self.allows_writing_suggestions = value;
    }
    pub fn options(&self) -> &[SelectOption] {
        &self.options
    }
    pub fn set_options(&mut self, options: Vec<SelectOption>) {
        self.options = options;
    }
    pub fn label_source(&self) -> FormFieldData_LabelSource {
        self.label_source
    }
    pub fn set_label_source(&mut self, label_source: FormFieldData_LabelSource) {
        self.label_source = label_source;
    }
    pub fn bounds(&self) -> &RectF {
        &self.bounds
    }
    pub fn set_bounds(&mut self, bounds: RectF) {
        self.bounds = bounds;
    }
    pub fn datalist_options(&self) -> &[SelectOption] {
        &self.datalist_options
    }
    pub fn set_datalist_options(&mut self, datalist_options: Vec<SelectOption>) {
        self.datalist_options = datalist_options;
    }
    pub fn force_override(&self) -> bool {
        self.force_override
    }
    pub fn set_force_override(&mut self, force_override: bool) {
        self.force_override = force_override;
    }
}

/// `SerializeFormFieldData`: writes the field with the current pickle version.
pub fn serialize_form_field_data(field_data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_int(FORM_FIELD_DATA_PICKLE_VERSION);
    pickle.write_string16(field_data.label());
    pickle.write_string16(field_data.name());
    pickle.write_string16(field_data.value());
    pickle.write_string(form_control_type_to_string(field_data.form_control_type()));
    // parsed_autocomplete is not serialized. See http://crbug.com/1353392.
    pickle.write_string(field_data.autocomplete_attribute());
    pickle.write_u64(field_data.max_length());
    pickle.write_bool(field_data.is_autofilled_according_to_renderer());
    pickle.write_bool(field_data.is_focusable());
    pickle.write_bool(field_data.should_autocomplete());
    pickle.write_int(field_data.role() as i32);
    pickle.write_int(field_data.text_direction() as i32);
    write_select_option_vector(field_data.options(), pickle);
    pickle.write_string16(field_data.placeholder());
    pickle.write_string16(field_data.css_classes());
    pickle.write_u32(field_data.properties_mask());
    pickle.write_string16(field_data.id_attribute());
    pickle.write_string16(field_data.name_attribute());
    pickle.write_string16(field_data.nonce());
}

/// `kFormFieldDataPickleVersion`.
pub const FORM_FIELD_DATA_PICKLE_VERSION: i32 = 11;

/// `DeserializeFormFieldData`: reads a field of any version up to the current
/// one. On failure the field is not changed.
pub fn deserialize_form_field_data(
    iter: &mut PickleIterator<'_>,
    field_data: &mut FormFieldData,
) -> bool {
    let Some(version) = iter.read_int() else {
        return false;
    };
    let Some(sections) = sections_of_version(version) else {
        return false;
    };
    let mut temp = FormFieldData::default();
    for &section in sections {
        if !deserialize_section(section, iter, &mut temp) {
            return false;
        }
    }
    *field_data = temp;
    true
}

/// `operator<<(std::ostream&, const FormFieldData&)`, and the indented form
/// that `FormData` prints for each of its fields.
pub fn print_with_indentation(field: &FormFieldData, indentation: usize, title: &str) -> String {
    let space = " ".repeat(indentation);
    let mut out = String::new();
    out.push_str(&space);
    out.push('{');
    if !title.is_empty() {
        out.push_str(&format!(" /*{title}*/"));
    }
    out.push('\n');
    let mut property = |name: &str, value: String| {
        out.push_str(&format!("{space}  {name}: {value},\n"));
    };
    // `operator<<` exists for FieldGlobalId and FormRendererId, so `PrintWrapper` quotes them.
    property("global_id", format!("\"{}\"", field.global_id()));
    property("label", print_u16(field.label()));
    property("origin", print_origin(field.origin()));
    property("host_form_id", format!("\"{}\"", field.host_form_id()));
    property(
        "host_form_signature",
        field.host_form_signature().value().to_string(),
    );
    property("name", print_u16(field.name()));
    property("id_attribute", print_u16(field.id_attribute()));
    property("name_attribute", print_u16(field.name_attribute()));
    property("value", print_u16(field.value()));
    property("selected_text", print_u16(field.selected_text()));
    property(
        "form_control_type",
        form_control_type_to_string(field.form_control_type()).to_string(),
    );
    property(
        "autocomplete_attribute",
        format!(
            "\"{}\"",
            String::from_utf8_lossy(field.autocomplete_attribute())
        ),
    );
    property(
        "parsed_autocomplete",
        match field.parsed_autocomplete() {
            Some(parsed) => format!("std::optional(\"{parsed}\")"),
            None => "std::nullopt".to_string(),
        },
    );
    property("pattern", print_u16(field.pattern()));
    property("aria_label", print_u16(field.aria_label()));
    property("aria_description", print_u16(field.aria_description()));
    property("nonce", print_u16(field.nonce()));
    property("placeholder", print_u16(field.placeholder()));
    property("max_length", field.max_length().to_string());
    property("css_classes", print_u16(field.css_classes()));
    property(
        "is_autofilled_according_to_renderer",
        field.is_autofilled_according_to_renderer().to_string(),
    );
    property(
        "should_autocomplete",
        field.should_autocomplete().to_string(),
    );
    property("role", (field.role() as i32).to_string());
    property(
        "text_direction",
        (field.text_direction() as i32).to_string(),
    );
    property("is_enabled", field.is_enabled().to_string());
    property("is_readonly", field.is_readonly().to_string());
    property("is_focusable", field.is_focusable().to_string());
    property("is_visible", field.is_visible().to_string());
    property("user_input", print_u16(field.user_input()));
    property("label_source", (field.label_source() as i32).to_string());
    // `gfx::RectF` has no `operator<<`, so `PrintWrapper` prints its `ToString()`, quoted.
    property("bounds", format!("\"{}\"", field.bounds()));
    out.push_str(&format!("{space}}}"));
    out
}

/// `operator<<(std::ostream&, const FormFieldData&)`.
pub fn print_form_field_data(field: &FormFieldData) -> String {
    print_with_indentation(field, 0, "FormFieldData")
}

/// Prints a UTF-16 string quoted, with bytes that are not valid UTF-16
/// replaced by U+FFFD.
pub(crate) fn print_u16(text: &[u16]) -> String {
    format!("\"{}\"", String::from_utf16_lossy(text))
}

/// Prints an origin quoted, as its serialization.
pub(crate) fn print_origin(origin: &Origin) -> String {
    format!("\"{}\"", String::from_utf8_lossy(&origin.serialize()))
}

/// `operator<<(LogBuffer&, const FormFieldData&)`: the field as a table.
pub fn write_form_field_data_to_log(buffer: &mut LogBuffer, field: &FormFieldData) {
    buffer.tag("table");
    {
        let mut row = buffer.tr();
        row.cell_text("Name:");
        row.cell(|b| {
            b.text_utf16(field.name());
        });
    }
    {
        let mut row = buffer.tr();
        row.cell_text("Identifiers:");
        let text = format!(
            "renderer id: {}, host frame: {} ({}), host form renderer id: {}",
            field.renderer_id().value(),
            field.renderer_form_id().frame_token.to_token_string(),
            String::from_utf8_lossy(&field.origin().serialize()),
            field.host_form_id().value(),
        );
        row.cell_text(&text);
    }
    {
        let mut row = buffer.tr();
        row.cell_text("Origin:");
        row.cell_text(&String::from_utf8_lossy(&field.origin().serialize()));
    }
    write_text_row(buffer, "Name attribute:", field.name_attribute());
    write_text_row(buffer, "Id attribute:", field.id_attribute());
    const MAX_LABEL_SIZE: usize = 100;
    let truncated_label = &field.label()[..field.label().len().min(MAX_LABEL_SIZE)];
    write_text_row(buffer, "Label:", truncated_label);
    {
        let mut row = buffer.tr();
        row.cell_text("Form control type:");
        row.cell(|b| write_form_control_type_to_log(b, field.form_control_type()));
    }
    {
        let mut row = buffer.tr();
        row.cell_text("Autocomplete attribute:");
        row.cell_text(&String::from_utf8_lossy(field.autocomplete_attribute()));
    }
    {
        let mut row = buffer.tr();
        row.cell_text("Parsed autocomplete attribute:");
        let text = field
            .parsed_autocomplete()
            .as_ref()
            .map(|parsed| parsed.to_string())
            .unwrap_or_default();
        row.cell_text(&text);
    }
    write_text_row(buffer, "Aria label:", field.aria_label());
    write_text_row(buffer, "Aria description:", field.aria_description());
    write_bool_row(buffer, "Is focusable:", field.is_focusable());
    write_bool_row(buffer, "Is enabled:", field.is_enabled());
    write_bool_row(buffer, "Is readonly:", field.is_readonly());
    {
        let mut row = buffer.tr();
        row.cell_text("Is empty:");
        row.cell_text(if field.value().is_empty() {
            "Yes"
        } else {
            "No"
        });
    }
    {
        let mut row = buffer.tr();
        row.cell_text("Value:");
        row.cell(|b| {
            b.text_utf16(field.value());
        });
        row.set_parent_tag_contains_pii();
    }
    buffer.ctag();
}

fn write_text_row(buffer: &mut LogBuffer, title: &str, text: &[u16]) {
    let mut row = buffer.tr();
    row.cell_text(title);
    row.cell(|b| {
        b.text_utf16(text);
    });
}

fn write_bool_row(buffer: &mut LogBuffer, title: &str, value: bool) {
    let mut row = buffer.tr();
    row.cell_text(title);
    row.cell_text(if value { "true" } else { "false" });
}

#[cfg(test)]
mod tests;
