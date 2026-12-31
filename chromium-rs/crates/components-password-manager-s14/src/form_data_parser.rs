// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/form_parsing/form_data_parser.{h,cc}`.
//!
//! The parser turns the fields of a form into a [`PasswordForm`]. It uses, in
//! this order, the field types of the model predictions, the server
//! predictions, the autocomplete attributes and local heuristics.
//!
//! The regular expressions need a [`RegexEngine`] and the lower-casing of
//! stored usernames needs [`TextServices`]. Both are taken at construction.
//! The histograms are recorded in the [`Histograms`] that is given to
//! [`FormDataParser::new`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use chromium_base::metrics::Histograms;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s1::autofill_regexes::RegexEngine;
use components_autofill_s1::matches_regex_static;
use components_autofill_s3::password_form_classification::PasswordFormClassification;
use components_autofill_s3::unique_ids::{FieldGlobalId, FieldRendererId};
use components_autofill_s4::field_types::FieldType;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::{field_properties_flags, FormFieldData};
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s1::common::password_manager_constants as constants;
use components_password_manager_s4::browser::password_form::{
    AlternativeElement, PasswordForm, Scheme, Type as PasswordFormKind,
};
use components_password_manager_s5::form_parsing::password_field_prediction::{
    derive_from_field_type, CredentialFieldType, FormPredictions,
};
use components_password_manager_s6::password_manager_util::can_field_be_considered_as_single_username;
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder;
use third_party_api::icu::TextServices;
use url_s2::gurl::GURL;

/// `AutocompleteFlag`: the kind of field that the autocomplete attribute names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutocompleteFlag {
    #[default]
    None,
    Username,
    CurrentPassword,
    NewPassword,
    /// Represents the whole family of cc-* flags.
    CreditCardField,
    OneTimeCode,
}

/// `Interactability`. Ordered from the least to the most interactable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Interactability {
    /// When the field is invisible.
    #[default]
    Unlikely = 0,
    /// When the field is visible/focusable.
    Possible = 1,
    /// When the user actually typed into the field before.
    Certain = 2,
}

/// `UsernameDetectionMethod`. The values are recorded in a histogram.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UsernameDetectionMethod {
    #[default]
    NoUsernameDetected = 0,
    BaseHeuristic = 1,
    HtmlBasedClassifier = 2,
    AutocompleteAttribute = 3,
    ServerSidePrediction = 4,
    ModelPrediction = 5,
}

/// `UsernameDetectionMethod::kMaxValue`.
pub const USERNAME_DETECTION_METHOD_MAX_VALUE: UsernameDetectionMethod =
    UsernameDetectionMethod::ModelPrediction;

/// `ProcessedField`: a field of the form with the information that the
/// parser derives from it.
#[derive(Clone, Debug)]
pub struct ProcessedField<'a> {
    /// The wrapped field.
    pub field: &'a FormFieldData,

    /// The flag derived from `field.autocomplete_attribute`.
    pub autocomplete_flag: AutocompleteFlag,

    /// True if `field.form_control_type` is a password input. This is also true
    /// for fields that have been password fields at some point.
    pub is_password: bool,

    /// True if the field is predicted to be a password.
    pub is_predicted_as_password: bool,

    /// True if the server predicts that this field is a non-credential field
    /// (either credit card related field or `NOT_PASSWORD`, `NOT_USERNAME`
    /// override).
    pub server_hints_non_credential_field: bool,

    /// True if the field accepts WebAuthn credentials.
    pub accepts_webauthn_credentials: bool,

    pub interactability: Interactability,
}

/// `FormParsingResult`.
#[derive(Debug, Default)]
pub struct FormParsingResult {
    /// Holistic representation of the password form.
    pub password_form: Option<Box<PasswordForm>>,

    /// How the username in the password form was found.
    pub username_detection_method: UsernameDetectionMethod,

    /// True iff the new password field was found with server hints or
    /// autocomplete attributes.
    pub is_new_password_reliable: bool,

    /// Fields that should have no Password Manager filling suggestions.
    pub suggestion_banned_fields: Vec<FieldRendererId>,

    /// Fields that have a signal that password generation should be allowed.
    pub manual_generation_enabled_fields: Vec<FieldRendererId>,
}

impl FormParsingResult {
    /// `FormParsingResult(password_form, username_detection_method, ...)`.
    pub fn new(
        password_form: Option<Box<PasswordForm>>,
        username_detection_method: UsernameDetectionMethod,
        is_new_password_reliable: bool,
        suggestion_banned_fields: Vec<FieldRendererId>,
        manual_generation_enabled_fields: Vec<FieldRendererId>,
    ) -> Self {
        Self {
            password_form,
            username_detection_method,
            is_new_password_reliable,
            suggestion_banned_fields,
            manual_generation_enabled_fields,
        }
    }
}

/// `FormDataParser::Mode`: whether the result is for filling forms or for saving
/// captured credentials. This influences whether empty fields are ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Filling,
    Saving,
}

/// `FormDataParser::ReadonlyPasswordFields`. The values are recorded in a
/// histogram.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadonlyPasswordFields {
    /// Local heuristics were not used for the parsing.
    #[default]
    NoHeuristics = 0,
    /// No password fields with "readonly" ignored but some password fields
    /// present.
    NoneIgnored = 2,
    /// At least one password with "readonly" was ignored and at least one other
    /// password field was not ignored.
    SomeIgnored = 3,
    /// At least one password with "readonly" was ignored and every password
    /// field was ignored because of being readonly.
    AllIgnored = 4,
}

/// `SignificantFields`: the fields that the parser found so far.
#[derive(Clone, Debug, Default)]
struct SignificantFields<'a> {
    username: Option<&'a FormFieldData>,
    password: Option<&'a FormFieldData>,
    new_password: Option<&'a FormFieldData>,
    confirmation_password: Option<&'a FormFieldData>,
    /// Fields that have a signal that password generation should be allowed.
    manual_generation_enabled_fields: Vec<FieldRendererId>,
    /// True if the information about fields could only be derived after relaxing
    /// some constraints.
    is_fallback: bool,
    /// True if the current form has only username, but no passwords.
    is_single_username: bool,
    /// True if the current form accepts webauthn credentials from an active
    /// webauthn request.
    accepts_webauthn_credentials: bool,
    /// The method used to detect the username field.
    username_detection_method: UsernameDetectionMethod,
}

/// Compares two optional field references by identity, as the C++ compares
/// pointers. Two empty values are not equal here.
fn same_field(a: Option<&FormFieldData>, b: Option<&FormFieldData>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => std::ptr::eq(a, b),
        _ => false,
    }
}

impl<'a> SignificantFields<'a> {
    /// `RecordMethodIfUsernameFound()`. Sets the method if no method has been
    /// recorded yet and a username field is present.
    fn record_method_if_username_found(&mut self, new_method: UsernameDetectionMethod) {
        if self.username_detection_method == UsernameDetectionMethod::NoUsernameDetected
            && self.username.is_some()
        {
            self.username_detection_method = new_method;
        }
    }

    /// `HasPasswords()`: true if some password field is present.
    fn has_passwords(&self) -> bool {
        debug_assert!(
            self.confirmation_password.is_none() || self.new_password.is_some(),
            "There is no password to confirm if there is no new password field."
        );
        self.password.is_some() || self.new_password.is_some()
    }

    /// `MissesConfirmationPassword()`.
    fn misses_confirmation_password(&self) -> bool {
        self.new_password.is_some() && self.confirmation_password.is_none()
    }

    /// `ClearAllPasswordFields()`.
    fn clear_all_password_fields(&mut self) {
        self.password = None;
        self.new_password = None;
        self.confirmation_password = None;
    }

    /// `LocateSpecificPasswords()`. Detects the password fields from `passwords`.
    fn locate_specific_passwords(&mut self, passwords: &[&'a FormFieldData]) {
        debug_assert!(self.password.is_none());
        debug_assert!(self.new_password.is_none());
        debug_assert!(self.confirmation_password.is_none());

        match passwords {
            [first] => {
                self.password = Some(first);
            }
            [first, second] => {
                if !first.value().is_empty() && first.value() == second.value() {
                    // Two identical non-empty passwords: assume we are seeing a new
                    // password with a confirmation. This can be either a sign-up
                    // form or a password change form that does not ask for the old
                    // password.
                    self.new_password = Some(first);
                    self.confirmation_password = Some(second);
                } else {
                    // Assume first is old password, second is new (no choice but to
                    // guess). If the passwords are both empty, Chrome errs on the
                    // side of filling and classifies them as old & new to allow
                    // filling of change password forms.
                    self.password = Some(first);
                    self.new_password = Some(second);
                }
            }
            [first, second, third, ..] => {
                // If there are more than 3 passwords it is not very clear what this
                // form it is. Consider only the first 3 passwords in such case as a
                // best-effort solution.
                if !first.value().is_empty()
                    && first.value() == second.value()
                    && first.value() == third.value()
                {
                    // All passwords are the same. Assume that the first field is the
                    // current password.
                    self.password = Some(first);
                } else if second.value() == third.value() {
                    // New password is the duplicated one, and comes second; or empty
                    // form with at least 3 password fields.
                    self.password = Some(first);
                    self.new_password = Some(second);
                    self.confirmation_password = Some(third);
                } else if first.value() == second.value() {
                    // It is strange that the new password comes first, but trust
                    // more which fields are duplicated than the ordering of fields.
                    // Assume that any password fields after the new password
                    // contain sensitive information that isn't actually a password.
                    self.new_password = Some(first);
                    self.confirmation_password = Some(second);
                } else {
                    // Three different passwords, or first and last match with middle
                    // different. Save the first password.
                    self.password = Some(first);
                }
            }
            [] => {}
        }
    }

    /// `HasConflicts()`: true if the same field has been assigned to more than
    /// one of the credential roles.
    fn has_conflicts(&self) -> bool {
        let roles = [
            self.username,
            self.password,
            self.new_password,
            self.confirmation_password,
        ];
        let mut seen: Vec<*const FormFieldData> = Vec::new();
        for role in roles.into_iter().flatten() {
            let ptr: *const FormFieldData = role;
            if seen.contains(&ptr) {
                return true;
            }
            seen.push(ptr);
        }
        false
    }

    /// `ResetIfConflict()`. Resets the state to empty and returns true if a field
    /// has more than one role.
    fn reset_if_conflict(&mut self) -> bool {
        if self.has_conflicts() {
            *self = SignificantFields::default();
            return true;
        }
        false
    }

    /// `Sanitize()`. Resolves credential role conflicts on the same field by
    /// priority rules based on the input controls.
    fn sanitize(&mut self) {
        if self.confirmation_password.is_some()
            && (same_field(self.confirmation_password, self.new_password)
                || same_field(self.confirmation_password, self.password))
        {
            self.confirmation_password = None;
        }

        if self.password.is_some() && same_field(self.password, self.new_password) {
            if self.confirmation_password.is_some() {
                self.password = None;
            } else {
                self.new_password = None;
            }
        }

        let Some(username) = self.username else {
            return;
        };
        if username.form_control_type() == FormControlType::kInputPassword
            && (same_field(self.username, self.password)
                || same_field(self.username, self.new_password)
                || same_field(self.username, self.confirmation_password))
        {
            self.username = None;
        } else if same_field(self.username, self.password) {
            self.password = None;
        } else if same_field(self.username, self.new_password) {
            self.new_password = None;
        } else if same_field(self.username, self.confirmation_password) {
            self.confirmation_password = None;
        }
    }

    /// `HasField()`: true if the field was parsed as one of the significant
    /// fields.
    fn has_field(&self, field: &FormFieldData) -> bool {
        is_field_in_significant_fields(self, field)
    }
}

impl fmt::Display for SignificantFields<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SignificantFields(")?;
        if let Some(username) = self.username {
            write!(f, "username={}", String::from_utf16_lossy(username.name()))?;
        }
        if let Some(password) = self.password {
            write!(f, " password={}", String::from_utf16_lossy(password.name()))?;
        }
        if let Some(new_password) = self.new_password {
            write!(
                f,
                " new_password={}",
                String::from_utf16_lossy(new_password.name())
            )?;
        }
        if let Some(confirmation) = self.confirmation_password {
            write!(
                f,
                " confirmation_password={}",
                String::from_utf16_lossy(confirmation.name())
            )?;
        }
        write!(f, ")")
    }
}

/// `IsFieldInSignificantFields()`.
fn is_field_in_significant_fields(
    significant_fields: &SignificantFields<'_>,
    field: &FormFieldData,
) -> bool {
    same_field(significant_fields.username, Some(field))
        || same_field(significant_fields.password, Some(field))
        || same_field(significant_fields.new_password, Some(field))
        || same_field(significant_fields.confirmation_password, Some(field))
}

/// `AutocompleteParsing`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct AutocompleteParsing {
    flag: AutocompleteFlag,
    accepts_webauthn_credentials: bool,
}

/// `kWhitespaceASCII`.
fn is_ascii_whitespace_byte(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// `ParseAutocomplete()`: the flag of an autocomplete attribute.
fn parse_autocomplete(attribute: &[u8]) -> AutocompleteParsing {
    let mut result = AutocompleteParsing::default();
    let mut tokens: Vec<&[u8]> = attribute
        .split(|&byte| is_ascii_whitespace_byte(byte))
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return result;
    }

    if tokens.last().is_some_and(|token| {
        token.eq_ignore_ascii_case(constants::AUTOCOMPLETE_WEB_AUTHN.as_bytes())
    }) {
        result.accepts_webauthn_credentials = true;
        tokens.pop();
    }

    let Some(field_type) = tokens.last() else {
        return result;
    };
    let eq = |name: &str| field_type.eq_ignore_ascii_case(name.as_bytes());
    if eq(constants::AUTOCOMPLETE_USERNAME) {
        result.flag = AutocompleteFlag::Username;
    } else if eq(constants::AUTOCOMPLETE_CURRENT_PASSWORD) {
        result.flag = AutocompleteFlag::CurrentPassword;
    } else if eq(constants::AUTOCOMPLETE_NEW_PASSWORD) {
        result.flag = AutocompleteFlag::NewPassword;
    } else if eq(constants::AUTOCOMPLETE_ONE_TIME_PASSWORD) {
        result.flag = AutocompleteFlag::OneTimeCode;
    } else if field_type.starts_with(constants::AUTOCOMPLETE_CREDIT_CARD_PREFIX.as_bytes()) {
        result.flag = AutocompleteFlag::CreditCardField;
    }
    result
}

/// `StringMatchesCVC()`.
fn string_matches_cvc(engine: &dyn RegexEngine, s: &[u16]) -> bool {
    matches_regex_static!(
        engine,
        s,
        components_autofill_s1::autofill_regex_constants::CARD_CVC_RE,
        None
    )
}

/// `StringMatchesSSN()`.
fn string_matches_ssn(engine: &dyn RegexEngine, s: &[u16]) -> bool {
    matches_regex_static!(engine, s, constants::SOCIAL_SECURITY_RE, None)
}

/// `StringMatchesOTP()`.
fn string_matches_otp(engine: &dyn RegexEngine, s: &[u16]) -> bool {
    matches_regex_static!(engine, s, constants::ONE_TIME_PWD_RE, None)
}

/// `StringMatchesPassword()`.
pub(crate) fn string_matches_password(engine: &dyn RegexEngine, s: &[u16]) -> bool {
    matches_regex_static!(engine, s, constants::PASSWORD_RE, None)
}

/// `StringMatchesHiddenValue()`.
fn string_matches_hidden_value(engine: &dyn RegexEngine, s: &[u16]) -> bool {
    matches_regex_static!(engine, s, constants::HIDDEN_VALUE_RE, None)
}

/// `IsCreditCardField()`.
fn is_credit_card_field(engine: &dyn RegexEngine, field: &ProcessedField<'_>) -> bool {
    field.autocomplete_flag == AutocompleteFlag::CreditCardField
        || string_matches_cvc(engine, field.field.name_attribute())
        || string_matches_cvc(engine, field.field.id_attribute())
}

/// `IsNotPasswordField()`. Sets `otp_field_detected_with_regex` when an OTP field
/// is found by the regular expression, if it is given.
fn is_not_password_field(
    engine: &dyn RegexEngine,
    field: &ProcessedField<'_>,
    otp_field_detected_with_regex: Option<&mut bool>,
) -> bool {
    if is_credit_card_field(engine, field)
        || field.autocomplete_flag == AutocompleteFlag::OneTimeCode
        || string_matches_ssn(engine, field.field.name_attribute())
        || string_matches_ssn(engine, field.field.id_attribute())
    {
        return true;
    }
    let is_otp_field = string_matches_otp(engine, field.field.name_attribute())
        || string_matches_otp(engine, field.field.id_attribute());
    if let Some(detected) = otp_field_detected_with_regex {
        *detected |= is_otp_field;
    }
    is_otp_field
}

/// `MatchesInteractability()`.
fn matches_interactability(
    processed_field: &ProcessedField<'_>,
    interactability_bar: Interactability,
) -> bool {
    processed_field.interactability >= interactability_bar
        || (interactability_bar == Interactability::Certain
            && (processed_field.field.properties_mask() & field_properties_flags::AUTOFILLED) != 0)
}

/// `DoesStringContainOnlyDigits()`.
fn does_string_contain_only_digits(s: &[u16]) -> bool {
    s.iter()
        .all(|&c| (u16::from(b'0')..=u16::from(b'9')).contains(&c))
}

/// `IsProbablyNotUsername()`.
fn is_probably_not_username(s: &[u16]) -> bool {
    s.is_empty() || (s.len() < 3 && does_string_contain_only_digits(s))
}

/// `GetFieldValue()`: the user input if there is one, else the value.
fn get_field_value(field: &FormFieldData) -> &[u16] {
    if field.user_input().is_empty() {
        field.value()
    } else {
        field.user_input()
    }
}

/// `CanBeConsideredAsSingleUsernameField()`.
fn can_be_considered_as_single_username_field(field: Option<&FormFieldData>) -> bool {
    field.is_some_and(|field| {
        can_field_be_considered_as_single_username(
            field.name_attribute(),
            field.id_attribute(),
            field.label(),
            Some(field.form_control_type()),
        )
    })
}

/// `DoesPredictionCorrespondToField()`.
fn does_prediction_correspond_to_field(
    field: &FormFieldData,
    prediction: &components_password_manager_s5::form_parsing::password_field_prediction::PasswordFieldPrediction,
) -> bool {
    field.renderer_id() == prediction.renderer_id
}

/// `FindField()`: the index of the processed field that `prediction` is about.
fn find_field(
    processed_fields: &[ProcessedField<'_>],
    prediction: &components_password_manager_s5::form_parsing::password_field_prediction::PasswordFieldPrediction,
) -> Option<usize> {
    processed_fields.iter().position(|processed_field| {
        does_prediction_correspond_to_field(processed_field.field, prediction)
    })
}

/// `FindConfirmationPasswordField()`. Finds a field that follows `new_password`
/// with matching interactability and value.
fn find_confirmation_password_field<'a>(
    processed_fields: &[ProcessedField<'a>],
    new_password: &FormFieldData,
) -> Option<&'a FormFieldData> {
    let new_password_index = processed_fields
        .iter()
        .position(|processed_field| std::ptr::eq(processed_field.field, new_password))?;
    let new_password_field = &processed_fields[new_password_index];

    processed_fields
        .iter()
        .skip(new_password_index + 1)
        .find(|field| {
            matches_interactability(field, new_password_field.interactability)
                && get_field_value(new_password_field.field) == get_field_value(field.field)
        })
        .map(|field| field.field)
}

/// `HasPasswordFieldsWithUserInput()`.
fn has_password_fields_with_user_input(processed_fields: &[ProcessedField<'_>]) -> bool {
    processed_fields
        .iter()
        .any(|field| field.is_password && !field.field.user_input().is_empty())
}

/// `ParseUsingServerPredictions()`.
fn parse_using_server_predictions<'a>(
    processed_fields: &mut [ProcessedField<'a>],
    predictions: &FormPredictions,
    mode: Mode,
    result: &mut SignificantFields<'a>,
) {
    // Following the design from https://goo.gl/Mc2KRe, this code will attempt to
    // understand the special case when there are two usernames hinted by the
    // server. They are considered the sign-in and sign-up usernames, in the order
    // in which the (only) current password and the first new-password come.
    let mut prevent_handling_two_usernames = false; // the abort switch
                                                    // Whether the first username is for sign-in.
    let mut sign_in_username_first = true;
    // First username is stored in `result.username`.
    let mut second_username: Option<&'a FormFieldData> = None;

    for prediction in &predictions.fields {
        let Some(index) = find_field(processed_fields, prediction) else {
            continue;
        };
        let processed_field = &mut processed_fields[index];
        let field_type = derive_from_field_type(prediction.field_type);

        match field_type {
            CredentialFieldType::Username => {
                if result.username.is_none() {
                    result.username = Some(processed_field.field);
                } else if second_username.is_none() {
                    second_username = Some(processed_field.field);
                } else {
                    prevent_handling_two_usernames = true;
                }
            }
            CredentialFieldType::SingleUsername => {
                if can_be_considered_as_single_username_field(Some(processed_field.field)) {
                    result.username = Some(processed_field.field);
                    result.is_single_username = true;
                }
            }
            CredentialFieldType::CurrentPassword => {
                if result.password.is_some() {
                    prevent_handling_two_usernames = true;
                } else {
                    if !processed_field.is_password {
                        continue;
                    }
                    result.password = Some(processed_field.field);
                }
            }
            CredentialFieldType::NewPassword => {
                // If any (and thus the first) new password comes before the current
                // password, the first username is understood as sign-up, not sign-in.
                if result.password.is_none() {
                    sign_in_username_first = false;
                }

                // If multiple hints for new-password fields are given, the first one
                // is marked as new-password. See https://crbug.com/902700.
                if result.new_password.is_none() {
                    if processed_field.is_password || prediction.is_override {
                        // Overrides ignore field type since the overrides are curated
                        // by developers.
                        result.new_password = Some(processed_field.field);
                        processed_field.is_predicted_as_password = true;
                    } else {
                        // Don't show automatic password generation suggestion, but
                        // allow the manual generation.
                        result
                            .manual_generation_enabled_fields
                            .push(processed_field.field.renderer_id());
                    }
                }
            }
            CredentialFieldType::ConfirmationPassword => {
                if processed_field.is_password || prediction.is_override {
                    result.confirmation_password = Some(processed_field.field);
                    processed_field.is_predicted_as_password = true;
                }
            }
            CredentialFieldType::NonCredential => {
                // Fields with non credential fields predictions do not participate
                // in filling/saving.
                processed_field.server_hints_non_credential_field = true;
            }
            CredentialFieldType::None => {}
        }
    }

    if result.is_single_username {
        if mode == Mode::Saving && has_password_fields_with_user_input(processed_fields) {
            // Saving is no-op for single username forms. Therefore, in saving mode in
            // case of doubt (where the form contains password fields with user
            // input), ignore the SINGLE_USERNAME prediction to allow saving the
            // password value.
            result.username = None;
            result.is_single_username = false;
        } else {
            result.clear_all_password_fields();
            return;
        }
    }

    if result.new_password.is_none() || result.password.is_none() {
        prevent_handling_two_usernames = true;
    }

    if !prevent_handling_two_usernames {
        if let Some(second_username) = second_username {
            // Now that there are two usernames, `sign_in_username_first` determines
            // which is sign-in and which sign-up.
            let (sign_in, sign_up) = if sign_in_username_first {
                (result.username, Some(second_username))
            } else {
                (Some(second_username), result.username)
            };
            // For filling, the sign-in username is relevant. For saving, the sign-up
            // username is relevant: if both have values, then the sign-up one was not
            // filled and hence was typed by the user.
            result.username = if mode == Mode::Saving {
                sign_up
            } else {
                sign_in
            };
        }
    }

    // If the server suggests there is a confirmation field but no new password,
    // something went wrong. Sanitize the result.
    if result.confirmation_password.is_some() && result.new_password.is_none() {
        result.confirmation_password = None;
    }
}

/// `ParseUsingAutocomplete()`.
fn parse_using_autocomplete<'a>(
    processed_fields: &[ProcessedField<'a>],
    mode: Mode,
    result: &mut SignificantFields<'a>,
) {
    let new_password_found_by_server = result.new_password.is_some();
    let mut new_password_found_by_autocomplete = false;
    let mut should_ignore_new_password_autocomplete = false;
    let mut field_marked_as_username: Option<&'a FormFieldData> = None;
    let mut username_fields_found = 0;
    for processed_field in processed_fields {
        if is_field_in_significant_fields(result, processed_field.field) {
            // Skip this field because it was already chosen in previous steps.
            continue;
        }
        match processed_field.autocomplete_flag {
            AutocompleteFlag::Username => {
                if processed_field.is_password || result.username.is_some() {
                    continue;
                }
                username_fields_found += 1;
                field_marked_as_username = Some(processed_field.field);
            }
            AutocompleteFlag::CurrentPassword => {
                if !processed_field.is_password || result.password.is_some() {
                    continue;
                }
                result.password = Some(processed_field.field);
            }
            AutocompleteFlag::NewPassword => {
                if !processed_field.is_password
                    || new_password_found_by_server
                    || should_ignore_new_password_autocomplete
                {
                    continue;
                }
                // The first field with autocomplete=new-password is considered to be
                // new_password and the second is confirmation_password.
                if result.new_password.is_none() {
                    result.new_password = Some(processed_field.field);
                    new_password_found_by_autocomplete = true;
                } else if result.confirmation_password.is_none() {
                    // Ignore kNewPassword autocomplete feature if fields that have it
                    // have different values in saving mode.
                    if mode == Mode::Saving
                        && new_password_found_by_autocomplete
                        && result.new_password.is_some_and(|new_password| {
                            get_field_value(new_password) != get_field_value(processed_field.field)
                        })
                    {
                        should_ignore_new_password_autocomplete = true;
                        result.new_password = None;
                        continue;
                    }
                    result.confirmation_password = Some(processed_field.field);
                }
            }
            AutocompleteFlag::OneTimeCode
            | AutocompleteFlag::CreditCardField
            | AutocompleteFlag::None => {}
        }
    }
    if result.username.is_none() && username_fields_found == 1 {
        result.username = field_marked_as_username;
    }
}

/// `IsLikelyPassword()`. Counts the readonly fields that are ignored in
/// `ignored_readonly`.
fn is_likely_password(
    engine: &dyn RegexEngine,
    field: &ProcessedField<'_>,
    ignored_readonly: &mut usize,
) -> bool {
    // Readonly fields can be an indication that filling is useless (e.g., the page
    // might use a virtual keyboard). However, if the field was readonly only
    // temporarily, that makes it still interesting for saving. The fact that a user
    // typed or Chrome filled into that field in the past is an indicator that the
    // readonly was only temporary.
    if field.field.is_readonly()
        && (field.field.properties_mask()
            & (field_properties_flags::USER_TYPED | field_properties_flags::AUTOFILLED))
            == 0
    {
        *ignored_readonly += 1;
        return false;
    }
    !is_not_password_field(engine, field, None)
}

/// `GetRelevantPasswords()`. Returns the password fields that the parser should
/// consider. Sets `readonly_status` and `is_fallback`.
fn get_relevant_passwords<'a>(
    engine: &dyn RegexEngine,
    processed_fields: &[ProcessedField<'a>],
    mode: Mode,
    best_interactability: Interactability,
    readonly_status: &mut ReadonlyPasswordFields,
    is_fallback: &mut bool,
    username: Option<&FormFieldData>,
) -> Vec<&'a FormFieldData> {
    // Step 0: filter out all input fields which type is not password.
    let mut passwords: Vec<&ProcessedField<'a>> = processed_fields
        .iter()
        .filter(|field| field.is_password)
        .collect();

    if passwords.is_empty() {
        return Vec::new();
    }

    // These two counters are used to determine the ReadonlyPasswordFields value
    // corresponding to this form.
    let all_passwords_seen = passwords.len();
    let mut ignored_readonly = 0;

    // Step 2: apply filter criterion (2).
    passwords.retain(|field| matches_interactability(field, best_interactability));

    if mode == Mode::Saving {
        // Step 3: apply filter criterion (3).
        passwords.retain(|field| !get_field_value(field.field).is_empty());
    }

    // Step 4: apply filter criterion (4). Keep the current content of `passwords`
    // though, in case it is needed for fallback.
    let mut filtered: Vec<&ProcessedField<'a>> = passwords
        .iter()
        .copied()
        .filter(|field| is_likely_password(engine, field, &mut ignored_readonly))
        .collect();

    // Step 5: remove the field parsed as username, if needed.
    if let Some(username) = username {
        if username.is_password_input_element() {
            filtered.retain(|field| field.field.renderer_id() != username.renderer_id());
        }
    }

    // Compute the readonly statistic for metrics.
    *readonly_status = if ignored_readonly == 0 {
        ReadonlyPasswordFields::NoneIgnored
    } else if ignored_readonly < all_passwords_seen {
        ReadonlyPasswordFields::SomeIgnored
    } else {
        ReadonlyPasswordFields::AllIgnored
    };

    // Ensure that `filtered` contains what needs to be returned...
    if filtered.is_empty() {
        filtered = passwords;
        *is_fallback = true;
    }

    // ...and strip ProcessedFields down to FormFieldData.
    filtered.iter().map(|field| field.field).collect()
}

/// `FindUsernameFieldBaseHeuristics()`. Searches the fields before
/// `first_relevant_password` for a username.
// The parameters mirror the C++ signature.
#[allow(clippy::too_many_arguments)]
fn find_username_field_base_heuristics<'a>(
    engine: &dyn RegexEngine,
    text: &dyn TextServices,
    processed_fields: &[ProcessedField<'a>],
    first_relevant_password: usize,
    stored_usernames: &BTreeSet<Vec<u16>>,
    mode: Mode,
    best_interactability: Interactability,
    is_fallback: bool,
) -> Option<&'a FormFieldData> {
    // For saving filter out empty fields and fields with values which are not
    // username.
    let is_saving = mode == Mode::Saving;

    // Search through the text input fields preceding `first_relevant_password` and
    // find the closest one focusable and the closest one in general.
    let mut focusable_username: Option<&'a FormFieldData> = None;
    let mut username: Option<&'a FormFieldData> = None;

    // Do reverse search to find the closest candidates preceding the password.
    for processed in processed_fields[..first_relevant_password].iter().rev() {
        if processed.is_password || processed.is_predicted_as_password {
            continue;
        }
        if !matches_interactability(processed, best_interactability) {
            continue;
        }
        if is_saving && is_probably_not_username(get_field_value(processed.field)) {
            continue;
        }
        if !is_fallback && is_not_password_field(engine, processed, None) {
            continue;
        }
        if username.is_none() {
            username = Some(processed.field);
        }
        if focusable_username.is_none() && processed.field.is_focusable() {
            focusable_username = Some(processed.field);
        }
        let lowered = text.to_lower(processed.field.value());
        if stored_usernames.contains(&lowered) {
            return Some(processed.field);
        }
    }

    focusable_username.or(username)
}

/// `ExtractUniqueId()`.
fn extract_unique_id(field: Option<&FormFieldData>) -> FieldRendererId {
    field.map(|field| field.renderer_id()).unwrap_or_default()
}

/// `ParseUsingBaseHeuristics()`. Fills the gaps of `found_fields` with local
/// heuristics.
///
/// # Panics
///
/// Panics if no password field is found in `processed_fields` that could start
/// the search for the username (`CHECK`).
#[allow(clippy::too_many_arguments)]
fn parse_using_base_heuristics<'a>(
    engine: &dyn RegexEngine,
    text: &dyn TextServices,
    processed_fields: &[ProcessedField<'a>],
    stored_usernames: &BTreeSet<Vec<u16>>,
    mode: Mode,
    found_fields: &mut SignificantFields<'a>,
    username_max: &mut Interactability,
    readonly_status: &mut ReadonlyPasswordFields,
    histograms: &Histograms,
) {
    // If there is both the username and the minimal set of fields to build a
    // PasswordForm, return early -- no more work to do.
    if found_fields.has_passwords() && found_fields.username.is_some() {
        return;
    }

    // Will point to the password included in `found_field` which is first in the
    // order of fields in `processed_fields`.
    let first_relevant_password: Option<usize>;

    if !found_fields.has_passwords() {
        // What is the best interactability among passwords?
        let mut password_max = Interactability::Unlikely;
        let mut otp_field_detected_with_regex = false;
        for processed_field in processed_fields {
            if processed_field.is_password
                && !is_not_password_field(
                    engine,
                    processed_field,
                    Some(&mut otp_field_detected_with_regex),
                )
            {
                password_max = password_max.max(processed_field.interactability);
            }
        }
        histograms.record(
            "PasswordManager.ParserDetectedOtpFieldWithRegex",
            i64::from(otp_field_detected_with_regex),
        );

        // Try to find password elements (current, new, confirmation) among those
        // with best interactability.
        let passwords = get_relevant_passwords(
            engine,
            processed_fields,
            mode,
            password_max,
            readonly_status,
            &mut found_fields.is_fallback,
            found_fields.username,
        );
        let Some(&first_password) = passwords.first() else {
            return;
        };
        found_fields.locate_specific_passwords(&passwords);
        if !found_fields.has_passwords() {
            return;
        }
        first_relevant_password = processed_fields
            .iter()
            .position(|processed| std::ptr::eq(processed.field, first_password));
    } else {
        let password_ids = [
            extract_unique_id(found_fields.password),
            extract_unique_id(found_fields.new_password),
            extract_unique_id(found_fields.confirmation_password),
        ];
        first_relevant_password = processed_fields.iter().position(|processed| {
            (processed.is_password || processed.is_predicted_as_password)
                && password_ids.contains(&processed.field.renderer_id())
        });
    }
    let Some(first_relevant_password) = first_relevant_password else {
        panic!("CHECK failed: no password field starts the search for the username");
    };

    if found_fields.username.is_some() {
        return;
    }

    // What is the best interactability among text fields preceding the passwords?
    *username_max = Interactability::Unlikely;
    for processed in &processed_fields[..first_relevant_password] {
        if !processed.is_password && !is_not_password_field(engine, processed, None) {
            *username_max = (*username_max).max(processed.interactability);
        }
    }

    found_fields.username = find_username_field_base_heuristics(
        engine,
        text,
        processed_fields,
        first_relevant_password,
        stored_usernames,
        mode,
        *username_max,
        found_fields.is_fallback,
    );
}

/// `ParseUsingModelPredictions()`. Returns true if the predictions cover all
/// the fields and parsing is complete.
#[allow(clippy::too_many_arguments)]
fn parse_using_model_predictions<'a>(
    processed_fields: &mut [ProcessedField<'a>],
    predictions: &BTreeMap<FieldRendererId, FieldType>,
    mode: Mode,
    ukm_source_id: Option<SourceId>,
    histograms: &Histograms,
    result: &mut SignificantFields<'a>,
) -> bool {
    // Verify that predictions are available for all fields.
    let mut predictions_complete = true;

    let mut password_field_is_masked: Option<bool> = None;
    let mut unrelated_fields_contain_masked_fields: Option<bool> = None;

    for field in processed_fields.iter_mut() {
        let Some(&prediction) = predictions.get(&field.field.renderer_id()) else {
            predictions_complete = false;
            continue;
        };

        match prediction {
            FieldType::USERNAME => {
                result.username = Some(field.field);
            }
            FieldType::PASSWORD => {
                password_field_is_masked = Some(field.is_password);
                if field.is_password {
                    result.password = Some(field.field);
                }
            }
            FieldType::ACCOUNT_CREATION_PASSWORD => {
                result.new_password = Some(field.field);
                // Enable automatic and manual password generation.
                field.is_predicted_as_password = true;
                result
                    .manual_generation_enabled_fields
                    .push(field.field.renderer_id());
            }
            FieldType::CONFIRMATION_PASSWORD => {
                result.confirmation_password = Some(field.field);
                field.is_predicted_as_password = true;
            }
            FieldType::ONE_TIME_CODE => {}
            FieldType::UNKNOWN_TYPE => {
                if field.accepts_webauthn_credentials {
                    // Allow fallback parsing mechanisms to kick in to ensure webauthn
                    // fields are not ignored.
                    predictions_complete = false;
                }
                unrelated_fields_contain_masked_fields = Some(
                    unrelated_fields_contain_masked_fields.unwrap_or(false) || field.is_password,
                );
                // The field is unrelated to passwords, do not update the parsing
                // result.
            }
            FieldType::NO_SERVER_DATA => {
                predictions_complete = false;
            }
            _ => {
                // NOTREACHED(): an unexpected field type in the model predictions.
                unreachable!("Unexpected field type in password manager model predictions.");
            }
        }
    }

    // If the model suggested there is a confirmation field but no new password
    // field, something went wrong. Clear all received password predictions and
    // consider parsing incomplete.
    if result.confirmation_password.is_some() && result.new_password.is_none() {
        result.clear_all_password_fields();
        predictions_complete = false;
    }

    if predictions_complete && result.username.is_some() && !result.has_passwords() {
        result.is_single_username = true;
    }

    if predictions_complete && mode == Mode::Filling {
        if let Some(masked) = password_field_is_masked {
            histograms.record(
                "PasswordManager.Parsing.PasswordField.IsMasked",
                i64::from(masked),
            );
        }

        if let Some(source_id) = ukm_source_id {
            if password_field_is_masked.is_some()
                || unrelated_fields_contain_masked_fields.is_some()
            {
                let mut builder = UkmEntryBuilder::new(source_id, "PasswordManager.Parsing");
                if let Some(masked) = password_field_is_masked {
                    builder.set_metric("PasswordField.IsMasked", i64::from(masked));
                }
                if let Some(any_masked) = unrelated_fields_contain_masked_fields {
                    builder.set_metric("UnrelatedFields.AnyFieldIsMasked", i64::from(any_masked));
                }
                let recorder = ukm_recorder::get();
                builder.record(recorder.as_deref());
            }
        }
    }

    predictions_complete
}

/// `SetFields()`. Copies the names and values of the significant fields into
/// `password_form`.
fn set_fields(significant_fields: &SignificantFields<'_>, password_form: &mut PasswordForm) {
    if let Some(username) = significant_fields.username {
        password_form.username_element = username.name().to_vec();
        password_form.username_value = get_field_value(username).to_vec();
        password_form.username_element_renderer_id = username.renderer_id();
    }

    if let Some(password) = significant_fields.password {
        password_form.password_element = password.name().to_vec();
        password_form.password_value = PasswordString::new(get_field_value(password).to_vec());
        password_form.password_element_renderer_id = password.renderer_id();
    }

    if let Some(new_password) = significant_fields.new_password {
        password_form.new_password_element = new_password.name().to_vec();
        password_form.new_password_value =
            PasswordString::new(get_field_value(new_password).to_vec());
        password_form.new_password_element_renderer_id = new_password.renderer_id();
    }

    if let Some(confirmation) = significant_fields.confirmation_password {
        debug_assert!(
            significant_fields.new_password.is_some(),
            "Lone confirmation field (no new password field) {}",
            significant_fields
        );
        password_form.confirmation_password_element = confirmation.name().to_vec();
        password_form.confirmation_password_element_renderer_id = confirmation.renderer_id();
    }
}

/// `ProcessFields()`. Returns the processed fields, and the alternative
/// passwords and usernames, each value once.
fn process_fields<'a>(
    engine: &dyn RegexEngine,
    fields: &'a [FormFieldData],
    mode: Mode,
) -> (
    Vec<ProcessedField<'a>>,
    Vec<AlternativeElement>,
    Vec<AlternativeElement>,
) {
    let mut result = Vec::with_capacity(fields.len());
    let mut all_alternative_passwords = Vec::new();
    let mut all_alternative_usernames = Vec::new();

    // Each value is kept once in the alternatives. Only the field name of the first
    // occurrence is added.
    let mut seen_password_values: BTreeSet<&'a [u16]> = BTreeSet::new();
    // Similarly for usernames.
    let mut seen_username_values: BTreeSet<&'a [u16]> = BTreeSet::new();

    let consider_only_non_empty = mode == Mode::Saving;
    for field in fields {
        if !field.is_text_input_element() {
            continue;
        }

        let field_value = get_field_value(field);
        if consider_only_non_empty
            && (field_value.is_empty() || string_matches_hidden_value(engine, field_value))
        {
            continue;
        }

        let is_password = field.form_control_type() == FormControlType::kInputPassword;

        if !field_value.is_empty() {
            let seen_values = if is_password {
                &mut seen_password_values
            } else {
                &mut seen_username_values
            };
            let all_alternative_fields = if is_password {
                &mut all_alternative_passwords
            } else {
                &mut all_alternative_usernames
            };
            // Only the field name of the first occurrence is added.
            if seen_values.insert(field_value) {
                all_alternative_fields.push(AlternativeElement::new(
                    field_value.to_vec(),
                    field.renderer_id(),
                    field.name().to_vec(),
                ));
            }
        }

        let autocomplete_parsing = parse_autocomplete(field.autocomplete_attribute());

        let mut processed_field = ProcessedField {
            field,
            autocomplete_flag: autocomplete_parsing.flag,
            is_password,
            is_predicted_as_password: false,
            server_hints_non_credential_field: false,
            accepts_webauthn_credentials: autocomplete_parsing.accepts_webauthn_credentials,
            interactability: Interactability::Unlikely,
        };

        if field.properties_mask() & field_properties_flags::USER_TYPED != 0 {
            processed_field.interactability = Interactability::Certain;
        } else if field.is_focusable() {
            processed_field.interactability = Interactability::Possible;
        }

        result.push(processed_field);
    }

    (result, all_alternative_passwords, all_alternative_usernames)
}

/// `AssemblePasswordForm()`. Returns `None` if the form has no password fields,
/// no single username and no webauthn credentials.
fn assemble_password_form(
    form_data: &FormData,
    significant_fields: &SignificantFields<'_>,
    all_alternative_passwords: Vec<AlternativeElement>,
    all_alternative_usernames: Vec<AlternativeElement>,
) -> Option<Box<PasswordForm>> {
    if !significant_fields.has_passwords()
        && !significant_fields.is_single_username
        && !significant_fields.accepts_webauthn_credentials
    {
        return None;
    }

    // Create the PasswordForm and set data not related to specific fields.
    let mut result = PasswordForm {
        url: form_data.url().clone(),
        signon_realm: get_signon_realm(form_data.url()),
        action: form_data.action().clone(),
        form_data: form_data.clone(),
        all_alternative_passwords,
        all_alternative_usernames,
        scheme: Scheme::Html,
        blocked_by_user: false,
        r#type: PasswordFormKind::FormSubmission,
        only_for_fallback: significant_fields.is_fallback,
        submission_event: form_data.submission_event(),
        accepts_webauthn_credentials: significant_fields.accepts_webauthn_credentials,
        ..PasswordForm::default()
    };

    for field in form_data.fields() {
        if field.form_control_type() == FormControlType::kInputPassword
            && (field.properties_mask() & field_properties_flags::AUTOFILLED) != 0
        {
            result.form_has_autofilled_value = true;
        }
    }

    // Set data related to specific fields.
    set_fields(significant_fields, &mut result);
    Some(Box::new(result))
}

/// `FieldValueIsTooShortForSaving()`.
fn field_value_is_too_short_for_saving(field: Option<&FormFieldData>) -> bool {
    field.is_some_and(|field| get_field_value(field).len() <= 1)
}

/// `FieldMaxLengthAllowsPasswordGeneration()`.
fn field_max_length_allows_password_generation(field: &FormFieldData) -> bool {
    field.max_length() >= constants::MINIMUM_PASSWORD_LENGTH as u64
}

/// `ShouldContinueParsing()`.
fn should_continue_parsing(
    parsing_complete_with_model_predictions: bool,
    significant_fields: &SignificantFields<'_>,
) -> bool {
    // Model predictions provide field types for all fields in the form and are the
    // most reliable source of data. If the form was fully parsed with model
    // predictions, no further parsing is required to fill the gaps. Single username
    // forms consist of username only: if the username is found, no further action
    // is required.
    !parsing_complete_with_model_predictions && !significant_fields.is_single_username
}

/// `ExtractServerOverrides()`. Returns the overriding field type of each
/// overridden processed field, by index.
fn extract_server_overrides(
    predictions: &FormPredictions,
    processed_fields: &[ProcessedField<'_>],
) -> BTreeMap<usize, FieldType> {
    let mut overrides = BTreeMap::new();
    for prediction in &predictions.fields {
        if prediction.is_override {
            if let Some(index) = find_field(processed_fields, prediction) {
                overrides.insert(index, prediction.field_type);
            }
        }
    }
    overrides
}

/// `ApplyServerOverrides()`.
fn apply_server_overrides<'a>(
    overrides: &BTreeMap<usize, FieldType>,
    processed_fields: &mut [ProcessedField<'a>],
    result: &mut SignificantFields<'a>,
) {
    for (&index, &field_type) in overrides {
        let new_field_type = derive_from_field_type(field_type);
        let field_ref = processed_fields[index].field;
        // Remove the field from the existing parsing results.
        if same_field(result.username, Some(field_ref)) {
            if matches!(
                new_field_type,
                CredentialFieldType::Username | CredentialFieldType::SingleUsername
            ) {
                continue;
            }
            result.username = None;
        } else if same_field(result.password, Some(field_ref)) {
            if new_field_type == CredentialFieldType::CurrentPassword {
                continue;
            }
            result.password = None;
        } else if same_field(result.new_password, Some(field_ref)) {
            if new_field_type == CredentialFieldType::NewPassword {
                continue;
            }
            result.new_password = None;
        } else if same_field(result.confirmation_password, Some(field_ref)) {
            if new_field_type == CredentialFieldType::ConfirmationPassword {
                continue;
            }
            result.confirmation_password = None;
        }
        // Clean up parsing artifacts.
        let processed_field = &mut processed_fields[index];
        processed_field.is_predicted_as_password = false;
        let renderer_id = field_ref.renderer_id();
        result
            .manual_generation_enabled_fields
            .retain(|&id| id != renderer_id);

        // Apply new types if needed.
        match new_field_type {
            CredentialFieldType::Username | CredentialFieldType::SingleUsername => {
                result.username = Some(field_ref);
            }
            CredentialFieldType::CurrentPassword => {
                if processed_field.is_password {
                    result.password = Some(field_ref);
                }
            }
            CredentialFieldType::NewPassword => {
                result.new_password = Some(field_ref);
                processed_field.is_predicted_as_password = true;
                result.manual_generation_enabled_fields.push(renderer_id);
            }
            CredentialFieldType::ConfirmationPassword => {
                result.confirmation_password = Some(field_ref);
                processed_field.is_predicted_as_password = true;
            }
            CredentialFieldType::NonCredential => {
                processed_field.server_hints_non_credential_field = true;
            }
            CredentialFieldType::None => {}
        }
    }

    result.is_single_username = result.username.is_some() && !result.has_passwords();
}

/// `FindUsernameInHtmlParserResult()`. Returns the first field of the username
/// predictions that has the interactability `username_max` or more.
pub fn find_username_in_html_parser_result<'a>(
    username_predictions: &[FieldRendererId],
    processed_fields: &[ProcessedField<'a>],
    username_max: Interactability,
) -> Option<&'a FormFieldData> {
    for predicted_id in username_predictions {
        if let Some(processed) = processed_fields.iter().find(|processed| {
            processed.field.renderer_id() == *predicted_id
                && matches_interactability(processed, username_max)
        }) {
            return Some(processed.field);
        }
    }
    None
}

/// `FormDataParser`: parses the fields of a form into a [`PasswordForm`].
pub struct FormDataParser {
    // Server predictions are an optional source of information about field types.
    server_predictions: Option<FormPredictions>,

    // Classification model predictions are an optional source of information about
    // field types.
    model_predictions: Option<BTreeMap<FieldRendererId, FieldType>>,

    // Records whether readonly password fields were seen during the last call to
    // Parse().
    readonly_status: ReadonlyPasswordFields,

    regex: Arc<dyn RegexEngine>,
    text: Arc<dyn TextServices>,
    histograms: Histograms,
}

impl FormDataParser {
    /// The parser gives up on parsing any FormData with more than this many fields.
    pub const MAX_PARSEABLE_FIELDS: usize = 10000;

    /// `FormDataParser()`.
    pub fn new(
        regex: Arc<dyn RegexEngine>,
        text: Arc<dyn TextServices>,
        histograms: Histograms,
    ) -> Self {
        Self {
            server_predictions: None,
            model_predictions: None,
            readonly_status: ReadonlyPasswordFields::NoHeuristics,
            regex,
            text,
            histograms,
        }
    }

    /// `set_server_predictions()`.
    pub fn set_server_predictions(&mut self, predictions: FormPredictions) {
        self.server_predictions = Some(predictions);
    }

    /// `reset_server_predictions()`.
    pub fn reset_server_predictions(&mut self) {
        self.server_predictions = None;
    }

    /// `server_predictions()`.
    pub fn server_predictions(&self) -> Option<&FormPredictions> {
        self.server_predictions.as_ref()
    }

    /// `set_model_predictions()`.
    pub fn set_model_predictions(&mut self, predictions: BTreeMap<FieldRendererId, FieldType>) {
        self.model_predictions = Some(predictions);
    }

    /// `model_predictions()`.
    pub fn model_predictions(&self) -> Option<&BTreeMap<FieldRendererId, FieldType>> {
        self.model_predictions.as_ref()
    }

    /// `readonly_status()`.
    pub fn readonly_status(&self) -> ReadonlyPasswordFields {
        self.readonly_status
    }

    /// `ParseAndReturnParsingResult()`. Returns an empty result when the form
    /// cannot be parsed.
    pub fn parse_and_return_parsing_result(
        &mut self,
        form_data: &FormData,
        mode: Mode,
        stored_usernames: &BTreeSet<Vec<u16>>,
        ukm_source_id: Option<SourceId>,
    ) -> FormParsingResult {
        if form_data.fields().len() > Self::MAX_PARSEABLE_FIELDS {
            return FormParsingResult::default();
        }
        if !form_data.url().is_valid() {
            return FormParsingResult::default();
        }

        self.readonly_status = ReadonlyPasswordFields::NoHeuristics;
        let engine: &dyn RegexEngine = &*self.regex;
        let (mut processed_fields, all_alternative_passwords, all_alternative_usernames) =
            process_fields(engine, form_data.fields(), mode);

        if processed_fields.is_empty() {
            return FormParsingResult::default();
        }

        let mut significant_fields = SignificantFields::default();

        // We expect model predictions to be complete and cover all fields in a form.
        // If a prediction stage is incomplete or yields role conflicts when combined
        // with other predictions, all accumulated predictions so far are discarded.
        // (1) Parse with model predictions if they are available.
        let mut parsing_complete_with_model_predictions = false;
        if let Some(model_predictions) = &self.model_predictions {
            parsing_complete_with_model_predictions = parse_using_model_predictions(
                &mut processed_fields,
                model_predictions,
                mode,
                ukm_source_id,
                &self.histograms,
                &mut significant_fields,
            );
            if significant_fields.reset_if_conflict() {
                parsing_complete_with_model_predictions = false;
            } else {
                significant_fields
                    .record_method_if_username_found(UsernameDetectionMethod::ModelPrediction);
            }
        }

        if let Some(server_predictions) = &self.server_predictions {
            // (2) If parsing with model predictions failed, try to parse with server
            // predictions.
            if should_continue_parsing(parsing_complete_with_model_predictions, &significant_fields)
            {
                parse_using_server_predictions(
                    &mut processed_fields,
                    server_predictions,
                    mode,
                    &mut significant_fields,
                );
                if !significant_fields.reset_if_conflict() {
                    significant_fields.record_method_if_username_found(
                        UsernameDetectionMethod::ServerSidePrediction,
                    );
                }
            } else {
                let overrides = extract_server_overrides(server_predictions, &processed_fields);
                if !overrides.is_empty() {
                    // No conflict check needed here since apply_server_overrides
                    // self-clears conflicts.
                    apply_server_overrides(
                        &overrides,
                        &mut processed_fields,
                        &mut significant_fields,
                    );
                }
            }
        }

        // Fields with server prediction `CREDIT_CARD_FIELD`, `CREDIT_CARD_NUMBER`,
        // `NOT_USERNAME`, and `NOT_PASSWORD` must not be considered in base
        // heuristics parsing or parsing using autocomplete attributes.
        let suggestion_banned_fields: Vec<FieldRendererId> = processed_fields
            .iter()
            .filter(|field| field.server_hints_non_credential_field)
            .map(|field| field.field.renderer_id())
            .collect();
        processed_fields.retain(|field| {
            !(field.server_hints_non_credential_field && !significant_fields.has_field(field.field))
        });
        // All fields are not related to credentials, early return.
        if processed_fields.is_empty() {
            return FormParsingResult::default();
        }

        // Enable manual generation on all fields that look like password field.
        for field in &processed_fields {
            if field.is_password
                || string_matches_password(engine, field.field.name_attribute())
                || string_matches_password(engine, field.field.id_attribute())
            {
                significant_fields
                    .manual_generation_enabled_fields
                    .push(field.field.renderer_id());
            }
        }

        // (3) If parsing is not complete, try to parse with autocomplete attributes.
        if should_continue_parsing(parsing_complete_with_model_predictions, &significant_fields) {
            parse_using_autocomplete(&processed_fields, mode, &mut significant_fields);
            if !significant_fields.reset_if_conflict() {
                significant_fields.record_method_if_username_found(
                    UsernameDetectionMethod::AutocompleteAttribute,
                );
            }
        }

        let username_found_before_heuristic = significant_fields.username.is_some();
        let new_password_found_before_heuristic = significant_fields.new_password.is_some();

        // (4) If there are still gaps to fill, attempt to fill them using heuristics.
        if should_continue_parsing(parsing_complete_with_model_predictions, &significant_fields) {
            let mut username_max = Interactability::Unlikely;
            parse_using_base_heuristics(
                engine,
                &*self.text,
                &processed_fields,
                stored_usernames,
                mode,
                &mut significant_fields,
                &mut username_max,
                &mut self.readonly_status,
                &self.histograms,
            );
            significant_fields
                .record_method_if_username_found(UsernameDetectionMethod::BaseHeuristic);

            // Additionally, and based on the best interactability computed by base
            // heuristics, try to improve the username based on the context of the
            // fields, unless the username already came from more reliable analysis.
            if !username_found_before_heuristic {
                if let Some(username_field_by_context) = find_username_in_html_parser_result(
                    form_data.username_predictions(),
                    &processed_fields,
                    username_max,
                ) {
                    if !(mode == Mode::Saving && username_field_by_context.value().is_empty()) {
                        significant_fields.username = Some(username_field_by_context);
                        if matches!(
                            significant_fields.username_detection_method,
                            UsernameDetectionMethod::NoUsernameDetected
                                | UsernameDetectionMethod::BaseHeuristic
                        ) {
                            significant_fields.username_detection_method =
                                UsernameDetectionMethod::HtmlBasedClassifier;
                        }
                    }
                }
            }

            // If we're in saving mode and have found a new password but not a
            // confirmation password field, try to infer the confirmation password field
            // by trying to find a field that succeeds the new password field and has
            // matching interactability and value.
            if mode == Mode::Saving && significant_fields.misses_confirmation_password() {
                if let Some(new_password) = significant_fields.new_password {
                    significant_fields.confirmation_password =
                        find_confirmation_password_field(&processed_fields, new_password);
                }
            }
        }

        // Sanitize the significant fields to resolve any remaining role conflicts as a
        // last resort before final classification.
        significant_fields.sanitize();

        // If no password is found, check if the form is UFF. For now, only consider
        // the case when username is found using autocomplete attribute.
        if !significant_fields.has_passwords()
            && significant_fields.username_detection_method
                == UsernameDetectionMethod::AutocompleteAttribute
        {
            significant_fields.is_single_username = true;
        }

        if mode == Mode::Filling
            && processed_fields
                .iter()
                .any(|field| field.accepts_webauthn_credentials)
        {
            significant_fields.accepts_webauthn_credentials = true;
        }

        // No automatic password generation suggestion on forms with autocomplete
        // attribute set to "webauthn". Decision from crbug.com/373648911.
        if significant_fields.accepts_webauthn_credentials {
            significant_fields.password = if significant_fields.new_password.is_some()
                && significant_fields.password.is_none()
            {
                significant_fields.new_password
            } else {
                significant_fields.password
            };
            significant_fields.new_password = None;
            significant_fields.confirmation_password = None;
        }

        // Pass the "reliability" information to mark the new-password fields as eligible
        // for automatic password generation. This only makes sense when forms are
        // analysed for filling.
        let is_new_password_reliable = mode == Mode::Filling
            && significant_fields.new_password.is_some_and(|new_password| {
                field_max_length_allows_password_generation(new_password)
            })
            && new_password_found_before_heuristic;

        self.histograms.record(
            "PasswordManager.UsernameDetectionMethod",
            significant_fields.username_detection_method as i64,
        );

        // OTPs and PIN codes are usually split across several 1-digit fields. Don't
        // automatically show Save/Update prompt in such case.
        if mode == Mode::Saving
            && ((significant_fields.new_password.is_none()
                && field_value_is_too_short_for_saving(significant_fields.password))
                || field_value_is_too_short_for_saving(significant_fields.new_password))
        {
            significant_fields.is_fallback = true;
        }

        FormParsingResult::new(
            assemble_password_form(
                form_data,
                &significant_fields,
                all_alternative_passwords,
                all_alternative_usernames,
            ),
            significant_fields.username_detection_method,
            is_new_password_reliable,
            suggestion_banned_fields,
            significant_fields.manual_generation_enabled_fields,
        )
    }

    /// `Parse()`: the password form of the parsing result, if there is one.
    pub fn parse(
        &mut self,
        form_data: &FormData,
        mode: Mode,
        stored_usernames: &BTreeSet<Vec<u16>>,
        ukm_source_id: Option<SourceId>,
    ) -> Option<Box<PasswordForm>> {
        self.parse_and_return_parsing_result(form_data, mode, stored_usernames, ukm_source_id)
            .password_form
    }
}

/// `ClassifyAsPasswordForm()`. Classifies `renderer_form` with the server
/// predictions `form_predictions`. The histogram samples of the parse are recorded
/// in `histograms`.
pub fn classify_as_password_form(
    regex: Arc<dyn RegexEngine>,
    text: Arc<dyn TextServices>,
    histograms: &Histograms,
    renderer_form: &FormData,
    form_predictions: &FormPredictions,
) -> PasswordFormClassification {
    let mut parser = FormDataParser::new(regex, text, histograms.clone());
    parser.set_server_predictions(form_predictions.clone());
    // The parser can use stored usernames to identify a filled username field by
    // the value it contains. Here it remains empty.
    let Some(pw_form) = parser.parse(
        renderer_form,
        Mode::Filling,
        &BTreeSet::new(),
        // UKM source ID is required to record UKMs on ML predictions. So far they are
        // applicable only to parsing initiated by the Password Manager.
        None,
    ) else {
        return PasswordFormClassification::default();
    };
    let frame = renderer_form.host_frame();
    let maybe_assign = |id: FieldRendererId| {
        (id.is_set()).then_some(FieldGlobalId {
            frame_token: frame,
            renderer_id: id,
        })
    };
    PasswordFormClassification {
        r#type: pw_form.get_password_form_type(),
        username_field: maybe_assign(pw_form.username_element_renderer_id),
        password_field: maybe_assign(pw_form.password_element_renderer_id),
    }
}

/// `GetSignonRealm()`: the signon realm of the page at `url`.
pub fn get_signon_realm(url: &GURL) -> String {
    components_password_manager_s8::password_manager_util::get_signon_realm(url)
}

#[cfg(test)]
mod tests;
