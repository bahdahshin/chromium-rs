// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_form.h` and
//! `password_form.cc`.
//!
//! [`PasswordForm`] is the record of a saved credential or of a login form.
//! `base::Time::Now()` is replaced by a [`Clock`] argument on the methods that
//! set notes. The operators `==` and `<<` of the C++ header are the
//! `PartialEq` derive and the [`fmt::Display`] implementation.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::{BitAnd, BitOr};

use chromium_base::time::{Clock, Time};
use chromium_base::value::{Dict, Value};
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::SubmissionIndicatorEvent;
use components_autofill_s3::password_form_classification::PasswordFormType;
use components_autofill_s3::unique_ids::FieldRendererId;
use components_autofill_s8::form_data::{print_form_data, FormData};
use components_password_manager_s1::browser::password_string::PasswordString;
use components_signin_s1::gaia_id_hash::GaiaIdHash;
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::affiliations::match_type::MatchType;

/// `PasswordNote::kPasswordChangeBackupNoteName`, as a Rust string. Notes store
/// their names as UTF-16, which [`to_u16`] makes from this.
pub const PASSWORD_CHANGE_BACKUP_NOTE_NAME: &str = "PasswordChangeBackup";

/// Converts an ASCII or Unicode string literal to UTF-16, as the `u"..."`
/// literals of the C++ code are.
pub fn to_u16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `base::UTF16ToUTF8` for logging. Unpaired surrogates become U+FFFD.
fn utf16_to_string(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

/// `FormPrimaryKey`: `base::StrongAlias<class FormPrimaryKeyTag, int>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FormPrimaryKey(i32);

impl FormPrimaryKey {
    /// `FormPrimaryKey(int)`.
    pub const fn new(value: i32) -> Self {
        FormPrimaryKey(value)
    }

    /// `value()`.
    pub const fn value(self) -> i32 {
        self.0
    }
}

/// `IsMuted`: `base::StrongAlias<class IsMutedTag, bool>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IsMuted(pub bool);

/// `TriggerBackendNotification`: `base::StrongAlias<class TriggerBackendNotificationTag, bool>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TriggerBackendNotification(pub bool);

/// `AlternativeElement`: a value, the renderer id of its field and the name of
/// the element that contained the value. Used to pick the right username or
/// password field.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AlternativeElement {
    /// The value of the field.
    pub value: Vec<u16>,
    /// The renderer id of the field. May be unset if the value is not present
    /// in the submitted form.
    pub field_renderer_id: FieldRendererId,
    /// The name attribute of the field. May be empty if the value is not
    /// present in the submitted form.
    pub name: Vec<u16>,
}

impl AlternativeElement {
    /// `AlternativeElement(value, field_renderer_id, name)`.
    pub fn new(value: Vec<u16>, field_renderer_id: FieldRendererId, name: Vec<u16>) -> Self {
        Self {
            value,
            field_renderer_id,
            name,
        }
    }

    /// `explicit AlternativeElement(value)`: the renderer id is unset and the
    /// name is empty.
    pub fn from_value(value: Vec<u16>) -> Self {
        Self {
            value,
            field_renderer_id: FieldRendererId::default(),
            name: Vec::new(),
        }
    }
}

/// `AlternativeElementVector`.
pub type AlternativeElementVector = Vec<AlternativeElement>;

impl fmt::Display for AlternativeElement {
    /// `operator<<(std::ostream&, const AlternativeElement&)`. The JSON is
    /// compact, not pretty printed, so it differs in its whitespace.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut element_json = Dict::new();
        element_json.insert(
            "value".to_string(),
            Value::String(utf16_to_string(&self.value)),
        );
        element_json.insert(
            "field_renderer_id".to_string(),
            Value::String(self.field_renderer_id.value().to_string()),
        );
        element_json.insert(
            "name".to_string(),
            Value::String(utf16_to_string(&self.name)),
        );
        write!(
            f,
            "AlternativeElement({})",
            Value::Dict(element_json).to_json()
        )
    }
}

/// `InsecureType`. These values are persisted to logs, so they must not be
/// renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InsecureType {
    /// The credentials was leaked by a data breach.
    Leaked = 0,
    /// The credentials was entered on a phishing site.
    Phished = 1,
    /// The password is weak.
    Weak = 2,
    /// The password is reused for other accounts.
    Reused = 3,
}

/// `InsecurityMetadata`: metadata for insecure credentials.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsecurityMetadata {
    /// The date when the record was created.
    pub create_time: Time,
    /// Whether the problem was explicitly muted by the user.
    pub is_muted: IsMuted,
    /// Whether the backend should send a notification about the issue. True if
    /// the user hasn't already been notified (e.g. via a leak check prompt).
    pub trigger_notification_from_backend: TriggerBackendNotification,
}

impl InsecurityMetadata {
    /// `InsecurityMetadata(create_time, is_muted, trigger_notification_from_backend)`.
    pub fn new(
        create_time: Time,
        is_muted: IsMuted,
        trigger_notification_from_backend: TriggerBackendNotification,
    ) -> Self {
        Self {
            create_time,
            is_muted,
            trigger_notification_from_backend,
        }
    }
}

/// `PasswordNote`: a note attached to a particular credential.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct PasswordNote {
    /// The name displayed in the UI labeling this note. Currently unused and
    /// added for future compatibility.
    pub unique_display_name: Vec<u16>,
    /// The value of the note.
    pub value: Vec<u16>,
    /// The date when the note was created.
    pub date_created: Time,
    /// Whether the value of the note will be hidden by default in the UI similar
    /// to password values. Currently unused and added for future compatibility.
    pub hide_by_default: bool,
}

impl PasswordNote {
    /// `PasswordNote(value, date_created)`: a note with an empty
    /// `unique_display_name` and `hide_by_default` false.
    pub fn with_value(value: Vec<u16>, date_created: Time) -> Self {
        Self {
            unique_display_name: Vec::new(),
            value,
            date_created,
            hide_by_default: false,
        }
    }

    /// `PasswordNote(unique_display_name, value, date_created, hide_by_default)`.
    pub fn new(
        unique_display_name: Vec<u16>,
        value: Vec<u16>,
        date_created: Time,
        hide_by_default: bool,
    ) -> Self {
        Self {
            unique_display_name,
            value,
            date_created,
            hide_by_default,
        }
    }
}

/// `PasswordForm::Scheme`. Persisted to disk, so the values must not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scheme {
    /// HTML form based authentication. The default.
    #[default]
    Html = 0,
    /// A basic auth dialog.
    Basic = 1,
    /// A digest auth dialog.
    Digest = 2,
    /// Any other scheme.
    Other = 3,
    /// A form with only a username.
    UsernameOnly = 4,
}

/// `PasswordForm::Type`. Always append new types at the end: the values are
/// stored in the password store backends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Type {
    /// Entered by the user in a form submission. The default.
    #[default]
    FormSubmission = 0,
    /// Generated by Chrome.
    Generated = 1,
    /// Created through the Credential Management API.
    Api = 2,
    /// Added by the user in the settings.
    ManuallyAdded = 3,
    /// Imported from another browser.
    Imported = 4,
    /// Received from another user through password sharing.
    ReceivedViaSharing = 5,
    /// Imported through credential exchange.
    ImportedViaCredentialExchange = 6,
    /// Saved from a change password submission.
    ChangeSubmission = 7,
}

/// `PasswordForm::GenerationUploadStatus`: what has been sent to the Autofill
/// server about this form regarding password generation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GenerationUploadStatus {
    /// Nothing has been sent. The default.
    #[default]
    NoSignalSent,
    /// A positive signal has been sent.
    PositiveSignalSent,
    /// A negative signal has been sent.
    NegativeSignalSent,
}

/// `PasswordForm::Store`: the stores that hold a credential. The values are
/// bit flags, and `PROFILE_STORE | ACCOUNT_STORE` is a valid value, so the type
/// is a newtype and not an enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Store(i32);

impl Store {
    /// `Store::kNotSet`: the default value.
    pub const NOT_SET: Store = Store(0);
    /// `Store::kProfileStore`: the credential came from the profile storage.
    pub const PROFILE_STORE: Store = Store(1 << 0);
    /// `Store::kAccountStore`: the credential came from the Gaia-account storage.
    pub const ACCOUNT_STORE: Store = Store(1 << 1);

    /// `static_cast<int>(store)`.
    pub const fn to_int(self) -> i32 {
        self.0
    }
}

impl BitAnd for Store {
    type Output = Store;

    /// `operator&(PasswordForm::Store, PasswordForm::Store)`.
    fn bitand(self, rhs: Store) -> Store {
        Store(self.0 & rhs.0)
    }
}

impl BitOr for Store {
    type Output = Store;

    /// `operator|(PasswordForm::Store, PasswordForm::Store)`.
    fn bitor(self, rhs: Store) -> Store {
        Store(self.0 | rhs.0)
    }
}

/// `PasswordForm`: a login form, or a saved credential.
///
/// The Web Data database stores saved usernames and passwords with this
/// struct. The fields are described in the C++ header, which is the reference.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PasswordForm {
    /// The primary key of the password record in the logins database. Only set
    /// when the credential has been read from the login database.
    pub primary_key: Option<FormPrimaryKey>,
    /// Only the same scheme is matched and autofilled.
    pub scheme: Scheme,
    /// The "realm" for the sign-on. The signon_realm is the primary key used for
    /// retrieving data from the database, so it must not be empty.
    pub signon_realm: String,
    /// The URL of the form. The primary data used to match the form on a page.
    pub url: GURL,
    /// The action target of the form.
    pub action: GURL,
    /// The web realm affiliated with the Android application, if any.
    pub affiliated_web_realm: String,
    /// The display name of the Android application, if any.
    pub app_display_name: String,
    /// The icon URL of the Android application, if any.
    pub app_icon_url: GURL,
    /// The change password URL for a website on which this password is saved.
    pub change_password_url: GURL,
    /// The name of the submit button used. Optional.
    pub submit_element: Vec<u16>,
    /// The name of the username input element.
    pub username_element: Vec<u16>,
    /// The renderer id of the username input element. Not persisted.
    pub username_element_renderer_id: FieldRendererId,
    /// The username value, typically empty unless the site has implemented
    /// some form of autofill.
    pub username_value: Vec<u16>,
    /// The possible username values, for a dropdown. Optional.
    pub all_alternative_usernames: AlternativeElementVector,
    /// The possible password values, for a dropdown in the pending password
    /// state. Optional.
    pub all_alternative_passwords: AlternativeElementVector,
    /// True if `all_alternative_passwords` have autofilled value or its part.
    pub form_has_autofilled_value: bool,
    /// The name of the input element corresponding to the current password.
    pub password_element: Vec<u16>,
    /// The renderer id of the password input element. Not persisted.
    pub password_element_renderer_id: FieldRendererId,
    /// The current password. Must be non-empty for the forms that are persisted.
    pub password_value: PasswordString,
    /// The current keychain identifier where the password is stored. Only set
    /// on iOS.
    pub keychain_identifier: String,
    /// The name of the input element corresponding to the new password.
    pub new_password_element: Vec<u16>,
    /// The renderer id of the new password input element. Not persisted.
    pub new_password_element_renderer_id: FieldRendererId,
    /// The name of the confirmation password input element. Not persisted.
    pub confirmation_password_element: Vec<u16>,
    /// The renderer id of the confirmation password input element. Not persisted.
    pub confirmation_password_element_renderer_id: FieldRendererId,
    /// The new password. Optional, and not persisted.
    pub new_password_value: PasswordString,
    /// When the login was last used to log in to the site.
    pub date_last_used: Time,
    /// When the login was filled into a site.
    pub date_last_filled: Time,
    /// When the password value was last changed. Can be unset.
    pub date_password_modified: Time,
    /// When the login was saved by Chrome.
    pub date_created: Time,
    /// Whether the user opted to never remember passwords for this form.
    pub blocked_by_user: bool,
    /// The form type.
    pub r#type: Type,
    /// The number of times the username and password were used to authenticate
    /// the user in an HTML form.
    pub times_used_in_html_form: i32,
    /// The Autofill representation of this form.
    pub form_data: FormData,
    /// What information has been sent to the Autofill server about this form.
    pub generation_upload_status: GenerationUploadStatus,
    /// The user friendly name to show in the UI (Credential Management API).
    pub display_name: Vec<u16>,
    /// The URL of the credential's icon, to display in the UI.
    pub icon_url: GURL,
    /// The origin of the identity provider used for federated login.
    pub federation_origin: SchemeHostPort,
    /// If true, Chrome will not return this credential to a site without user
    /// interaction. Reset once the user selects the credential.
    pub skip_zero_click: bool,
    /// If true, this form was parsed using Autofill predictions.
    pub was_parsed_using_autofill_predictions: bool,
    /// Only set when the form was requested through `GetLogins()`.
    pub match_type: Option<MatchType>,
    /// The event that was taken as an indication that this form is being or has
    /// already been submitted. Not persisted.
    pub submission_event: SubmissionIndicatorEvent,
    /// True iff heuristics declined this form for normal use, and it can be used
    /// only with the fallback.
    pub only_for_fallback: bool,
    /// True iff the form may be filled with webauthn credentials from an active
    /// webauthn request.
    pub accepts_webauthn_credentials: bool,
    /// The stores that hold this form.
    pub in_store: Store,
    /// Hashes of the Gaia IDs of the users who do not want to move this password
    /// to their account.
    pub moving_blocked_for_list: Vec<GaiaIdHash>,
    /// The insecurity type of the credential, with its metadata.
    pub password_issues: BTreeMap<InsecureType, InsecurityMetadata>,
    /// Notes attached to the credential.
    pub notes: Vec<PasswordNote>,
    /// Email address of the last sync account this password was associated with.
    pub previously_associated_sync_account_email: String,
    /// For credentials shared by another user, the sender email.
    pub sender_email: Vec<u16>,
    /// The sender name, like `sender_email`.
    pub sender_name: Vec<u16>,
    /// The URL of the profile image of the password sender.
    pub sender_profile_image_url: GURL,
    /// The time when the password was received through password sharing.
    pub date_received: Time,
    /// Whether the user has been notified that they received this password.
    pub sharing_notification_displayed: bool,
    /// Whether the actor login was approved.
    pub actor_login_approved: bool,
}

/// The values of [`PasswordForm::unique_key`]: the signon realm, the URL, the
/// username element, the username value and the password element.
pub type PasswordFormUniqueKey<'a> = (&'a str, &'a GURL, &'a [u16], &'a [u16], &'a [u16]);

/// `PasswordFormUniqueKey(f)`. The unique key is (url, username_element,
/// username_value, password_element, signon_realm).
pub fn password_form_unique_key(form: &PasswordForm) -> PasswordFormUniqueKey<'_> {
    (
        form.signon_realm.as_str(),
        &form.url,
        form.username_element.as_slice(),
        form.username_value.as_slice(),
        form.password_element.as_slice(),
    )
}

/// `ArePasswordFormUniqueKeysEqual(left, right)`.
pub fn are_password_form_unique_keys_equal(left: &PasswordForm, right: &PasswordForm) -> bool {
    password_form_unique_key(left) == password_form_unique_key(right)
}

/// `ToString(PasswordForm::Store)`.
fn store_to_string(in_store: Store) -> &'static str {
    // It is possible that both flags are set for password forms in best matches.
    if in_store == (Store::PROFILE_STORE | Store::ACCOUNT_STORE) {
        return "Account and Profile Store";
    }
    if in_store == Store::NOT_SET {
        "Not Set"
    } else if in_store == Store::PROFILE_STORE {
        "Profile Store"
    } else if in_store == Store::ACCOUNT_STORE {
        "Account Store"
    } else {
        // Combinations of other bits have no name in the log, so they are
        // reported as unknown.
        "Unknown"
    }
}

/// `ToString(PasswordForm::Scheme)`.
fn scheme_to_string(scheme: Scheme) -> &'static str {
    match scheme {
        Scheme::Html => "HTML",
        Scheme::Basic => "Basic",
        Scheme::Digest => "Digest",
        Scheme::Other => "Other",
        Scheme::UsernameOnly => "UsernameOnly",
    }
}

/// `ToString(PasswordForm::Type)`.
fn type_to_string(form_type: Type) -> &'static str {
    match form_type {
        Type::FormSubmission => "Form Submission",
        Type::Generated => "Generated",
        Type::Api => "API",
        Type::ManuallyAdded => "Manually Added",
        Type::Imported => "Imported",
        Type::ReceivedViaSharing => "ReceivedViaSharing",
        Type::ImportedViaCredentialExchange => "ImportedViaCredentialExchange",
        Type::ChangeSubmission => "Saved with Change Submission",
    }
}

/// `ToString(PasswordForm::GenerationUploadStatus)`.
fn generation_upload_status_to_string(status: GenerationUploadStatus) -> &'static str {
    match status {
        GenerationUploadStatus::NoSignalSent => "No Signal Sent",
        GenerationUploadStatus::PositiveSignalSent => "Positive Signal Sent",
        GenerationUploadStatus::NegativeSignalSent => "Negative Signal Sent",
    }
}

/// `ToString(const T&)` for a form: the stream output of the `FormData`.
fn form_data_to_string(form: &FormData) -> String {
    print_form_data(form)
}

/// `ToString(InsecureType)`.
fn insecure_type_to_string(insecure_type: InsecureType) -> &'static str {
    match insecure_type {
        InsecureType::Leaked => "Leaked",
        InsecureType::Phished => "Phished",
        InsecureType::Weak => "Weak",
        InsecureType::Reused => "Reused",
    }
}

/// `AlternativeElementVectorToString`: each `value+name` pair, joined by ", ".
fn alternative_element_vector_to_string(value_element_pairs: &[AlternativeElement]) -> String {
    let pairs: Vec<String> = value_element_pairs
        .iter()
        .map(|pair| {
            format!(
                "{}+{}",
                utf16_to_string(&pair.value),
                utf16_to_string(&pair.name)
            )
        })
        .collect();
    pairs.join(", ")
}

/// `base::TimeToValue`: the microseconds since the Windows epoch, as a string.
fn time_to_value(time: Time) -> Value {
    Value::String(time.since_origin().in_micros().to_string())
}

/// `InSecondsFSinceUnixEpoch()`.
fn in_seconds_since_unix_epoch(time: Time) -> Value {
    Value::Double((time - Time::UNIX_EPOCH).in_secs_f64())
}

/// `NumberToString` of a renderer id, as the C++ log writes them.
fn id_string(id: FieldRendererId) -> Value {
    Value::String(id.value().to_string())
}

/// `url.possibly_invalid_spec()` as a string. GURL specs are ASCII.
fn spec_string(url: &GURL) -> Value {
    Value::String(String::from_utf8_lossy(url.possibly_invalid_spec()).into_owned())
}

/// Serializes a `PasswordForm` to a JSON object. Used only for logging.
fn password_form_to_json(form: &PasswordForm) -> Dict {
    let mut target = Dict::new();
    let mut set = |key: &str, value: Value| {
        target.insert(key.to_string(), value);
    };
    set(
        "primary_key",
        Value::String(match form.primary_key {
            Some(key) => key.value().to_string(),
            None => "PRIMARY KEY IS MISSING".to_string(),
        }),
    );
    set(
        "scheme",
        Value::String(scheme_to_string(form.scheme).to_string()),
    );
    set("signon_realm", Value::String(form.signon_realm.clone()));
    set(
        "match_type",
        Value::String(match form.match_type {
            Some(match_type) => match_type.to_int().to_string(),
            None => "MATCH TYPE IS MISSING".to_string(),
        }),
    );
    set("url", spec_string(&form.url));
    set("action", spec_string(&form.action));
    set(
        "submit_element",
        Value::String(utf16_to_string(&form.submit_element)),
    );
    set(
        "username_element",
        Value::String(utf16_to_string(&form.username_element)),
    );
    set(
        "username_element_renderer_id",
        id_string(form.username_element_renderer_id),
    );
    set(
        "username_value",
        Value::String(utf16_to_string(&form.username_value)),
    );
    set(
        "password_element",
        Value::String(utf16_to_string(&form.password_element)),
    );
    set(
        "password_value",
        Value::String(utf16_to_string(&form.password_value.value())),
    );
    set(
        "password_element_renderer_id",
        id_string(form.password_element_renderer_id),
    );
    set(
        "new_password_element",
        Value::String(utf16_to_string(&form.new_password_element)),
    );
    set(
        "new_password_element_renderer_id",
        id_string(form.new_password_element_renderer_id),
    );
    set(
        "new_password_value",
        Value::String(utf16_to_string(&form.new_password_value.value())),
    );
    set(
        "confirmation_password_element",
        Value::String(utf16_to_string(&form.confirmation_password_element)),
    );
    set(
        "confirmation_password_element_renderer_id",
        id_string(form.confirmation_password_element_renderer_id),
    );
    set(
        "all_alternative_usernames",
        Value::String(alternative_element_vector_to_string(
            &form.all_alternative_usernames,
        )),
    );
    set(
        "all_alternative_passwords",
        Value::String(alternative_element_vector_to_string(
            &form.all_alternative_passwords,
        )),
    );
    set("blocked_by_user", Value::Bool(form.blocked_by_user));
    set(
        "date_last_used",
        in_seconds_since_unix_epoch(form.date_last_used),
    );
    set(
        "date_last_filled",
        in_seconds_since_unix_epoch(form.date_last_filled),
    );
    set(
        "date_password_modified",
        in_seconds_since_unix_epoch(form.date_password_modified),
    );
    set(
        "date_created",
        in_seconds_since_unix_epoch(form.date_created),
    );
    set(
        "type",
        Value::String(type_to_string(form.r#type).to_string()),
    );
    set(
        "times_used_in_html_form",
        Value::Int(form.times_used_in_html_form),
    );
    set(
        "form_data",
        Value::String(form_data_to_string(&form.form_data)),
    );
    set(
        "generation_upload_status",
        Value::String(
            generation_upload_status_to_string(form.generation_upload_status).to_string(),
        ),
    );
    set(
        "display_name",
        Value::String(utf16_to_string(&form.display_name)),
    );
    set("icon_url", spec_string(&form.icon_url));
    set(
        "federation_origin",
        Value::String(String::from_utf8_lossy(&form.federation_origin.serialize()).into_owned()),
    );
    set("skip_next_zero_click", Value::Bool(form.skip_zero_click));
    set(
        "was_parsed_using_autofill_predictions",
        Value::Bool(form.was_parsed_using_autofill_predictions),
    );
    set(
        "affiliated_web_realm",
        Value::String(form.affiliated_web_realm.clone()),
    );
    set(
        "app_display_name",
        Value::String(form.app_display_name.clone()),
    );
    set("app_icon_url", spec_string(&form.app_icon_url));
    set(
        "change_password_url",
        spec_string(&form.change_password_url),
    );
    // Log only. The text is the Rust `Debug` name of the enum value, which is
    // not checked against the text that the C++ stream operator writes.
    set(
        "submission_event",
        Value::String(format!("{:?}", form.submission_event)),
    );
    set("only_for_fallback", Value::Bool(form.only_for_fallback));
    set(
        "is_gaia_with_skip_save_password_form",
        Value::Bool(form.form_data.is_gaia_with_skip_save_password_form()),
    );
    set(
        "in_store",
        Value::String(store_to_string(form.in_store).to_string()),
    );
    set(
        "form_has_autofilled_value",
        Value::Bool(form.form_has_autofilled_value),
    );
    set(
        "keychain_identifier",
        Value::String(form.keychain_identifier.clone()),
    );
    set(
        "accepts_webauthn_credentials",
        Value::Bool(form.accepts_webauthn_credentials),
    );

    let hashes: Vec<String> = form
        .moving_blocked_for_list
        .iter()
        .map(GaiaIdHash::to_base64)
        .collect();
    set("moving_blocked_for_list", Value::String(hashes.join(", ")));

    let password_issues: Vec<Value> = form
        .password_issues
        .iter()
        .map(|(insecure_type, metadata)| {
            let mut issue_value = Dict::new();
            issue_value.insert(
                "insecurity_type".to_string(),
                Value::String(insecure_type_to_string(*insecure_type).to_string()),
            );
            issue_value.insert(
                "create_time".to_string(),
                time_to_value(metadata.create_time),
            );
            issue_value.insert("is_muted".to_string(), Value::Bool(metadata.is_muted.0));
            Value::Dict(issue_value)
        })
        .collect();
    // The key has a trailing space in the C++ code. The log keeps it.
    set("password_issues ", Value::List(password_issues));

    let notes: Vec<Value> = form
        .notes
        .iter()
        .map(|note| {
            let mut note_dict = Dict::new();
            note_dict.insert(
                "unique_display_name".to_string(),
                Value::String(utf16_to_string(&note.unique_display_name)),
            );
            note_dict.insert(
                "value".to_string(),
                Value::String(utf16_to_string(&note.value)),
            );
            note_dict.insert("date_created".to_string(), time_to_value(note.date_created));
            note_dict.insert(
                "hide_by_default".to_string(),
                Value::Bool(note.hide_by_default),
            );
            Value::Dict(note_dict)
        })
        .collect();
    set("notes", Value::List(notes));

    set(
        "previously_associated_sync_account_email",
        Value::String(form.previously_associated_sync_account_email.clone()),
    );
    set(
        "sender_email",
        Value::String(utf16_to_string(&form.sender_email)),
    );
    set(
        "sender_name",
        Value::String(utf16_to_string(&form.sender_name)),
    );
    set(
        "sender_profile_image_url",
        spec_string(&form.sender_profile_image_url),
    );
    set("date_received", time_to_value(form.date_received));
    set(
        "sharing_notification_displayed",
        Value::Bool(form.sharing_notification_displayed),
    );
    set(
        "actor_login_approved",
        Value::Bool(form.actor_login_approved),
    );
    target
}

/// Returns the note with the given `unique_display_name`, if one exists.
fn get_note<'a>(
    notes: &'a [PasswordNote],
    unique_display_name: &[u16],
) -> Option<&'a PasswordNote> {
    notes
        .iter()
        .find(|note| note.unique_display_name.as_slice() == unique_display_name)
}

/// Updates the note with the given `unique_display_name`. A note that does not
/// exist is created. A note that was empty gets a new creation date.
fn set_note(
    notes: &mut Vec<PasswordNote>,
    unique_display_name: &[u16],
    new_note_value: &[u16],
    clock: &dyn Clock,
) {
    match notes
        .iter_mut()
        .find(|note| note.unique_display_name.as_slice() == unique_display_name)
    {
        // If the old note doesn't exist, the note is just created.
        None => notes.push(PasswordNote::new(
            unique_display_name.to_vec(),
            new_note_value.to_vec(),
            clock.now(),
            false,
        )),
        Some(note) => {
            // The note existed but was empty, so set date_created as well as the value.
            if note.value.is_empty() {
                note.date_created = clock.now();
            }
            note.value = new_note_value.to_vec();
        }
    }
}

/// Deletes the note with the given `unique_display_name`, if one exists.
fn delete_note(unique_display_name: &[u16], notes: &mut Vec<PasswordNote>) {
    if let Some(index) = notes
        .iter()
        .position(|note| note.unique_display_name.as_slice() == unique_display_name)
    {
        notes.remove(index);
    }
}

impl PasswordForm {
    /// `IsLikelyLoginForm()`: a username field and a password field, and no new
    /// password field.
    pub fn is_likely_login_form(&self) -> bool {
        self.has_username_element()
            && self.has_password_element()
            && !self.has_new_password_element()
    }

    /// `IsLikelySignupForm()`: a username field and a new password field, and
    /// no password field.
    pub fn is_likely_signup_form(&self) -> bool {
        self.has_new_password_element()
            && self.has_username_element()
            && !self.has_password_element()
    }

    /// `IsLikelyChangePasswordForm()`: a password field and a new password field.
    pub fn is_likely_change_password_form(&self) -> bool {
        self.has_new_password_element() && self.has_password_element()
    }

    /// `IsLikelyResetPasswordForm()`: a new password field, and neither a
    /// password field nor a username field.
    pub fn is_likely_reset_password_form(&self) -> bool {
        self.has_new_password_element()
            && !self.has_password_element()
            && !self.has_username_element()
    }

    /// `GetPasswordFormType()`: the classification of this form, from the
    /// heuristics of the `is_likely_*` functions.
    pub fn get_password_form_type(&self) -> PasswordFormType {
        if self.is_likely_login_form() {
            PasswordFormType::LoginForm
        } else if self.is_likely_signup_form() {
            PasswordFormType::SignupForm
        } else if self.is_likely_change_password_form() {
            PasswordFormType::ChangePasswordForm
        } else if self.is_likely_reset_password_form() {
            PasswordFormType::ResetPasswordForm
        } else if self.is_single_username() {
            PasswordFormType::SingleUsernameForm
        } else {
            PasswordFormType::NoPasswordForm
        }
    }

    /// `HasUsernameElement()`: the username renderer id is set.
    pub fn has_username_element(&self) -> bool {
        self.username_element_renderer_id.is_set()
    }

    /// `HasPasswordElement()`: the password renderer id is set.
    pub fn has_password_element(&self) -> bool {
        self.password_element_renderer_id.is_set()
    }

    /// `HasNewPasswordElement()`: the new password renderer id is set.
    pub fn has_new_password_element(&self) -> bool {
        self.new_password_element_renderer_id.is_set()
    }

    /// `IsFederatedCredential()`: the federation origin is set.
    pub fn is_federated_credential(&self) -> bool {
        self.federation_origin.is_valid()
    }

    /// `IsSingleUsername()`: a username field, and no password fields.
    pub fn is_single_username(&self) -> bool {
        self.has_username_element()
            && !self.has_password_element()
            && !self.has_new_password_element()
    }

    /// `IsUsingAccountStore()`.
    pub fn is_using_account_store(&self) -> bool {
        (self.in_store & Store::ACCOUNT_STORE) != Store::NOT_SET
    }

    /// `IsUsingProfileStore()`.
    pub fn is_using_profile_store(&self) -> bool {
        (self.in_store & Store::PROFILE_STORE) != Store::NOT_SET
    }

    /// `HasNonEmptyPasswordValue()`: the password or the new password is not empty.
    pub fn has_non_empty_password_value(&self) -> bool {
        !self.password_value.empty() || !self.new_password_value.empty()
    }

    /// `GetNoteWithEmptyUniqueDisplayName()`: the value of the note with an
    /// empty `unique_display_name`, or an empty string if none exists.
    pub fn get_note_with_empty_unique_display_name(&self) -> Vec<u16> {
        get_note(&self.notes, &[])
            .map(|note| note.value.clone())
            .unwrap_or_default()
    }

    /// `SetNoteWithEmptyUniqueDisplayName(new_note_value)`. `clock` gives the
    /// time for a new or an empty note.
    pub fn set_note_with_empty_unique_display_name(
        &mut self,
        new_note_value: &[u16],
        clock: &dyn Clock,
    ) {
        set_note(&mut self.notes, &[], new_note_value, clock);
    }

    /// `GetPasswordBackup()`: the value of the password change backup note, if it
    /// exists and is not empty.
    pub fn get_password_backup(&self) -> Option<Vec<u16>> {
        get_note(&self.notes, &to_u16(PASSWORD_CHANGE_BACKUP_NOTE_NAME))
            .filter(|note| !note.value.is_empty())
            .map(|note| note.value.clone())
    }

    /// `GetPasswordBackupDateCreated()`: the creation date of the password change
    /// backup note, if the note exists and is not empty.
    pub fn get_password_backup_date_created(&self) -> Option<Time> {
        get_note(&self.notes, &to_u16(PASSWORD_CHANGE_BACKUP_NOTE_NAME))
            .filter(|note| !note.value.is_empty())
            .map(|note| note.date_created)
    }

    /// `SetPasswordBackupNote(new_note_value)`. This always updates the creation
    /// time of the note to `clock.now()`.
    pub fn set_password_backup_note(&mut self, new_note_value: &[u16], clock: &dyn Clock) {
        let name = to_u16(PASSWORD_CHANGE_BACKUP_NOTE_NAME);
        match self
            .notes
            .iter_mut()
            .find(|note| note.unique_display_name == name)
        {
            Some(note) => {
                note.value = new_note_value.to_vec();
                note.date_created = clock.now();
            }
            None => self.notes.push(PasswordNote::new(
                name,
                new_note_value.to_vec(),
                clock.now(),
                false,
            )),
        }
    }

    /// `DeletePasswordBackupNote()`.
    pub fn delete_password_backup_note(&mut self) {
        delete_note(&to_u16(PASSWORD_CHANGE_BACKUP_NOTE_NAME), &mut self.notes);
    }
}

/// `operator<<(std::ostream&, PasswordForm::Scheme)`.
impl fmt::Display for Scheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(scheme_to_string(*self))
    }
}

/// `operator<<(std::ostream&, const PasswordForm&)`. The JSON is compact, not
/// pretty printed, and it leaves out the fields that have their default value.
impl fmt::Display for PasswordForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut form_json = password_form_to_json(self);

        // Serialize the default PasswordForm, and remove the values that are
        // equal to the default to make the result more concise.
        let default_form_json = password_form_to_json(&PasswordForm::default());
        for (key, default_value) in &default_form_json {
            if form_json.get(key) == Some(default_value) {
                form_json.remove(key);
            }
        }

        write!(f, "PasswordForm({})", Value::Dict(form_json).to_json())
    }
}

/// `operator<<(std::ostream&, PasswordForm* form)`: prints `&` and then the
/// form. A Rust reference cannot be null, so the form is passed by reference.
pub fn password_form_pointer_to_string(form: &PasswordForm) -> String {
    format!("&{form}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use chromium_base::time::{TestClock, TimeDelta};
    use components_password_manager_s1::browser::features::password_features::USE_PROCESS_BOUND_PASSWORD_STRING;

    /// `PasswordString` with the given feature state.
    fn password(text: &str, features: &FeatureList) -> PasswordString {
        PasswordString::with_features(to_u16(text), features)
    }

    /// Runs `body` for both states of `kUseProcessBoundPasswordString`, as the
    /// `TestWithParam<bool>` of the C++ test does.
    fn for_each_feature_state(body: impl Fn(&FeatureList)) {
        for enabled in [false, true] {
            let mut features = FeatureList::default();
            features.set_enabled(&USE_PROCESS_BOUND_PASSWORD_STRING, enabled);
            body(&features);
        }
    }

    // Unittests for small pieces of logic in `PasswordForm`.

    #[test]
    fn password_backup_note() {
        let clock = TestClock::default();
        let mut form = PasswordForm::default();

        form.set_password_backup_note(&to_u16("backuppassword"), &clock);

        assert_eq!(
            form.notes[0].unique_display_name,
            to_u16(PASSWORD_CHANGE_BACKUP_NOTE_NAME)
        );
        assert_eq!(form.get_password_backup(), Some(to_u16("backuppassword")));
        assert_eq!(form.get_password_backup_date_created(), Some(clock.now()));
    }

    #[test]
    fn empty_password_backup_note() {
        let clock = TestClock::default();
        let mut form = PasswordForm::default();

        form.set_password_backup_note(&[], &clock);

        assert_eq!(
            form.notes[0].unique_display_name,
            to_u16(PASSWORD_CHANGE_BACKUP_NOTE_NAME)
        );
        assert!(form.get_password_backup().is_none());
        assert!(form.get_password_backup_date_created().is_none());
    }

    #[test]
    fn delete_password_backup_note() {
        let clock = TestClock::default();
        let mut form = PasswordForm::default();
        form.set_password_backup_note(&to_u16("backuppassword"), &clock);
        assert_eq!(
            form.notes[0].unique_display_name,
            to_u16(PASSWORD_CHANGE_BACKUP_NOTE_NAME)
        );
        assert_eq!(form.get_password_backup(), Some(to_u16("backuppassword")));

        form.delete_password_backup_note();
        assert_eq!(form.notes.len(), 0);
        assert!(form.get_password_backup().is_none());
    }

    #[test]
    fn regular_note() {
        let clock = TestClock::default();
        let mut form = PasswordForm::default();

        form.set_note_with_empty_unique_display_name(&to_u16("test note"), &clock);

        assert_eq!(form.notes[0].unique_display_name, to_u16(""));
        assert_eq!(
            form.get_note_with_empty_unique_display_name(),
            to_u16("test note")
        );
    }

    #[test]
    fn mixed_notes() {
        let clock = TestClock::default();
        let mut form = PasswordForm::default();

        form.set_note_with_empty_unique_display_name(&to_u16("test note"), &clock);
        form.set_password_backup_note(&to_u16("backuppassword"), &clock);

        assert_eq!(
            form.get_note_with_empty_unique_display_name(),
            to_u16("test note")
        );
        assert_eq!(form.get_password_backup(), Some(to_u16("backuppassword")));
        assert_eq!(form.get_password_backup_date_created(), Some(clock.now()));
    }

    #[test]
    fn updates_existing_note() {
        let clock = TestClock::default();
        let mut form = PasswordForm::default();

        form.set_note_with_empty_unique_display_name(&to_u16("test note"), &clock);
        assert_eq!(
            form.get_note_with_empty_unique_display_name(),
            to_u16("test note")
        );

        form.set_note_with_empty_unique_display_name(&to_u16("updated note"), &clock);
        assert_eq!(
            form.get_note_with_empty_unique_display_name(),
            to_u16("updated note")
        );
    }

    #[test]
    fn set_password_backup_note_updates_date_created() {
        let clock = TestClock::default();
        let mut form = PasswordForm::default();

        form.set_password_backup_note(&to_u16("first"), &clock);
        let first_date = form.get_password_backup_date_created().unwrap_or_default();
        clock.advance(TimeDelta::from_secs(1));
        form.set_password_backup_note(&to_u16("second"), &clock);

        assert_eq!(form.get_password_backup_date_created(), Some(clock.now()));
        assert_eq!(first_date, clock.now() - TimeDelta::from_secs(1));
    }

    const PASSWORD: &str = "hunter2";
    const NEW_PASSWORD: &str = "correct horse battery staple";
    const OTHER_PASSWORD: &str = "a-completely-different-password";

    fn create_form_with_passwords(features: &FeatureList) -> PasswordForm {
        let mut form = PasswordForm {
            url: url_parse_s1::gurl("https://example.com/login"),
            signon_realm: "https://example.com/".to_string(),
            username_element: to_u16("username"),
            username_value: to_u16("user@example.com"),
            password_element: to_u16("password"),
            new_password_element: to_u16("new_password"),
            ..PasswordForm::default()
        };
        form.password_value = password(PASSWORD, features);
        form.new_password_value = password(NEW_PASSWORD, features);
        form
    }

    // `PasswordForm::password_value` and `new_password_value` are `PasswordString`
    // objects, so the copy, move and equality semantics are driven by that type.
    // Every case runs with both backings.

    #[test]
    fn copy_construction_preserves_passwords() {
        for_each_feature_state(|features| {
            let form = create_form_with_passwords(features);

            let copy = form.clone();

            // The copy decrypts to the same plaintext as the source, ...
            assert_eq!(copy.password_value, PASSWORD);
            assert_eq!(copy.new_password_value, NEW_PASSWORD);
            // ... and the source is left fully intact.
            assert_eq!(form.password_value, PASSWORD);
            assert_eq!(form.new_password_value, NEW_PASSWORD);
            assert_eq!(form, copy);
        });
    }

    #[test]
    fn copy_assignment_preserves_passwords() {
        for_each_feature_state(|features| {
            let form = create_form_with_passwords(features);
            let mut copy = PasswordForm::default();

            copy.clone_from(&form);

            assert_eq!(copy.password_value, PASSWORD);
            assert_eq!(copy.new_password_value, NEW_PASSWORD);
            assert_eq!(form.password_value, PASSWORD);
            assert_eq!(form.new_password_value, NEW_PASSWORD);
            assert_eq!(form, copy);
        });
    }

    // A copy owns its passwords outright. Mutating either side leaves the other
    // untouched.
    #[test]
    fn copies_own_independent_passwords() {
        for_each_feature_state(|features| {
            let mut form = create_form_with_passwords(features);
            let mut copy = form.clone();

            copy.password_value = password(OTHER_PASSWORD, features);
            copy.new_password_value.clear();

            assert_eq!(copy.password_value, OTHER_PASSWORD);
            assert!(copy.new_password_value.empty());
            assert_eq!(form.password_value, PASSWORD);
            assert_eq!(form.new_password_value, NEW_PASSWORD);
            assert_ne!(form, copy);

            // Mutating the source likewise leaves the copy alone.
            form.password_value.clear();
            assert!(form.password_value.empty());
            assert_eq!(copy.password_value, OTHER_PASSWORD);
        });
    }

    // Rust moves leave the source unusable, so the moved-from form is checked
    // through `std::mem::take`, which leaves a default form behind.
    #[test]
    fn move_construction_transfers_and_clears_source() {
        for_each_feature_state(|features| {
            let mut form = create_form_with_passwords(features);

            let moved = std::mem::take(&mut form);

            assert_eq!(moved.password_value, PASSWORD);
            assert_eq!(moved.new_password_value, NEW_PASSWORD);

            // The moved-from form must not keep the passwords alive.
            assert!(form.password_value.empty());
            assert_eq!(form.password_value.size(), 0);
            assert!(form.new_password_value.empty());
            assert_eq!(form.new_password_value.size(), 0);
        });
    }

    #[test]
    fn move_assignment_transfers_and_clears_source() {
        for_each_feature_state(|features| {
            let mut form = create_form_with_passwords(features);
            let mut moved = PasswordForm {
                password_value: password(OTHER_PASSWORD, features),
                ..PasswordForm::default()
            };

            // The assignment drops the old value of `moved`, which is returned here.
            let overwritten = std::mem::replace(&mut moved, std::mem::take(&mut form));

            assert_eq!(overwritten.password_value, OTHER_PASSWORD);
            assert_eq!(moved.password_value, PASSWORD);
            assert_eq!(moved.new_password_value, NEW_PASSWORD);

            assert!(form.password_value.empty());
            assert_eq!(form.password_value.size(), 0);
            assert!(form.new_password_value.empty());
            assert_eq!(form.new_password_value.size(), 0);
        });
    }

    // Moving out of a form and then reassigning it must give a form that is
    // indistinguishable from a freshly built one.
    #[test]
    fn moved_from_form_is_reusable() {
        for_each_feature_state(|features| {
            let mut form = create_form_with_passwords(features);
            let moved = std::mem::take(&mut form);

            form.password_value = password(OTHER_PASSWORD, features);

            assert_eq!(form.password_value, OTHER_PASSWORD);
            assert_eq!(
                form.password_value.size(),
                OTHER_PASSWORD.encode_utf16().count()
            );
            // The form that was moved into is unaffected by the reuse.
            assert_eq!(moved.password_value, PASSWORD);
        });
    }

    #[test]
    fn equality_holds_for_independently_built_forms() {
        for_each_feature_state(|features| {
            let form = create_form_with_passwords(features);
            let other = create_form_with_passwords(features);

            // Equality is defined on the plaintext, so two forms built separately
            // compare equal.
            assert_eq!(form, other);
        });
    }

    #[test]
    fn equality_holds_for_default_constructed_forms() {
        for_each_feature_state(|_features| {
            assert_eq!(PasswordForm::default(), PasswordForm::default());
        });
    }

    #[test]
    fn equality_distinguishes_password_value() {
        for_each_feature_state(|features| {
            let form = create_form_with_passwords(features);
            let mut other = create_form_with_passwords(features);

            other.password_value = password(OTHER_PASSWORD, features);

            assert_ne!(form, other);
        });
    }

    // Passwords of equal length take the full comparison path.
    #[test]
    fn equality_distinguishes_same_length_passwords() {
        for_each_feature_state(|features| {
            let form = create_form_with_passwords(features);
            let mut other = create_form_with_passwords(features);

            other.password_value = password("hunter3", features);
            assert_eq!(form.password_value.size(), other.password_value.size());

            assert_ne!(form, other);
        });
    }

    #[test]
    fn equality_distinguishes_new_password_value() {
        for_each_feature_state(|features| {
            let form = create_form_with_passwords(features);
            let mut other = create_form_with_passwords(features);

            other.new_password_value = password(OTHER_PASSWORD, features);

            assert_ne!(form, other);
        });
    }

    #[test]
    fn equality_distinguishes_empty_password() {
        for_each_feature_state(|features| {
            let form = create_form_with_passwords(features);
            let mut other = create_form_with_passwords(features);

            other.password_value.clear();

            assert_ne!(form, other);
            assert!(other.password_value.empty());
        });
    }
}
