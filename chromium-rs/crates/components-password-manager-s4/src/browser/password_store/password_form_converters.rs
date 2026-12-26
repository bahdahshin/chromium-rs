// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/password_form_converters.h`
//! and `password_form_converters.cc`.
//!
//! The C++ overloads that take a `StoredCredential&&` or a `const
//! StoredCredential&` are two functions here: [`to_password_form_owned`] moves
//! the fields out of the credential, [`to_password_form`] copies them. The
//! results are the same.

use crate::browser::password_form::PasswordForm;

use super::stored_credential::StoredCredential;

/// `ToPasswordForm(const StoredCredential& cred)`.
pub fn to_password_form(cred: &StoredCredential) -> PasswordForm {
    PasswordForm {
        primary_key: cred.primary_key,
        scheme: cred.scheme,
        signon_realm: cred.signon_realm.clone(),
        affiliated_web_realm: cred.affiliated_web_realm.clone(),
        url: cred.url.clone(),
        action: cred.action.clone(),
        federation_origin: cred.federation_origin.clone(),
        change_password_url: cred.change_password_url.clone(),
        submit_element: cred.submit_element.clone(),
        username_element: cred.username_element.clone(),
        password_element: cred.password_element.clone(),
        username_value: cred.username_value.clone(),
        password_value: cred.password_value.clone(),
        all_alternative_usernames: cred.all_alternative_usernames.clone(),
        date_created: cred.date_created,
        date_last_used: cred.date_last_used,
        date_last_filled: cred.date_last_filled,
        date_password_modified: cred.date_password_modified,
        date_received: cred.date_received,
        blocked_by_user: cred.blocked_by_user,
        r#type: cred.r#type,
        times_used_in_html_form: cred.times_used_in_html_form,
        display_name: cred.display_name.clone(),
        icon_url: cred.icon_url.clone(),
        skip_zero_click: cred.skip_zero_click,
        generation_upload_status: cred.generation_upload_status,
        in_store: cred.in_store,
        moving_blocked_for_list: cred.moving_blocked_for_list.clone(),
        password_issues: cred.password_issues.clone(),
        notes: cred.notes.clone(),
        form_data: cred.form_data.clone(),
        keychain_identifier: cred.keychain_identifier.clone(),
        sender_email: cred.sender_email.clone(),
        sender_name: cred.sender_name.clone(),
        sharing_notification_displayed: cred.sharing_notification_displayed,
        sender_profile_image_url: cred.sender_profile_image_url.clone(),
        actor_login_approved: cred.actor_login_approved,
        app_display_name: cred.app_display_name.clone(),
        app_icon_url: cred.app_icon_url.clone(),
        previously_associated_sync_account_email: cred
            .previously_associated_sync_account_email
            .clone(),
        match_type: cred.match_type,
        ..PasswordForm::default()
    }
}

/// `ToPasswordForm(StoredCredential&& cred)`: moves the fields out of `cred`.
pub fn to_password_form_owned(cred: StoredCredential) -> PasswordForm {
    PasswordForm {
        primary_key: cred.primary_key,
        scheme: cred.scheme,
        signon_realm: cred.signon_realm,
        affiliated_web_realm: cred.affiliated_web_realm,
        url: cred.url,
        action: cred.action,
        federation_origin: cred.federation_origin,
        change_password_url: cred.change_password_url,
        submit_element: cred.submit_element,
        username_element: cred.username_element,
        password_element: cred.password_element,
        username_value: cred.username_value,
        password_value: cred.password_value,
        all_alternative_usernames: cred.all_alternative_usernames,
        date_created: cred.date_created,
        date_last_used: cred.date_last_used,
        date_last_filled: cred.date_last_filled,
        date_password_modified: cred.date_password_modified,
        date_received: cred.date_received,
        blocked_by_user: cred.blocked_by_user,
        r#type: cred.r#type,
        times_used_in_html_form: cred.times_used_in_html_form,
        display_name: cred.display_name,
        icon_url: cred.icon_url,
        skip_zero_click: cred.skip_zero_click,
        generation_upload_status: cred.generation_upload_status,
        in_store: cred.in_store,
        moving_blocked_for_list: cred.moving_blocked_for_list,
        password_issues: cred.password_issues,
        notes: cred.notes,
        form_data: cred.form_data,
        keychain_identifier: cred.keychain_identifier,
        sender_email: cred.sender_email,
        sender_name: cred.sender_name,
        sharing_notification_displayed: cred.sharing_notification_displayed,
        sender_profile_image_url: cred.sender_profile_image_url,
        actor_login_approved: cred.actor_login_approved,
        app_display_name: cred.app_display_name,
        app_icon_url: cred.app_icon_url,
        previously_associated_sync_account_email: cred.previously_associated_sync_account_email,
        match_type: cred.match_type,
        ..PasswordForm::default()
    }
}

/// `FromPasswordForm(PasswordForm form)`: moves the fields out of `form`.
pub fn from_password_form(form: PasswordForm) -> StoredCredential {
    StoredCredential {
        primary_key: form.primary_key,
        scheme: form.scheme,
        signon_realm: form.signon_realm,
        affiliated_web_realm: form.affiliated_web_realm,
        url: form.url,
        action: form.action,
        federation_origin: form.federation_origin,
        change_password_url: form.change_password_url,
        submit_element: form.submit_element,
        username_element: form.username_element,
        password_element: form.password_element,
        username_value: form.username_value,
        password_value: form.password_value,
        all_alternative_usernames: form.all_alternative_usernames,
        date_created: form.date_created,
        date_last_used: form.date_last_used,
        date_last_filled: form.date_last_filled,
        date_password_modified: form.date_password_modified,
        date_received: form.date_received,
        blocked_by_user: form.blocked_by_user,
        r#type: form.r#type,
        times_used_in_html_form: form.times_used_in_html_form,
        display_name: form.display_name,
        icon_url: form.icon_url,
        skip_zero_click: form.skip_zero_click,
        generation_upload_status: form.generation_upload_status,
        in_store: form.in_store,
        moving_blocked_for_list: form.moving_blocked_for_list,
        password_issues: form.password_issues,
        notes: form.notes,
        form_data: form.form_data,
        keychain_identifier: form.keychain_identifier,
        sender_email: form.sender_email,
        sender_name: form.sender_name,
        sharing_notification_displayed: form.sharing_notification_displayed,
        sender_profile_image_url: form.sender_profile_image_url,
        actor_login_approved: form.actor_login_approved,
        app_display_name: form.app_display_name,
        app_icon_url: form.app_icon_url,
        previously_associated_sync_account_email: form.previously_associated_sync_account_email,
        match_type: form.match_type,
    }
}

/// `CloneStoredCredential(const StoredCredential& cred)`.
pub fn clone_stored_credential(cred: &StoredCredential) -> StoredCredential {
    from_password_form(to_password_form(cred))
}

/// `ToPasswordForms(std::vector<StoredCredential>&&)`.
pub fn to_password_forms(credentials: Vec<StoredCredential>) -> Vec<PasswordForm> {
    credentials
        .into_iter()
        .map(to_password_form_owned)
        .collect()
}

/// `ToPasswordForms(const std::vector<StoredCredential>&)`.
pub fn to_password_forms_from_slice(credentials: &[StoredCredential]) -> Vec<PasswordForm> {
    credentials.iter().map(to_password_form).collect()
}

/// `FromPasswordForms(std::vector<PasswordForm> forms)`.
pub fn from_password_forms(forms: Vec<PasswordForm>) -> Vec<StoredCredential> {
    forms.into_iter().map(from_password_form).collect()
}

/// `operator==(const StoredCredential&, const PasswordForm&)`, for the unit tests.
impl PartialEq<PasswordForm> for StoredCredential {
    fn eq(&self, rhs: &PasswordForm) -> bool {
        to_password_form(self) == *rhs
    }
}

/// `operator==(const PasswordForm&, const StoredCredential&)`, for the unit tests.
impl PartialEq<StoredCredential> for PasswordForm {
    fn eq(&self, rhs: &StoredCredential) -> bool {
        *self == to_password_form(rhs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::affiliations::match_type::MatchType;
    use crate::browser::password_form::{
        to_u16, AlternativeElement, FormPrimaryKey, GenerationUploadStatus, InsecureType,
        InsecurityMetadata, PasswordNote, Scheme, Store, Type,
    };
    use chromium_base::time::Time;
    use components_autofill_s8::form_data::FormData;
    use components_password_manager_s1::browser::password_string::PasswordString;
    use components_signin_s1::gaia_id_hash::GaiaIdHash;
    use crypto_s1::reference::ReferencePrimitives;
    use google_apis_gaia_s1::gaia_id::GaiaId;
    use url_parse_s1::{gurl, Url};
    use url_s3::scheme_host_port::SchemeHostPort;

    fn create_full_password_form() -> PasswordForm {
        let mut form = PasswordForm {
            primary_key: Some(FormPrimaryKey::new(1)),
            scheme: Scheme::Html,
            signon_realm: "https://example.com".to_string(),
            url: gurl("https://example.com/login"),
            action: gurl("https://example.com/submit"),
            federation_origin: SchemeHostPort::from_gurl(&Url::default(), &gurl("https://idp.com")),
            submit_element: to_u16("submit"),
            username_element: to_u16("username"),
            password_element: to_u16("password"),
            username_value: to_u16("user"),
            password_value: PasswordString::new(to_u16("pass")),
            all_alternative_usernames: vec![AlternativeElement::from_value(to_u16("alt_user"))],
            date_created: Time::from_time_t(100),
            date_last_used: Time::from_time_t(200),
            date_last_filled: Time::from_time_t(300),
            date_password_modified: Time::from_time_t(400),
            date_received: Time::from_time_t(500),
            blocked_by_user: true,
            r#type: Type::FormSubmission,
            times_used_in_html_form: 5,
            display_name: to_u16("Display Name"),
            icon_url: gurl("https://example.com/icon.png"),
            skip_zero_click: true,
            generation_upload_status: GenerationUploadStatus::PositiveSignalSent,
            in_store: Store::ACCOUNT_STORE,
            moving_blocked_for_list: vec![GaiaIdHash::from_gaia_id(
                &ReferencePrimitives,
                &GaiaId::new("gaia_id".to_string()),
            )],
            notes: vec![PasswordNote::with_value(
                to_u16("note"),
                Time::from_time_t(600),
            )],
            keychain_identifier: "keychain_id".to_string(),
            sender_email: to_u16("sender@example.com"),
            sender_name: to_u16("Sender Name"),
            sharing_notification_displayed: true,
            sender_profile_image_url: gurl("https://example.com/sender.png"),
            actor_login_approved: true,
            app_display_name: "App Display Name".to_string(),
            app_icon_url: gurl("https://example.com/app_icon.png"),
            previously_associated_sync_account_email: "test@gmail.com".to_string(),
            match_type: Some(MatchType::AFFILIATED),
            ..PasswordForm::default()
        };
        form.password_issues
            .insert(InsecureType::Leaked, InsecurityMetadata::default());
        let mut form_data = FormData::new();
        form_data.set_name(to_u16("form_name"));
        form_data.set_url(gurl("https://example.com/form"));
        form.form_data = form_data;
        form
    }

    fn create_full_stored_credential() -> StoredCredential {
        let mut cred = StoredCredential {
            primary_key: Some(FormPrimaryKey::new(1)),
            scheme: Scheme::Html,
            signon_realm: "https://example.com".to_string(),
            url: gurl("https://example.com/login"),
            action: gurl("https://example.com/submit"),
            federation_origin: SchemeHostPort::from_gurl(&Url::default(), &gurl("https://idp.com")),
            submit_element: to_u16("submit"),
            username_element: to_u16("username"),
            password_element: to_u16("password"),
            username_value: to_u16("user"),
            password_value: PasswordString::new(to_u16("pass")),
            all_alternative_usernames: vec![AlternativeElement::from_value(to_u16("alt_user"))],
            date_created: Time::from_time_t(100),
            date_last_used: Time::from_time_t(200),
            date_last_filled: Time::from_time_t(300),
            date_password_modified: Time::from_time_t(400),
            date_received: Time::from_time_t(500),
            blocked_by_user: true,
            r#type: Type::FormSubmission,
            times_used_in_html_form: 5,
            display_name: to_u16("Display Name"),
            icon_url: gurl("https://example.com/icon.png"),
            skip_zero_click: true,
            generation_upload_status: GenerationUploadStatus::PositiveSignalSent,
            in_store: Store::ACCOUNT_STORE,
            moving_blocked_for_list: vec![GaiaIdHash::from_gaia_id(
                &ReferencePrimitives,
                &GaiaId::new("gaia_id".to_string()),
            )],
            notes: vec![PasswordNote::with_value(
                to_u16("note"),
                Time::from_time_t(600),
            )],
            keychain_identifier: "keychain_id".to_string(),
            sender_email: to_u16("sender@example.com"),
            sender_name: to_u16("Sender Name"),
            sharing_notification_displayed: true,
            sender_profile_image_url: gurl("https://example.com/sender.png"),
            actor_login_approved: true,
            app_display_name: "App Display Name".to_string(),
            app_icon_url: gurl("https://example.com/app_icon.png"),
            previously_associated_sync_account_email: "test@gmail.com".to_string(),
            match_type: Some(MatchType::AFFILIATED),
            ..StoredCredential::default()
        };
        cred.password_issues
            .insert(InsecureType::Leaked, InsecurityMetadata::default());
        let mut form_data = FormData::new();
        form_data.set_name(to_u16("form_name"));
        form_data.set_url(gurl("https://example.com/form"));
        cred.form_data = form_data;
        cred
    }

    /// `ExpectEqual(form, cred)`: every field that the converters copy.
    fn expect_equal(form: &PasswordForm, cred: &StoredCredential) {
        assert_eq!(form.primary_key, cred.primary_key);
        assert_eq!(form.scheme, cred.scheme);
        assert_eq!(form.signon_realm, cred.signon_realm);
        assert_eq!(form.url, cred.url);
        assert_eq!(form.action, cred.action);
        assert_eq!(form.federation_origin, cred.federation_origin);
        assert_eq!(form.submit_element, cred.submit_element);
        assert_eq!(form.username_element, cred.username_element);
        assert_eq!(form.password_element, cred.password_element);
        assert_eq!(form.username_value, cred.username_value);
        assert_eq!(form.password_value, cred.password_value);
        assert_eq!(
            form.all_alternative_usernames,
            cred.all_alternative_usernames
        );
        assert_eq!(form.date_created, cred.date_created);
        assert_eq!(form.date_last_used, cred.date_last_used);
        assert_eq!(form.date_last_filled, cred.date_last_filled);
        assert_eq!(form.date_password_modified, cred.date_password_modified);
        assert_eq!(form.date_received, cred.date_received);
        assert_eq!(form.blocked_by_user, cred.blocked_by_user);
        assert_eq!(form.r#type, cred.r#type);
        assert_eq!(form.times_used_in_html_form, cred.times_used_in_html_form);
        assert_eq!(form.display_name, cred.display_name);
        assert_eq!(form.icon_url, cred.icon_url);
        assert_eq!(form.skip_zero_click, cred.skip_zero_click);
        assert_eq!(form.generation_upload_status, cred.generation_upload_status);
        assert_eq!(form.in_store, cred.in_store);
        assert_eq!(form.moving_blocked_for_list, cred.moving_blocked_for_list);
        assert_eq!(form.password_issues, cred.password_issues);
        assert_eq!(form.notes, cred.notes);
        assert_eq!(form.form_data.name(), cred.form_data.name());
        assert_eq!(form.form_data.url(), cred.form_data.url());
        assert_eq!(form.keychain_identifier, cred.keychain_identifier);
        assert_eq!(form.sender_email, cred.sender_email);
        assert_eq!(form.sender_name, cred.sender_name);
        assert_eq!(
            form.sharing_notification_displayed,
            cred.sharing_notification_displayed
        );
        assert_eq!(form.sender_profile_image_url, cred.sender_profile_image_url);
        assert_eq!(form.actor_login_approved, cred.actor_login_approved);
        assert_eq!(form.app_display_name, cred.app_display_name);
        assert_eq!(form.app_icon_url, cred.app_icon_url);
        assert_eq!(
            form.previously_associated_sync_account_email,
            cred.previously_associated_sync_account_email
        );
        assert_eq!(form.match_type, cred.match_type);
    }

    #[test]
    fn to_password_form_all_fields() {
        let cred = create_full_stored_credential();
        let form = to_password_form(&cred);
        expect_equal(&form, &cred);
    }

    #[test]
    fn to_password_form_defaults() {
        let cred = StoredCredential::default();
        let form = to_password_form(&cred);
        expect_equal(&form, &cred);
    }

    #[test]
    fn from_password_form_all_fields() {
        let form = create_full_password_form();
        let cred = from_password_form(form.clone());
        expect_equal(&form, &cred);
    }

    #[test]
    fn from_password_form_defaults() {
        let form = PasswordForm::default();
        let cred = from_password_form(form.clone());
        expect_equal(&form, &cred);
    }

    #[test]
    fn owned_and_borrowed_conversions_agree() {
        let cred = create_full_stored_credential();
        let borrowed = to_password_form(&cred);
        let owned = to_password_form_owned(create_full_stored_credential());
        assert_eq!(borrowed, owned);
        assert_eq!(cred, borrowed);
        assert_eq!(borrowed, cred);
    }
}
