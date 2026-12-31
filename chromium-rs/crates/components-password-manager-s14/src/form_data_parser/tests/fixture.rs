// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fixture of the form parser tests: the descriptions of fields, the
//! construction of the form with its expected results, and the checks of the
//! parsing result. This is the port of `FormParserTest` and its helpers in
//! `form_data_parser_unittest.cc`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use chromium_base::metrics::Histograms;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::{
    FormControlType, SubmissionIndicatorEvent,
};
use components_autofill_s3::unique_ids::FieldRendererId;
use components_autofill_s4::field_types::FieldType;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::{field_properties_flags, FormFieldData};
use components_autofill_s8::signatures::FieldSignature;
use components_password_manager_s4::browser::password_form::{
    AlternativeElement, AlternativeElementVector, Scheme, Type as PasswordFormKind,
};
use components_password_manager_s5::form_parsing::password_field_prediction::{
    FormPredictions, PasswordFieldPrediction,
};
use services_metrics_s1::ukm_source_id::SourceId;
use third_party_api::icu::{TextServices, WordSegment};
use url_parse_s1::gurl;

use super::super::{FormDataParser, FormParsingResult, Mode, ReadonlyPasswordFields};
use super::regex::TestRegexEngine;

/// `kNonimportantValue`: marks a field whose value, id or name is a unique
/// string made in [`FormParserFixture::get_form_data_and_expectation`].
pub(super) const NON_IMPORTANT_VALUE: Option<&str> = None;

/// `kTestUkmSourceId`.
pub(super) const TEST_UKM_SOURCE_ID: SourceId = 0x1234;

/// `ElementRole`: the role that a field has in the expected result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ElementRole {
    #[default]
    None,
    Username,
    CurrentPassword,
    NewPassword,
    ConfirmationPassword,
    /// Used for fields tagged only for webauthn autocomplete.
    Webauthn,
}

/// `FieldDataDescription`: describes one field of a test form and what the
/// parser is expected to make of it.
///
/// The C++ defaults are in [`Default`]. `value`, `id_attribute` and `name` use
/// `None` where the C++ uses `kNonimportantValue`: a unique string is made.
/// `manual_generation_enabled` is `None` where the C++ default depends on the
/// form control type.
#[derive(Clone, Debug)]
pub(super) struct FieldDataDescription {
    pub role: ElementRole,
    pub role_filling: ElementRole,
    pub role_saving: ElementRole,
    pub is_focusable: bool,
    pub is_enabled: bool,
    pub is_readonly: bool,
    pub properties_mask: u32,
    pub autocomplete_attribute: Option<&'static str>,
    pub value: Option<&'static str>,
    pub user_input: &'static str,
    pub id_attribute: Option<&'static str>,
    pub name: Option<&'static str>,
    pub form_control_type: FormControlType,
    pub server_predicted_type: Option<FieldType>,
    pub is_server_override: bool,
    pub model_predicted_type: Option<FieldType>,
    /// If set, the rank among the predicted usernames of the form.
    pub predicted_username: Option<usize>,
    pub max_length_attr: u64,
    pub manual_generation_enabled: Option<bool>,
}

impl Default for FieldDataDescription {
    fn default() -> Self {
        Self {
            role: ElementRole::None,
            role_filling: ElementRole::None,
            role_saving: ElementRole::None,
            is_focusable: true,
            is_enabled: true,
            is_readonly: false,
            properties_mask: field_properties_flags::NO_FLAGS,
            autocomplete_attribute: None,
            value: NON_IMPORTANT_VALUE,
            user_input: "",
            id_attribute: NON_IMPORTANT_VALUE,
            name: NON_IMPORTANT_VALUE,
            form_control_type: FormControlType::kInputText,
            server_predicted_type: None,
            is_server_override: false,
            model_predicted_type: None,
            predicted_username: None,
            max_length_attr: components_autofill_s8::form_field_data::DEFAULT_MAX_LENGTH,
            manual_generation_enabled: None,
        }
    }
}

/// `FormParsingTestCase`: a form to parse, and the expected results.
#[derive(Clone, Debug)]
pub(super) struct FormParsingTestCase {
    pub description_for_logging: &'static str,
    pub fields: Vec<FieldDataDescription>,
    /// `None` where the C++ uses -1: no checking.
    pub number_of_all_alternative_passwords: Option<usize>,
    pub number_of_all_alternative_usernames: Option<usize>,
    /// `None` means no checking.
    pub all_alternative_passwords: Option<AlternativeElementVector>,
    pub all_alternative_usernames: Option<AlternativeElementVector>,
    pub readonly_status: Option<ReadonlyPasswordFields>,
    pub readonly_status_for_saving: Option<ReadonlyPasswordFields>,
    pub readonly_status_for_filling: Option<ReadonlyPasswordFields>,
    /// If the result should be marked as only useful for fallbacks.
    pub fallback_only: bool,
    pub submission_event: SubmissionIndicatorEvent,
    pub is_new_password_reliable: Option<bool>,
    pub form_has_autofilled_value: bool,
    pub accepts_webauthn_credentials: bool,
}

impl Default for FormParsingTestCase {
    fn default() -> Self {
        Self {
            description_for_logging: "",
            fields: Vec::new(),
            number_of_all_alternative_passwords: None,
            number_of_all_alternative_usernames: None,
            all_alternative_passwords: None,
            all_alternative_usernames: None,
            readonly_status: None,
            readonly_status_for_saving: None,
            readonly_status_for_filling: None,
            fallback_only: false,
            submission_event: SubmissionIndicatorEvent::NONE,
            is_new_password_reliable: None,
            form_has_autofilled_value: false,
            accepts_webauthn_credentials: false,
        }
    }
}

/// `ParseResultIds`: the renderer ids of the fields that are expected in the
/// username and password roles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ParseResultIds {
    pub username_id: FieldRendererId,
    pub password_id: FieldRendererId,
    pub new_password_id: FieldRendererId,
    pub confirmation_password_id: FieldRendererId,
    pub webauthn_ids: Vec<FieldRendererId>,
    pub manual_generation_enabled_ids: Vec<FieldRendererId>,
}

impl ParseResultIds {
    /// `IsEmpty()`. The manual generation ids are not counted.
    pub fn is_empty(&self) -> bool {
        !self.username_id.is_set()
            && !self.password_id.is_set()
            && !self.new_password_id.is_set()
            && !self.confirmation_password_id.is_set()
            && self.webauthn_ids.is_empty()
    }

    /// `UpdateResultWithIdByRole()`.
    fn update_by_role(&mut self, id: FieldRendererId, role: ElementRole) {
        match role {
            ElementRole::None => {}
            ElementRole::Username => {
                assert!(!self.username_id.is_set());
                self.username_id = id;
            }
            ElementRole::Webauthn => self.webauthn_ids.push(id),
            ElementRole::CurrentPassword => {
                assert!(!self.password_id.is_set());
                self.password_id = id;
            }
            ElementRole::NewPassword => {
                assert!(!self.new_password_id.is_set());
                self.new_password_id = id;
            }
            ElementRole::ConfirmationPassword => {
                assert!(!self.confirmation_password_id.is_set());
                self.confirmation_password_id = id;
            }
        }
    }
}

/// `LowerCaseText`: the text services of the tests. `ToLower` is Rust's full
/// lower-casing. The other calls are not made by the form parser.
#[derive(Debug, Default)]
pub(super) struct TestTextServices;

impl TextServices for TestTextServices {
    fn word_segments(&self, _text: &[u16]) -> Option<Vec<WordSegment>> {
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

/// `CreateField()`: a field with `type` and `value`, with a fresh renderer id.
pub(super) fn create_field(
    fixture: &mut FormParserFixture,
    form_control_type: FormControlType,
    value: &str,
) -> FormFieldData {
    let mut field = FormFieldData::new();
    field.set_form_control_type(form_control_type);
    field.set_value(value.encode_utf16().collect());
    field.set_renderer_id(fixture.unique_id());
    field
}

/// The forms and expectations that one test case gives.
pub(super) struct PreparedForm {
    pub form: FormData,
    pub server_predictions: FormPredictions,
    pub model_predictions: BTreeMap<FieldRendererId, FieldType>,
    pub fill_result: ParseResultIds,
    pub save_result: ParseResultIds,
}

/// `FormParserTest`: the renderer ids of one test are distinct, starting at 10.
pub(super) struct FormParserFixture {
    renderer_id_counter: u64,
    /// The histograms of the parsers that `check_test_data` creates. They are
    /// shared, so a test can read the samples afterwards.
    pub histograms: Histograms,
}

impl Default for FormParserFixture {
    fn default() -> Self {
        Self {
            renderer_id_counter: 10,
            histograms: Histograms::default(),
        }
    }
}

impl FormParserFixture {
    /// `FormDataParser parser;`: a parser with the test regex engine and text
    /// services, which records into the histograms of this fixture.
    pub fn new_parser(&self) -> FormDataParser {
        FormDataParser::new(
            Arc::new(TestRegexEngine),
            Arc::new(TestTextServices),
            self.histograms.clone(),
        )
    }

    /// `GetUniqueId()`: a renderer id that no other call of this test returns.
    pub fn unique_id(&mut self) -> FieldRendererId {
        let id = FieldRendererId::new(self.renderer_id_counter);
        self.renderer_id_counter += 1;
        id
    }

    /// `StampUniqueSuffix()`: `base_str` with `_` and a unique number.
    pub fn stamp_unique_suffix(&mut self, base: &str) -> String {
        let id = self.unique_id();
        format!("{base}_{}", id.value())
    }

    /// `GetFormDataAndExpectation()`: creates the form for `test_case` and the
    /// expected ids in filling and saving mode.
    pub fn get_form_data_and_expectation(
        &mut self,
        test_case: &FormParsingTestCase,
    ) -> PreparedForm {
        let mut form = FormData::new();
        form.set_action(gurl("http://example1.com"));
        form.set_url(gurl("http://example2.com"));
        form.set_submission_event(test_case.submission_event);

        let mut server_predictions = FormPredictions::default();
        let mut model_predictions = BTreeMap::new();
        let mut fill_result = ParseResultIds::default();
        let mut save_result = ParseResultIds::default();
        let mut username_predictions: Vec<FieldRendererId> = Vec::new();

        for description in &test_case.fields {
            let mut field = FormFieldData::new();
            let renderer_id = self.unique_id();
            field.set_renderer_id(renderer_id);
            match description.id_attribute {
                NON_IMPORTANT_VALUE => {
                    let id = self.stamp_unique_suffix("html_id");
                    field.set_id_attribute(id.encode_utf16().collect());
                }
                Some(id) => field.set_id_attribute(id.encode_utf16().collect()),
            }
            match description.name {
                NON_IMPORTANT_VALUE => {
                    let name = self.stamp_unique_suffix("html_name");
                    field.set_name(name.encode_utf16().collect());
                }
                Some(name) => field.set_name(name.encode_utf16().collect()),
            }
            field.set_name_attribute(field.name().to_vec());
            field.set_form_control_type(description.form_control_type);
            field.set_is_focusable(description.is_focusable);
            field.set_is_enabled(description.is_enabled);
            field.set_is_readonly(description.is_readonly);
            field.set_properties_mask(description.properties_mask);
            field.set_max_length(description.max_length_attr);
            match description.value {
                NON_IMPORTANT_VALUE => {
                    let value = self.stamp_unique_suffix("value");
                    field.set_value(value.encode_utf16().collect());
                }
                Some(value) => field.set_value(value.encode_utf16().collect()),
            }
            if let Some(autocomplete) = description.autocomplete_attribute {
                field.set_autocomplete_attribute(autocomplete.as_bytes().to_vec());
            }
            if !description.user_input.is_empty() {
                field.set_user_input(description.user_input.encode_utf16().collect());
            }
            // Only non-empty fields are considered in the saving mode. A unique
            // value is never empty.
            let value_is_non_empty = match description.value {
                NON_IMPORTANT_VALUE => true,
                Some(value) => !value.is_empty(),
            };
            let field_type_is_password =
                description.form_control_type == FormControlType::kInputPassword;
            form.mutable_fields().push(field);

            if description.role == ElementRole::None {
                fill_result.update_by_role(renderer_id, description.role_filling);
                save_result.update_by_role(renderer_id, description.role_saving);
            } else {
                fill_result.update_by_role(renderer_id, description.role);
                save_result.update_by_role(renderer_id, description.role);
            }

            let manual_generation_enabled = description
                .manual_generation_enabled
                .unwrap_or(field_type_is_password);
            if manual_generation_enabled {
                fill_result.manual_generation_enabled_ids.push(renderer_id);
                if value_is_non_empty {
                    save_result.manual_generation_enabled_ids.push(renderer_id);
                }
            }

            if let Some(predicted) = description.server_predicted_type {
                server_predictions.fields.push(PasswordFieldPrediction::new(
                    renderer_id,
                    FieldSignature::new(123),
                    predicted,
                    description.is_server_override,
                ));
            }
            if let Some(predicted) = description.model_predicted_type {
                model_predictions.insert(renderer_id, predicted);
            }
            if let Some(rank) = description.predicted_username {
                if username_predictions.len() <= rank {
                    username_predictions.resize(rank + 1, FieldRendererId::default());
                }
                username_predictions[rank] = renderer_id;
            }
        }

        // Unused ranks are padded with fresh ids, which no field has. They must
        // be ignored by the parser.
        for id in username_predictions.iter_mut() {
            if !id.is_set() {
                *id = self.unique_id();
            }
        }
        form.set_username_predictions(username_predictions);

        PreparedForm {
            form,
            server_predictions,
            model_predictions,
            fill_result,
            save_result,
        }
    }

    /// `CheckTestData()`: parses each case in filling and saving mode, and
    /// checks the results.
    pub fn check_test_data(&mut self, test_cases: &[FormParsingTestCase]) {
        for test_case in test_cases {
            let prepared = self.get_form_data_and_expectation(test_case);
            let mut parser = self.new_parser();
            parser.set_server_predictions(prepared.server_predictions.clone());
            parser.set_model_predictions(prepared.model_predictions.clone());
            for mode in [Mode::Filling, Mode::Saving] {
                let description = test_case.description_for_logging;
                let parsing_result = parser.parse_and_return_parsing_result(
                    &prepared.form,
                    mode,
                    &BTreeSet::new(),
                    Some(TEST_UKM_SOURCE_ID),
                );
                let expected_ids = if mode == Mode::Filling {
                    &prepared.fill_result
                } else {
                    &prepared.save_result
                };
                let context = format!("{description}, parsing mode = {mode:?}");

                if expected_ids.is_empty() {
                    assert!(
                        parsing_result.password_form.is_none(),
                        "{context}: Expected no parsed results"
                    );
                } else {
                    let form = parsing_result
                        .password_form
                        .as_deref()
                        .unwrap_or_else(|| panic!("{context}: Expected successful parsing"));
                    assert_eq!(Scheme::Html, form.scheme, "{context}");
                    assert!(!form.blocked_by_user, "{context}");
                    assert_eq!(PasswordFormKind::FormSubmission, form.r#type, "{context}");
                    assert_eq!(
                        test_case.submission_event, form.submission_event,
                        "{context}"
                    );
                    if let Some(reliable) = test_case.is_new_password_reliable {
                        if mode == Mode::Filling {
                            assert_eq!(reliable, parsing_result.is_new_password_reliable);
                        }
                    }
                    assert_eq!(
                        test_case.accepts_webauthn_credentials && mode == Mode::Filling,
                        form.accepts_webauthn_credentials,
                        "{context}"
                    );
                    assert_eq!(
                        test_case.form_has_autofilled_value, form.form_has_autofilled_value,
                        "{context}"
                    );

                    check_password_form_fields(&parsing_result, &prepared.form, expected_ids);
                    check_all_values_unique(&form.all_alternative_passwords);
                    check_all_values_unique(&form.all_alternative_usernames);
                    if let Some(number) = test_case.number_of_all_alternative_passwords {
                        assert_eq!(number, form.all_alternative_passwords.len(), "{context}");
                    }
                    if let Some(expected) = &test_case.all_alternative_passwords {
                        assert_eq!(expected, &form.all_alternative_passwords, "{context}");
                    }
                    if let Some(number) = test_case.number_of_all_alternative_usernames {
                        assert_eq!(number, form.all_alternative_usernames.len(), "{context}");
                    }
                    if let Some(expected) = &test_case.all_alternative_usernames {
                        assert_eq!(expected, &form.all_alternative_usernames, "{context}");
                    }
                    if mode == Mode::Saving {
                        assert_eq!(test_case.fallback_only, form.only_for_fallback, "{context}");
                    }
                }

                if let Some(expected) = test_case.readonly_status {
                    assert_eq!(expected, parser.readonly_status(), "{context}");
                } else {
                    let expected = if mode == Mode::Saving {
                        test_case.readonly_status_for_saving
                    } else {
                        test_case.readonly_status_for_filling
                    };
                    if let Some(expected) = expected {
                        assert_eq!(expected, parser.readonly_status(), "{context}");
                    }
                }
            }
        }
    }
}

/// `CheckField()`. Checks that `fields` has the field `renderer_id` with the
/// name `element_name` and the value `element_value`. The value is the user
/// input if there is one. An unset `renderer_id` means that the name and the
/// value are empty.
fn check_field(
    fields: &[FormFieldData],
    renderer_id: FieldRendererId,
    element_name: &[u16],
    element_value: Option<&[u16]>,
    element_kind: &str,
) {
    if !renderer_id.is_set() {
        assert!(element_name.is_empty(), "{element_kind}: name");
        if let Some(value) = element_value {
            assert!(value.is_empty(), "{element_kind}: value");
        }
        return;
    }
    let field = fields
        .iter()
        .find(|field| field.renderer_id() == renderer_id)
        .unwrap_or_else(|| panic!("{element_kind}: no field with renderer id {renderer_id:?}"));
    assert_eq!(field.name(), element_name, "{element_kind}: name");
    let expected_value = if field.user_input().is_empty() {
        field.value()
    } else {
        field.user_input()
    };
    if let Some(value) = element_value {
        assert_eq!(expected_value, value, "{element_kind}: value");
    }
}

/// `CheckPasswordFormFields()`.
fn check_password_form_fields(
    parsing_result: &FormParsingResult,
    form_data: &FormData,
    expectations: &ParseResultIds,
) {
    let form = parsing_result
        .password_form
        .as_deref()
        .unwrap_or_else(|| panic!("no password form"));
    check_field(
        form_data.fields(),
        expectations.username_id,
        &form.username_element,
        Some(&form.username_value),
        "username",
    );
    assert_eq!(
        expectations.username_id, form.username_element_renderer_id,
        "username renderer id"
    );

    let password_value = form.password_value.value();
    check_field(
        form_data.fields(),
        expectations.password_id,
        &form.password_element,
        Some(&password_value),
        "password",
    );
    assert_eq!(
        expectations.password_id, form.password_element_renderer_id,
        "password renderer id"
    );

    let new_password_value = form.new_password_value.value();
    check_field(
        form_data.fields(),
        expectations.new_password_id,
        &form.new_password_element,
        Some(&new_password_value),
        "new_password",
    );

    check_field(
        form_data.fields(),
        expectations.confirmation_password_id,
        &form.confirmation_password_element,
        None,
        "confirmation_password",
    );

    // The C++ uses IsSupersetOf: every expected id must be there.
    for id in &expectations.manual_generation_enabled_ids {
        assert!(
            parsing_result.manual_generation_enabled_fields.contains(id),
            "manual generation for {id:?} is missing"
        );
    }
}

/// `CheckAllValuesUnique()`: the values of the alternative elements are unique.
fn check_all_values_unique(elements: &[AlternativeElement]) {
    let mut seen = BTreeSet::new();
    for element in elements {
        assert!(
            seen.insert(element.value.clone()),
            "{:?} is duplicated",
            String::from_utf16_lossy(&element.value)
        );
    }
}
