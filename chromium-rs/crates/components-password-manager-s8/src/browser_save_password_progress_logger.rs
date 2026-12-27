// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/browser_save_password_progress_logger`.
//!
//! The base class `autofill::SavePasswordProgressLogger` is in no crate of the
//! tree. This module has the subset of its string IDs and helpers that the
//! browser logger uses, and it copies their texts from
//! `components/autofill/core/common/save_password_progress_logger.cc`.
//! `autofill::FormStructure`, `EncodeUploadRequestOptions`, the votes types and
//! `PasswordManagerMetricsRecorder::ProvisionalSaveFailure` are in no crate, so
//! they are named here in the smallest form that the logger needs.

use chromium_base::value::{Dict, Value};
use components_autofill_s3::logging::log_buffer::LogBuffer;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::{
    field_properties_flags, form_control_type_to_string, FormFieldData,
};
use components_autofill_s8::signatures::{
    calculate_alternative_form_signature, calculate_field_signature_for_field,
    calculate_form_signature, calculate_structural_form_signature, hash_form_signature,
    FormSignature,
};
use components_autofill_s9::log_buffer_submitter::log_af_to_manager;
use components_autofill_s9::log_manager::LogManager;
use components_password_manager_s4::browser::password_form::{PasswordForm, Scheme, Store};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use url_s2::gurl::GURL;

/// `SavePasswordProgressLogger::StringID`: the IDs that the browser logger and
/// the base helpers it calls use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringId {
    DecisionDrop,
    NoPasswordStoreAvailable,
    Other,
    SchemeHtml,
    SchemeBasic,
    SchemeDigest,
    SchemeUsernameOnly,
    SchemeMessage,
    SignonRealm,
    Origin,
    Action,
    UsernameElement,
    UsernameElementRendererId,
    PasswordElement,
    PasswordElementRendererId,
    NewPasswordElement,
    NewPasswordElementRendererId,
    ConfirmationPasswordElement,
    ConfirmationPasswordElementRendererId,
    PasswordIsGenerated,
    TimesUsed,
    Message,
    SavingDisabled,
    EmptyPassword,
    MatchingNotComplete,
    NoMatchingForm,
    InvalidForm,
    SyncCredential,
    BlockPasswordSameOriginInsecureScheme,
    FormSignature,
    AlternativeFormSignature,
    StructuralFormSignature,
    Fields,
    FormName,
    MainFrameOrigin,
    FormParsingInput,
    PasswordFormVote,
    NumberResults,
    SuccessfulSubmissionIndicatorEvent,
    PasswordRequirementsVoteForLetter,
    PasswordRequirementsVoteForSpecialSymbol,
    PasswordRequirementsVoteForSpecificSpecialSymbol,
    PasswordRequirementsVoteForPasswordLength,
}

/// The text of `StringId`, as `GetStringFromID` returns it.
pub fn get_string_from_id(id: StringId) -> &'static str {
    match id {
        StringId::DecisionDrop => "Decision: DROP the password",
        StringId::NoPasswordStoreAvailable => "No password store available",
        StringId::Other => "(other)",
        StringId::SchemeHtml => "HTML",
        StringId::SchemeBasic => "Basic",
        StringId::SchemeDigest => "Digest",
        StringId::SchemeUsernameOnly => "Username only",
        StringId::SchemeMessage => "Scheme",
        StringId::SignonRealm => "Signon realm",
        StringId::Origin => "Origin",
        StringId::Action => "Action",
        StringId::UsernameElement => "Username element",
        StringId::UsernameElementRendererId => "Username element renderer id",
        StringId::PasswordElement => "Password element",
        StringId::PasswordElementRendererId => "Password element renderer id",
        StringId::NewPasswordElement => "New password element",
        StringId::NewPasswordElementRendererId => "New password element renderer id",
        StringId::ConfirmationPasswordElement => "Confirmation password element",
        StringId::ConfirmationPasswordElementRendererId => {
            "Confirmation password element renderer id"
        }
        StringId::PasswordIsGenerated => "Password is generated",
        StringId::TimesUsed => "Times used",
        StringId::Message => "Message",
        StringId::SavingDisabled => "Saving disabled",
        StringId::EmptyPassword => "Empty password",
        StringId::MatchingNotComplete => "No form manager has completed matching",
        StringId::NoMatchingForm => "No matching form",
        StringId::InvalidForm => "Invalid form",
        StringId::SyncCredential => "Credential is used for syncing passwords",
        StringId::BlockPasswordSameOriginInsecureScheme => {
            "Blocked password due to same origin but insecure scheme"
        }
        StringId::FormSignature => "Signature of form",
        StringId::AlternativeFormSignature => "Alternative signature of form",
        StringId::StructuralFormSignature => "Structural signature of form",
        StringId::Fields => "Form fields",
        StringId::FormName => "Form name",
        StringId::MainFrameOrigin => "Main frame origin",
        StringId::FormParsingInput => "Form parsing input",
        StringId::PasswordFormVote => "PasswordForm vote",
        StringId::NumberResults => "Number of results from",
        StringId::SuccessfulSubmissionIndicatorEvent => "Successful submission indicator event",
        StringId::PasswordRequirementsVoteForLetter => {
            "Uploading password requirements vote for using letters"
        }
        StringId::PasswordRequirementsVoteForSpecialSymbol => {
            "Uploading password requirements vote for using special symbols"
        }
        StringId::PasswordRequirementsVoteForSpecificSpecialSymbol => {
            "Used specific special symbol"
        }
        StringId::PasswordRequirementsVoteForPasswordLength => {
            "Uploading password requirements vote for password length"
        }
    }
}

/// `PasswordManagerMetricsRecorder::ProvisionalSaveFailure`. The C++ class is in
/// no crate of the tree, so the values used by the logger are named here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProvisionalSaveFailure {
    SavingDisabled,
    EmptyPassword,
    MatchingNotComplete,
    NoMatchingForm,
    InvalidForm,
    SyncCredential,
    SavingOnHttpAfterHttps,
}

/// `autofill::PasswordAttribute`: the attributes that a password requirement vote
/// can state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordAttribute {
    HasLetter,
    HasSpecialSymbol,
    PasswordAttributesCount,
}

/// `autofill::PasswordAttributesMetadata`: the vote on a password's attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PasswordAttributesMetadata {
    /// The attribute voted on, and the value of the vote.
    pub password_attributes_vote: (PasswordAttribute, bool),
    /// The special symbol voted for, as the byte that C++ casts to `char`.
    pub password_symbol_vote: u8,
    /// The length voted for.
    pub password_length_vote: i32,
}

/// The fields of `autofill::FormStructure` that the logger reads. The class is
/// in no crate of the tree; the implementor supplies these.
pub trait FormStructureView {
    /// `FormStructure::form_signature()`.
    fn form_signature(&self) -> FormSignature;
    /// `FormStructure::alternative_form_signature()`.
    fn alternative_form_signature(&self) -> FormSignature;
    /// `FormStructure::structural_form_signature()`.
    fn structural_form_signature(&self) -> FormSignature;
    /// `FormStructure::source_url()`.
    fn source_url(&self) -> &GURL;
    /// `FormStructure::target_url()`.
    fn target_url(&self) -> &GURL;
}

/// `browser_save_password_progress_logger::BrowserSavePasswordProgressLogger`.
pub struct BrowserSavePasswordProgressLogger<'a> {
    /// The log manager that the logs go to. It outlives the logger.
    log_manager: &'a dyn LogManager,
    /// The hash functions of the form signatures. C++ calls them as free functions.
    deps: &'a dyn ObsoletePrimitives,
}

/// `SavePasswordProgressLogger::ScrubURL`: the origin of `url`, or an empty
/// string when it is not valid.
pub fn scrub_url(url: &GURL) -> String {
    if url.is_valid() {
        String::from_utf8_lossy(url.get_with_empty_path().spec()).into_owned()
    } else {
        String::new()
    }
}

/// `SavePasswordProgressLogger::ScrubElementID` for bytes: every byte that is
/// not an ASCII letter, a digit, `_` or `-` becomes `_`. The C++ works per byte,
/// so a multi-byte character becomes one `_` for each of its bytes.
pub fn scrub_element_id_bytes(element_id: &[u8]) -> String {
    element_id
        .iter()
        .map(|&c| {
            if c == b'_' || c == b'-' || c.is_ascii_alphanumeric() {
                c as char
            } else {
                '_'
            }
        })
        .collect()
}

/// `SavePasswordProgressLogger::ScrubElementID` for a UTF-8 string.
pub fn scrub_element_id(element_id: &str) -> String {
    scrub_element_id_bytes(element_id.as_bytes())
}

/// `SavePasswordProgressLogger::ScrubElementID` for UTF-16 text. As
/// `base::UTF16ToUTF8`, an unpaired surrogate becomes U+FFFD first.
pub fn scrub_element_id_utf16(element_id: &[u16]) -> String {
    scrub_element_id(&String::from_utf16_lossy(element_id))
}

/// Writes `value` as `base::JSONWriter::OPTIONS_PRETTY_PRINT` does: two levels
/// of members are indented by three spaces, and the text ends with a newline.
fn pretty_json(value: &Value) -> String {
    let mut out = String::new();
    write_pretty_json(value, 0, &mut out);
    out.push('\n');
    out
}

fn write_pretty_json(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::Dict(dict) => {
            out.push_str("{\n");
            for (index, (key, member)) in dict.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&" ".repeat((depth + 1) * 3));
                out.push_str(&Value::from(key.as_str()).to_json());
                out.push_str(": ");
                write_pretty_json(member, depth + 1, out);
            }
            if !dict.is_empty() {
                out.push('\n');
            }
            out.push_str(&" ".repeat(depth * 3));
            out.push('}');
        }
        Value::List(list) => {
            out.push_str("[ ");
            for (index, item) in list.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_pretty_json(item, depth, out);
            }
            out.push_str(" ]");
        }
        scalar => out.push_str(&scalar.to_json()),
    }
}

/// `BrowserSavePasswordProgressLogger::FormSignatureToDebugString`.
fn form_signature_to_debug_string(form_signature: FormSignature) -> String {
    format!(
        "{} - {}",
        form_signature.value(),
        hash_form_signature(form_signature)
    )
}

/// `FormSchemeToStringID`.
fn form_scheme_to_string_id(scheme: Scheme) -> StringId {
    match scheme {
        Scheme::Html => StringId::SchemeHtml,
        Scheme::Basic => StringId::SchemeBasic,
        Scheme::Digest => StringId::SchemeDigest,
        Scheme::Other => StringId::Other,
        Scheme::UsernameOnly => StringId::SchemeUsernameOnly,
    }
}

/// `GetFormFieldDataWithPropertiesMaskLogString`.
fn get_form_field_data_with_properties_mask_log_string(
    field: &FormFieldData,
    deps: &dyn ObsoletePrimitives,
) -> String {
    let mut field_info = get_form_field_data_log_string(field, deps);
    let mask = field.properties_mask();
    let has = |flag: u32| mask & flag != 0;
    if mask != 0 {
        field_info.push_str(", properties=");
        field_info.push_str(if has(field_properties_flags::USER_TYPED) {
            "T"
        } else {
            "_"
        });
        field_info.push_str(if has(field_properties_flags::AUTOFILLED_ON_PAGE_LOAD) {
            "Ap"
        } else {
            "__"
        });
        field_info.push_str(if has(field_properties_flags::AUTOFILLED_ON_USER_TRIGGER) {
            "Au"
        } else {
            "__"
        });
        field_info.push_str(if has(field_properties_flags::HAD_FOCUS) {
            "F"
        } else {
            "_"
        });
        field_info.push_str(if has(field_properties_flags::KNOWN_VALUE) {
            "K"
        } else {
            "_"
        });
    }
    field_info
}

/// `SavePasswordProgressLogger::GetFormFieldDataLogString`.
pub fn get_form_field_data_log_string(
    field: &FormFieldData,
    deps: &dyn ObsoletePrimitives,
) -> String {
    let is_visible = if field.is_focusable() {
        "visible"
    } else {
        "invisible"
    };
    let is_empty = if field.value().is_empty() {
        "empty"
    } else {
        "non-empty"
    };
    let autocomplete = if field.autocomplete_attribute().is_empty() {
        String::new()
    } else {
        format!(
            ", autocomplete={}",
            scrub_element_id_bytes(field.autocomplete_attribute())
        )
    };
    format!(
        "{}: signature={}, type={}, renderer_id={}, {}, {}{}",
        scrub_element_id_utf16(field.name()),
        calculate_field_signature_for_field(deps, field).value(),
        scrub_element_id(form_control_type_to_string(field.form_control_type())),
        field.renderer_id().value(),
        is_visible,
        is_empty,
        autocomplete
    )
}

/// `GetFieldServerPredictionLogString`: the server type and all predictions of a
/// field, from the field's server prediction, if there is one.
pub fn get_field_server_prediction_log_string(
    server_type: Option<&str>,
    all_predictions: &[&str],
) -> String {
    match server_type {
        None => String::new(),
        Some(server_type) => format!(
            ", Server Type= {}, All Server Predictions= [{}]",
            server_type,
            all_predictions.join(", ")
        ),
    }
}

/// `GetModelPredictionLogString`.
pub fn get_model_prediction_log_string(model_type: Option<&str>) -> String {
    match model_type {
        Some(model_type) => format!(", Model Type= {model_type}"),
        None => String::new(),
    }
}

/// `StoreToString`.
pub fn store_to_string(store: Store) -> String {
    let mut stores: Vec<&str> = Vec::new();
    if (store & Store::PROFILE_STORE).to_int() != 0 {
        stores.push("Profile Store");
    }
    if (store & Store::ACCOUNT_STORE).to_int() != 0 {
        stores.push("Account Store");
    }
    if stores.is_empty() {
        return "Not Set".to_string();
    }
    stores.join(", ")
}

/// `VotesPasswordAttributesLogString`.
pub fn votes_password_attributes_log_string(
    password_attributes: Option<&PasswordAttributesMetadata>,
) -> String {
    let Some(password_attributes) = password_attributes else {
        return String::new();
    };
    let (attribute, attribute_value) = password_attributes.password_attributes_vote;
    let mut message = String::new();
    match attribute {
        PasswordAttribute::HasLetter => {
            message += &binary_password_attribute_log_string(
                StringId::PasswordRequirementsVoteForLetter,
                attribute_value,
            );
        }
        PasswordAttribute::HasSpecialSymbol => {
            message += &binary_password_attribute_log_string(
                StringId::PasswordRequirementsVoteForSpecialSymbol,
                attribute_value,
            );
            if attribute_value {
                let voted_symbol =
                    String::from_utf8_lossy(&[password_attributes.password_symbol_vote])
                        .into_owned();
                message += &password_attribute_log_string(
                    StringId::PasswordRequirementsVoteForSpecificSpecialSymbol,
                    &voted_symbol,
                );
            }
        }
        PasswordAttribute::PasswordAttributesCount => {}
    }
    message += &password_attribute_log_string(
        StringId::PasswordRequirementsVoteForPasswordLength,
        &password_attributes.password_length_vote.to_string(),
    );
    message
}

/// `PasswordAttributeLogString`.
pub fn password_attribute_log_string(string_id: StringId, attribute_value: &str) -> String {
    format!("{}: {}\n", get_string_from_id(string_id), attribute_value)
}

/// `BinaryPasswordAttributeLogString`.
pub fn binary_password_attribute_log_string(string_id: StringId, attribute_value: bool) -> String {
    password_attribute_log_string(string_id, if attribute_value { "yes" } else { "no" })
}

impl<'a> BrowserSavePasswordProgressLogger<'a> {
    /// `BrowserSavePasswordProgressLogger(LogManager*)`. The C++ DCHECK that the
    /// log manager is not null is the type here.
    pub fn new(log_manager: &'a dyn LogManager, deps: &'a dyn ObsoletePrimitives) -> Self {
        Self { log_manager, deps }
    }

    /// `SavePasswordProgressLogger::LogValue`: writes `label` and the pretty
    /// printed JSON of `log`, with the double quotes replaced by spaces.
    pub fn log_value(&self, label: StringId, log: &Value) {
        let log_string = pretty_json(log).replace('"', " ");
        self.send_log(&format!("{}: {}", get_string_from_id(label), log_string));
    }

    /// `SavePasswordProgressLogger::LogFormData`, which the browser logger
    /// inherits. The base class is in no crate, so the method is here.
    ///
    /// # Panics
    ///
    /// The C++ `CHECK`s that the form has a URL, and this panics when it has none.
    pub fn log_form_data(&self, label: StringId, form_data: &FormData) {
        assert!(
            !form_data.url().is_empty(),
            "CHECK failed: the form has no URL"
        );
        let url_deps = url_parse_s1::Url::default();
        let mut message = format!("{}: {{\n", get_string_from_id(label));
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::FormSignature),
            form_signature_to_debug_string(calculate_form_signature(self.deps, form_data))
        );
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::AlternativeFormSignature),
            form_signature_to_debug_string(calculate_alternative_form_signature(
                self.deps, form_data
            ))
        );
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::StructuralFormSignature),
            form_signature_to_debug_string(calculate_structural_form_signature(
                self.deps, form_data
            ))
        );
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::Origin),
            scrub_url(form_data.url())
        );
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::Action),
            scrub_url(form_data.action())
        );
        let main_frame_origin = form_data.main_frame_origin().get_url(&url_deps);
        if main_frame_origin.is_valid() {
            message += &format!(
                "{}: {}\n",
                get_string_from_id(StringId::MainFrameOrigin),
                scrub_url(&main_frame_origin)
            );
        }
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::FormName),
            scrub_element_id_utf16(form_data.name())
        );
        if form_data.renderer_id().is_set() {
            message += &format!("Form renderer id: {}\n", form_data.renderer_id().value());
        }
        message += &format!("{}: \n", get_string_from_id(StringId::Fields));
        for field in form_data.fields() {
            message += &get_form_field_data_log_string(field, self.deps);
            message += "\n";
        }
        message += "}";
        self.send_log(&message);
    }

    /// `LogFormDataWithServerPredictions`. Each field shows its server
    /// prediction, as `field_server_prediction` gives it.
    pub fn log_form_data_with_server_predictions(
        &self,
        form: &FormData,
        field_server_prediction: impl Fn(&FormFieldData) -> String,
    ) {
        let mut message = String::from("Server predictions: {\n");
        message += &self.get_form_data_log(form);
        for field in form.fields() {
            message += &get_form_field_data_with_properties_mask_log_string(field, self.deps);
            message += &field_server_prediction(field);
            message += "\n";
        }
        message += "}";
        self.send_log(&message);
    }

    /// `LogFormDataWithModelPredictions`. `model_type` gives the predicted type
    /// of a field's renderer ID, as a string, or `None`.
    pub fn log_form_data_with_model_predictions(
        &self,
        form: &FormData,
        model_type: impl Fn(&FormFieldData) -> Option<String>,
    ) {
        let mut message = String::from("Model predictions: {\n");
        message += &self.get_form_data_log(form);
        for field in form.fields() {
            message += &get_form_field_data_with_properties_mask_log_string(field, self.deps);
            message += &get_model_prediction_log_string(model_type(field).as_deref());
            message += "\n";
        }
        message += "}";
        self.send_log(&message);
    }

    /// `LogFormStructure`. The form's fields, the votes and the password
    /// attributes are written as `form` and `password_attributes` give them.
    pub fn log_form_structure(
        &self,
        label: StringId,
        form: &dyn FormStructureView,
        votes: &str,
        password_attributes: Option<&PasswordAttributesMetadata>,
    ) {
        let message = format!(
            "{}: {{\n{}: {}\n{}: {}\n{}: {}\n{}: {}\n{}: {}\n{}{}}}",
            get_string_from_id(label),
            get_string_from_id(StringId::FormSignature),
            form_signature_to_debug_string(form.form_signature()),
            get_string_from_id(StringId::AlternativeFormSignature),
            form_signature_to_debug_string(form.alternative_form_signature()),
            get_string_from_id(StringId::StructuralFormSignature),
            form_signature_to_debug_string(form.structural_form_signature()),
            get_string_from_id(StringId::Origin),
            scrub_url(form.source_url()),
            get_string_from_id(StringId::Action),
            scrub_url(form.target_url()),
            votes,
            votes_password_attributes_log_string(password_attributes),
        );
        self.send_log(&message);
    }

    /// `LogSuccessiveOrigins`.
    pub fn log_successive_origins(&self, label: StringId, old_origin: &GURL, new_origin: &GURL) {
        let message = format!(
            "{}: {{\n{}: {}\n{}: {}\n}}",
            get_string_from_id(label),
            get_string_from_id(StringId::Origin),
            scrub_url(old_origin),
            get_string_from_id(StringId::Origin),
            scrub_url(new_origin),
        );
        self.send_log(&message);
    }

    /// `LogString`.
    pub fn log_string(&self, label: StringId, s: &str) {
        self.log_value(label, &Value::from(s));
    }

    /// `LogPasswordSaveAndUpdate`.
    pub fn log_password_save_and_update(&self, label: StringId, store: Store) {
        self.log_string(
            StringId::Message,
            &format!(
                "{} on {}",
                get_string_from_id(label),
                store_to_string(store)
            ),
        );
    }

    /// `LogNumberResultsForStore`.
    pub fn log_number_results_for_store(&self, store: Store, count: usize) {
        self.log_string(
            StringId::NumberResults,
            &format!(" {}: {}", store_to_string(store), count),
        );
    }

    /// `LogSuccessfulSubmissionIndicatorEvent`. `event` is written with its
    /// `Debug` form, which is the name of the enum value.
    pub fn log_successful_submission_indicator_event(&self, event: &dyn std::fmt::Debug) {
        self.send_log(&format!(
            "{}: {:?}\n",
            get_string_from_id(StringId::SuccessfulSubmissionIndicatorEvent),
            event
        ));
    }

    /// `LogPasswordForm`.
    pub fn log_password_form(&self, label: StringId, form: &PasswordForm) {
        let mut log = Dict::default();
        let set = |dict: &mut Dict, id: StringId, value: Value| {
            dict.insert(get_string_from_id(id).to_string(), value);
        };
        set(
            &mut log,
            StringId::SchemeMessage,
            Value::from(get_string_from_id(form_scheme_to_string_id(form.scheme))),
        );
        set(
            &mut log,
            StringId::SignonRealm,
            Value::from(scrub_url(&url_parse_s1::gurl(&form.signon_realm))),
        );
        set(
            &mut log,
            StringId::Origin,
            Value::from(scrub_url(&form.url)),
        );
        set(
            &mut log,
            StringId::Action,
            Value::from(scrub_url(&form.action)),
        );
        set(
            &mut log,
            StringId::UsernameElement,
            Value::from(scrub_element_id_utf16(&form.username_element)),
        );
        set(
            &mut log,
            StringId::UsernameElementRendererId,
            Value::from(form.username_element_renderer_id.value().to_string()),
        );
        set(
            &mut log,
            StringId::PasswordElement,
            Value::from(scrub_element_id_utf16(&form.password_element)),
        );
        set(
            &mut log,
            StringId::PasswordElementRendererId,
            Value::from(form.password_element_renderer_id.value().to_string()),
        );
        set(
            &mut log,
            StringId::NewPasswordElement,
            Value::from(scrub_element_id_utf16(&form.new_password_element)),
        );
        set(
            &mut log,
            StringId::NewPasswordElementRendererId,
            Value::from(form.new_password_element_renderer_id.value().to_string()),
        );
        if !form.confirmation_password_element.is_empty() {
            set(
                &mut log,
                StringId::ConfirmationPasswordElement,
                Value::from(scrub_element_id_utf16(&form.confirmation_password_element)),
            );
            set(
                &mut log,
                StringId::ConfirmationPasswordElementRendererId,
                Value::from(
                    form.confirmation_password_element_renderer_id
                        .value()
                        .to_string(),
                ),
            );
        }
        set(
            &mut log,
            StringId::PasswordIsGenerated,
            Value::from(
                form.r#type
                    == components_password_manager_s4::browser::password_form::Type::Generated,
            ),
        );
        set(
            &mut log,
            StringId::TimesUsed,
            Value::Int(form.times_used_in_html_form),
        );
        self.log_value(label, &Value::from(log));
    }

    /// `LogProvisionalSaveFailure`.
    ///
    /// # Panics
    ///
    /// For `SavingOnHttpAfterHttps`, the C++ `CHECK`s that both
    /// `main_frame_url` and `form_origin` are set, and this panics otherwise.
    pub fn log_provisional_save_failure(
        &self,
        failure: ProvisionalSaveFailure,
        main_frame_url: Option<&GURL>,
        form_origin: Option<&GURL>,
    ) {
        match failure {
            ProvisionalSaveFailure::SavingDisabled => {
                self.log_message(StringId::SavingDisabled);
            }
            ProvisionalSaveFailure::EmptyPassword => self.log_message(StringId::EmptyPassword),
            ProvisionalSaveFailure::MatchingNotComplete => {
                self.log_message(StringId::MatchingNotComplete);
            }
            ProvisionalSaveFailure::NoMatchingForm => self.log_message(StringId::NoMatchingForm),
            ProvisionalSaveFailure::InvalidForm => self.log_message(StringId::InvalidForm),
            ProvisionalSaveFailure::SyncCredential => self.log_message(StringId::SyncCredential),
            ProvisionalSaveFailure::SavingOnHttpAfterHttps => {
                // CHECK(main_frame_url) and CHECK(form_origin).
                let (Some(main_frame_url), Some(form_origin)) = (main_frame_url, form_origin)
                else {
                    panic!("CHECK failed: SAVING_ON_HTTP_AFTER_HTTPS needs both URLs");
                };
                let url_deps = url_parse_s1::Url::default();
                self.log_successive_origins(
                    StringId::BlockPasswordSameOriginInsecureScheme,
                    &main_frame_url.deprecated_get_origin_as_url(&url_deps),
                    &form_origin.deprecated_get_origin_as_url(&url_deps),
                );
            }
        }
        self.log_message(StringId::DecisionDrop);
    }

    /// `SavePasswordProgressLogger::LogMessage`.
    fn log_message(&self, message: StringId) {
        self.log_value(StringId::Message, &Value::from(get_string_from_id(message)));
    }

    /// `SendLog`: `LOG_AF(*log_manager_) << Tag{"div"} << Attrib{...} << log << CTag{"div"}`.
    fn send_log(&self, log: &str) {
        log_af_to_manager(self.log_manager, |buffer: &mut LogBuffer| {
            buffer
                .tag("div")
                .attrib("class", "preserve-white-space")
                .text(log)
                .ctag_named("div");
        });
    }

    /// `GetFormDataLog`.
    fn get_form_data_log(&self, form: &FormData) -> String {
        let mut result = format!(
            "{}: {}\n{}: {}\n{}: {}\n{}: {}\n{}: {}\n",
            get_string_from_id(StringId::FormSignature),
            form_signature_to_debug_string(calculate_form_signature(self.deps, form)),
            get_string_from_id(StringId::AlternativeFormSignature),
            form_signature_to_debug_string(calculate_alternative_form_signature(self.deps, form)),
            get_string_from_id(StringId::StructuralFormSignature),
            form_signature_to_debug_string(calculate_structural_form_signature(self.deps, form)),
            get_string_from_id(StringId::Origin),
            scrub_url(form.url()),
            get_string_from_id(StringId::Action),
            scrub_url(form.action()),
        );
        if !form.fields().is_empty() {
            result += &format!("{}: \n", get_string_from_id(StringId::Fields));
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
    use components_autofill_s3::unique_ids::FieldRendererId;
    use components_autofill_s8::form_field_data::FormFieldData;
    use components_autofill_s9::log_buffer_submitter::LogBufferSubmitter;
    use components_password_manager_s1::browser::password_string::PasswordString;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};
    use std::cell::RefCell;
    use url_parse_s1::gurl;

    /// SHA-1 from the reference implementation, for the form and field signatures.
    struct ReferenceSha1 {
        data: Vec<u8>,
    }

    impl HashState for ReferenceSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.data)
        }
        fn digest_size(&self) -> usize {
            20
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 {
                data: self.data.clone(),
            })
        }
    }

    /// The primitives of the tests. Only SHA-1 is used by the signatures.
    struct ReferencePrimitives;

    impl ObsoletePrimitives for ReferencePrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 { data: Vec::new() })
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests")
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    /// The log manager of the tests: it keeps the text of every log entry.
    #[derive(Default)]
    struct CapturingLogManager {
        logs: RefCell<String>,
    }

    impl LogManager for CapturingLogManager {
        fn is_logging_active(&self) -> bool {
            true
        }

        fn log(&self) -> LogBufferSubmitter<'_> {
            LogBufferSubmitter::new(Some(self as &dyn LogManager))
        }

        fn process_log(&self, node: Dict) {
            self.logs.borrow_mut().push_str(&flatten_text(&node));
        }
    }

    /// The text of the text nodes of a log entry, in order.
    fn flatten_text(node: &Dict) -> String {
        let mut text = String::new();
        if let Some(Value::String(kind)) = node.get("type") {
            if kind == "text" {
                if let Some(Value::String(value)) = node.get("value") {
                    text.push_str(value);
                }
            }
        }
        if let Some(Value::List(children)) = node.get("children") {
            for child in children {
                if let Value::Dict(child) = child {
                    text.push_str(&flatten_text(child));
                }
            }
        }
        text
    }

    /// The form of the C++ fixture: a password field and a text field.
    fn test_form() -> FormData {
        let mut form = FormData::new();
        form.set_url(gurl("http://myform.com/form.html"));
        form.set_action(gurl("http://m.myform.com/submit.html"));
        form.set_name("form_name".encode_utf16().collect());

        let mut password = FormFieldData::new();
        password.set_name("password".encode_utf16().collect());
        password.set_form_control_type(FormControlType::kInputPassword);
        password.set_is_focusable(true);
        password.set_autocomplete_attribute(b"new-password".to_vec());
        password.set_renderer_id(FieldRendererId::new(10));

        let mut email = FormFieldData::new();
        email.set_name("email".encode_utf16().collect());
        email.set_form_control_type(FormControlType::kInputText);
        email.set_is_focusable(false);
        email.set_renderer_id(FieldRendererId::new(42));
        email.set_value("a@example.com".encode_utf16().collect());
        email.set_autocomplete_attribute(Vec::new());

        form.set_fields(vec![password, email]);
        form
    }

    /// The `FormStructure` of the form: its signatures and URLs.
    struct FakeFormStructure {
        form_signature: FormSignature,
        alternative_form_signature: FormSignature,
        structural_form_signature: FormSignature,
        source_url: GURL,
        target_url: GURL,
    }

    impl FormStructureView for FakeFormStructure {
        fn form_signature(&self) -> FormSignature {
            self.form_signature
        }
        fn alternative_form_signature(&self) -> FormSignature {
            self.alternative_form_signature
        }
        fn structural_form_signature(&self) -> FormSignature {
            self.structural_form_signature
        }
        fn source_url(&self) -> &GURL {
            &self.source_url
        }
        fn target_url(&self) -> &GURL {
            &self.target_url
        }
    }

    #[test]
    fn log_form_data() {
        let log_manager = CapturingLogManager::default();
        let deps = ReferencePrimitives;
        let logger = BrowserSavePasswordProgressLogger::new(&log_manager, &deps);
        logger.log_form_data(StringId::FormParsingInput, &test_form());
        let log = log_manager.logs.borrow().clone();

        assert!(
            log.contains("Signature of form: 3370253896397449141 - 503"),
            "{log}"
        );
        assert!(
            log.contains("Alternative signature of form: 17762915768143057786 - 169"),
            "{log}"
        );
        assert!(
            log.contains("Structural signature of form: 6439815544192158303 - 599"),
            "{log}"
        );
        assert!(log.contains("Origin: http://myform.com"), "{log}");
        assert!(log.contains("Action: http://m.myform.com"), "{log}");
        assert!(log.contains("Form name: form_name"), "{log}");
        assert!(log.contains("Form fields:"), "{log}");
        assert!(
            log.contains(
                "password: signature=2051817934, type=password, renderer_id=10, \
                 visible, empty, autocomplete=new-password"
            ),
            "{log}"
        );
        assert!(
            log.contains(
                "email: signature=420638584, type=text, renderer_id=42, invisible, non-empty"
            ),
            "{log}"
        );
    }

    #[test]
    fn log_form_data_with_server_predictions() {
        let log_manager = CapturingLogManager::default();
        let deps = ReferencePrimitives;
        let logger = BrowserSavePasswordProgressLogger::new(&log_manager, &deps);
        // The caller gives the prediction text of each field.
        logger.log_form_data_with_server_predictions(&test_form(), |field| {
            if field.renderer_id().value() == 10 {
                get_field_server_prediction_log_string(Some("NEW_PASSWORD"), &["NEW_PASSWORD"])
            } else {
                String::new()
            }
        });
        let log = log_manager.logs.borrow().clone();

        assert!(log.contains("Server predictions:"), "{log}");
        assert!(
            log.contains("Signature of form: 3370253896397449141 - 503"),
            "{log}"
        );
        assert!(log.contains("Origin: http://myform.com"), "{log}");
        assert!(log.contains("Action: http://m.myform.com"), "{log}");
        assert!(log.contains("Form fields:"), "{log}");
        assert!(
            log.contains(
                "password: signature=2051817934, type=password, renderer_id=10, \
                 visible, empty, autocomplete=new-password, Server Type= NEW_PASSWORD, \
                 All Server Predictions= [NEW_PASSWORD]"
            ),
            "{log}"
        );
        assert!(
            log.contains("email: signature=420638584, type=text, renderer_id=42"),
            "{log}"
        );
    }

    #[test]
    fn log_form_data_with_model_predictions() {
        let log_manager = CapturingLogManager::default();
        let deps = ReferencePrimitives;
        let logger = BrowserSavePasswordProgressLogger::new(&log_manager, &deps);
        logger.log_form_data_with_model_predictions(&test_form(), |field| {
            (field.renderer_id().value() == 10).then(|| "NEW_PASSWORD".to_string())
        });
        let log = log_manager.logs.borrow().clone();

        assert!(log.contains("Model predictions:"), "{log}");
        assert!(
            log.contains("Signature of form: 3370253896397449141 - 503"),
            "{log}"
        );
        assert!(log.contains("Form fields:"), "{log}");
        assert!(
            log.contains(
                "password: signature=2051817934, type=password, renderer_id=10, \
                 visible, empty, autocomplete=new-password, Model Type= NEW_PASSWORD"
            ),
            "{log}"
        );
        assert!(
            log.contains("email: signature=420638584, type=text, renderer_id=42"),
            "{log}"
        );
    }

    #[test]
    fn log_form_structure() {
        let log_manager = CapturingLogManager::default();
        let deps = ReferencePrimitives;
        let logger = BrowserSavePasswordProgressLogger::new(&log_manager, &deps);
        let form = test_form();
        let form_structure = FakeFormStructure {
            form_signature: calculate_form_signature(&deps, &form),
            alternative_form_signature: calculate_alternative_form_signature(&deps, &form),
            structural_form_signature: calculate_structural_form_signature(&deps, &form),
            source_url: form.url().clone(),
            target_url: form.action().clone(),
        };
        logger.log_form_structure(StringId::PasswordFormVote, &form_structure, "", None);
        let log = log_manager.logs.borrow().clone();

        assert!(log.contains("PasswordForm vote: {"), "{log}");
        assert!(
            log.contains("Signature of form: 3370253896397449141 - 503"),
            "{log}"
        );
        assert!(
            log.contains("Alternative signature of form: 17762915768143057786 - 169"),
            "{log}"
        );
        assert!(
            log.contains("Structural signature of form: 6439815544192158303 - 599"),
            "{log}"
        );
    }

    #[test]
    fn log_password_form() {
        let log_manager = CapturingLogManager::default();
        let deps = ReferencePrimitives;
        let logger = BrowserSavePasswordProgressLogger::new(&log_manager, &deps);
        let mut form = PasswordForm {
            action: gurl("http://example.org/verysecret?verysecret"),
            ..PasswordForm::default()
        };
        form.password_element = "pwdelement".encode_utf16().collect();
        form.password_value = PasswordString::new("verysecret".encode_utf16().collect());
        form.username_value = "verysecret".encode_utf16().collect();
        logger.log_password_form(StringId::Message, &form);
        let log = log_manager.logs.borrow().clone();

        assert!(log.contains("Message"), "{log}");
        assert!(log.contains("pwdelement"), "{log}");
        assert!(log.contains("http://example.org"), "{log}");
        assert!(!log.contains("verysecret"), "{log}");
    }

    #[test]
    fn log_password_form_element_id() {
        // Element IDs are filtered: every character that is not a letter, a
        // digit, `_` or `-` becomes `_`.
        let log_manager = CapturingLogManager::default();
        let deps = ReferencePrimitives;
        let logger = BrowserSavePasswordProgressLogger::new(&log_manager, &deps);
        let mut form = PasswordForm::default();
        let html_inside = "Username <script> element";
        let html_inside_expected = "Username__script__element";
        let ip_address_inside = "y128.0.0.1Y";
        let ip_address_inside_expected = "y128_0_0_1Y";
        let special_chars_inside = "X@#a$%B&*c()D;:e+!x";
        let special_chars_inside_expected = "X__a__B__c__D__e__x";
        form.username_element = html_inside.encode_utf16().collect();
        form.password_element = ip_address_inside.encode_utf16().collect();
        form.new_password_element = special_chars_inside.encode_utf16().collect();
        logger.log_password_form(StringId::Message, &form);
        let log = log_manager.logs.borrow().clone();

        assert!(log.contains("Message"), "{log}");
        assert!(!log.contains(html_inside), "{log}");
        assert!(log.contains(html_inside_expected), "{log}");
        assert!(!log.contains(ip_address_inside), "{log}");
        assert!(log.contains(ip_address_inside_expected), "{log}");
        assert!(!log.contains(special_chars_inside), "{log}");
        assert!(log.contains(special_chars_inside_expected), "{log}");
    }
}
