// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/password_form_fill_data.h` and
//! `.cc`.
//!
//! The C++ `std::u16string` fields are `Vec<u16>`. The C++ `std::string` realm
//! is a `String`: it is the spec of a URL, which is ASCII.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::AutofillSuggestionTriggerSource;
use chromium_mojom::mojo::public::mojom::base::text_direction::TextDirection;
use components_autofill_s3::unique_ids::{FieldGlobalId, FieldRendererId, FormRendererId};
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::FormFieldData;
use ui_gfx_s2::geometry::rect_f::RectF;
use url_s2::gurl::GURL;

/// `ParsingResult`: the renderer ids of password related elements that the
/// form parser found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsingResult {
    pub username_renderer_id: FieldRendererId,
    pub password_renderer_id: FieldRendererId,
    pub new_password_renderer_id: FieldRendererId,
    pub confirm_password_renderer_id: FieldRendererId,
}

/// `PasswordAndMetadata`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordAndMetadata {
    pub username_value: Vec<u16>,
    pub password_value: Vec<u16>,
    pub backup_password_value: Option<Vec<u16>>,
    pub realm: String,
    pub uses_account_store: bool,
    /// Browser-only; not serialized over Mojo because grouped credentials are
    /// stripped before sending `PasswordFormFillData` to the renderer.
    pub is_grouped_affiliation: bool,
}

/// `TriggeringField`: a minimal struct that identifies a form field which
/// triggered a `PasswordSuggestionRequest`. It is a password or username field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TriggeringField {
    /// The unique renderer id of the field that the user has clicked.
    pub element_id: FieldGlobalId,
    /// Describes the way suggestion generation for this field was triggered.
    pub trigger_source: AutofillSuggestionTriggerSource,
    /// Direction of the text for the triggering field.
    pub text_direction: TextDirection,
    /// The value of the username field. Empty if the suggestion generation is
    /// triggered on a password field.
    pub typed_username: Vec<u16>,
    /// Whether the field is suitable to show webauthn credentials.
    pub show_webauthn_credentials: bool,
    /// Whether the field is suitable to show federated identity credentials.
    pub show_identity_credentials: bool,
    /// Location at which to display the popup.
    pub bounds: RectF,
}

impl TriggeringField {
    /// `TriggeringField(const FormFieldData& field, ...)`: the webauthn and
    /// webidentity flags come from the parsed autocomplete attribute.
    pub fn from_form_field(
        field: &FormFieldData,
        trigger_source: AutofillSuggestionTriggerSource,
        typed_username: Vec<u16>,
        bounds: RectF,
    ) -> Self {
        let parsed = field.parsed_autocomplete();
        Self::new(
            field.global_id(),
            trigger_source,
            field.text_direction(),
            typed_username,
            parsed.as_ref().is_some_and(|parsed| parsed.webauthn),
            parsed.as_ref().is_some_and(|parsed| parsed.webidentity),
            bounds,
        )
    }

    /// `TriggeringField(FieldGlobalId element_id, ...)`.
    pub fn new(
        element_id: FieldGlobalId,
        trigger_source: AutofillSuggestionTriggerSource,
        text_direction: TextDirection,
        typed_username: Vec<u16>,
        show_webauthn_credentials: bool,
        show_identity_credentials: bool,
        bounds: RectF,
    ) -> Self {
        Self {
            element_id,
            trigger_source,
            text_direction,
            typed_username,
            show_webauthn_credentials,
            show_identity_credentials,
            bounds,
        }
    }
}

/// `PasswordSuggestionRequest`: the structure that triggers password
/// suggestion generation.
#[derive(Clone, Debug)]
pub struct PasswordSuggestionRequest {
    /// Information to identify and locate the triggering field.
    pub field: TriggeringField,
    /// A web form extracted from the DOM that contains the triggering field.
    pub form_data: FormData,
    /// The username field in `form_data.fields`. Null if the form does not
    /// contain a username field.
    pub username_field_id: FieldGlobalId,
    /// The password field in `form_data.fields`. Null if the form does not
    /// contain a password field.
    pub password_field_id: FieldGlobalId,
}

impl PasswordSuggestionRequest {
    /// `PasswordSuggestionRequest(TriggeringField field, const FormData&, ...)`.
    pub fn new(
        field: TriggeringField,
        form_data: FormData,
        username_field_id: FieldGlobalId,
        password_field_id: FieldGlobalId,
    ) -> Self {
        Self {
            field,
            form_data,
            username_field_id,
            password_field_id,
        }
    }
}

/// `PasswordFormFillData`: the structure that is used for autofilling password
/// forms. The realms in it are set only when the password's realm differs from
/// the realm of the form that is being filled.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PasswordFormFillData {
    /// The unique renderer form id. Null if there is no form tag.
    pub form_renderer_id: FormRendererId,
    /// A URL consisting of the scheme, host, port and path; the rest is
    /// stripped.
    pub url: GURL,
    /// Identifiers of the username and password fields.
    pub username_element_renderer_id: FieldRendererId,
    pub password_element_renderer_id: FieldRendererId,
    /// The preferred credential. See `IsBetterMatch` for how it is selected.
    pub preferred_login: PasswordAndMetadata,
    /// Other matching username to `PasswordAndMetadata` pairs for the form.
    pub additional_logins: LoginCollection,
    /// Whether to wait for the user to enter a valid username before the
    /// password is autofilled.
    pub wait_for_username: bool,
    /// Fields that are banned from Password Manager filling suggestions.
    pub suggestion_banned_fields: Vec<FieldRendererId>,
    /// True if one or more credentials (for example, grouped-affiliation
    /// credentials) were intentionally omitted before sending this struct to
    /// the renderer. The renderer must then not suppress username-field
    /// suggestion requests by local prefix matching.
    pub has_omitted_credentials: bool,
}

/// `PasswordFormFillData::LoginCollection`.
pub type LoginCollection = Vec<PasswordAndMetadata>;

/// `MaybeClearPasswordValues()`: a sanitized copy of `data` that is safe to
/// send to the renderer. It clears or omits credential data that must not be
/// exposed before user interaction: passwords when page-load filling is not
/// allowed, and grouped-affiliation credentials.
pub fn maybe_clear_password_values(data: &PasswordFormFillData) -> PasswordFormFillData {
    let mut result = data.clone();
    // Grouped credentials belong to weakly affiliated domains and are never
    // autofilled on page load. They are stripped completely before crossing
    // IPC, so their usernames and realms are not exposed without user
    // interaction. The browser process keeps the unfiltered data.
    if result.preferred_login.is_grouped_affiliation {
        result.preferred_login = PasswordAndMetadata::default();
        // Force `wait_for_username`, so that the renderer never attempts
        // page-load filling with an empty `preferred_login`.
        result.wait_for_username = true;
        result.has_omitted_credentials = true;
    }
    let logins_before = result.additional_logins.len();
    result
        .additional_logins
        .retain(|credentials| !credentials.is_grouped_affiliation);
    result.has_omitted_credentials |= result.additional_logins.len() != logins_before;

    // If there is a username on the page (for example in a hidden field),
    // credentials from `additional_logins` could be used for filling on load.
    // So when filling on load is possible, neither the password field nor
    // `additional_logins` may be cleared.
    let no_fill_on_page_load =
        result.wait_for_username || !result.password_element_renderer_id.is_set();
    if no_fill_on_page_load {
        result.preferred_login.password_value.clear();
    }
    for credentials in &mut result.additional_logins {
        // The realm is set only for credentials that were initially associated
        // with a different domain. Such credentials are never filled on page
        // load and must not be passed to the renderer.
        if !credentials.realm.is_empty() || no_fill_on_page_load {
            credentials.password_value.clear();
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(password: &str, realm: &str, grouped: bool) -> PasswordAndMetadata {
        PasswordAndMetadata {
            username_value: "user".encode_utf16().collect(),
            password_value: password.encode_utf16().collect(),
            realm: realm.to_string(),
            is_grouped_affiliation: grouped,
            ..Default::default()
        }
    }

    fn data_with_password_field() -> PasswordFormFillData {
        PasswordFormFillData {
            password_element_renderer_id: FieldRendererId::new(7),
            preferred_login: login("preferred", "", false),
            ..Default::default()
        }
    }

    #[test]
    fn keeps_passwords_when_page_load_fill_is_allowed() {
        let mut data = data_with_password_field();
        data.additional_logins = vec![login("other", "", false)];
        let result = maybe_clear_password_values(&data);
        assert_eq!(result, data);
        assert!(!result.has_omitted_credentials);
    }

    #[test]
    fn clears_passwords_without_a_password_field() {
        let mut data = data_with_password_field();
        data.password_element_renderer_id = FieldRendererId::default();
        data.additional_logins = vec![login("other", "", false)];
        let result = maybe_clear_password_values(&data);
        assert!(result.preferred_login.password_value.is_empty());
        assert!(result.additional_logins[0].password_value.is_empty());
        assert_eq!(
            result.preferred_login.username_value,
            data.preferred_login.username_value
        );
        assert!(!result.wait_for_username);
    }

    #[test]
    fn clears_passwords_when_waiting_for_username() {
        let mut data = data_with_password_field();
        data.wait_for_username = true;
        data.additional_logins = vec![login("other", "", false)];
        let result = maybe_clear_password_values(&data);
        assert!(result.preferred_login.password_value.is_empty());
        assert!(result.additional_logins[0].password_value.is_empty());
    }

    #[test]
    fn clears_passwords_of_additional_logins_with_a_realm() {
        let mut data = data_with_password_field();
        data.additional_logins = vec![
            login("same", "", false),
            login("realm", "https://a.com", false),
        ];
        let result = maybe_clear_password_values(&data);
        assert_eq!(
            result.additional_logins[0].password_value,
            "same".encode_utf16().collect::<Vec<u16>>()
        );
        assert!(result.additional_logins[1].password_value.is_empty());
        assert!(!result.has_omitted_credentials);
    }

    #[test]
    fn grouped_preferred_login_is_replaced_and_forces_waiting() {
        let mut data = data_with_password_field();
        data.preferred_login = login("grouped", "https://b.com", true);
        let result = maybe_clear_password_values(&data);
        assert_eq!(result.preferred_login, PasswordAndMetadata::default());
        assert!(result.wait_for_username);
        assert!(result.has_omitted_credentials);
    }

    #[test]
    fn grouped_additional_logins_are_removed() {
        let mut data = data_with_password_field();
        data.additional_logins = vec![login("g", "https://c.com", true), login("kept", "", false)];
        let result = maybe_clear_password_values(&data);
        assert_eq!(result.additional_logins.len(), 1);
        assert_eq!(
            result.additional_logins[0].password_value,
            "kept".encode_utf16().collect::<Vec<u16>>()
        );
        assert!(result.has_omitted_credentials);
        // The input is not changed.
        assert_eq!(data.additional_logins.len(), 2);
    }
}
