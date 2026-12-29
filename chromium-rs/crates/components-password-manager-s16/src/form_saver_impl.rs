// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/form_saver_impl.h` and `.cc`.
//!
//! The C++ `base::Time::Now()` is the `clock` of [`FormSaverEnv`], and the
//! global URL parser, IDNA support and public suffix list are the parts of
//! the same environment, so that the C++ constructor argument (the store)
//! stays the first argument.

use std::rc::Rc;

use chromium_base::time::Clock;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::FormFieldData;
use components_password_manager_s4::browser::password_form::are_password_form_unique_keys_equal;
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::from_password_form;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    OnceClosure, PasswordStoreInterface,
};
use components_password_manager_s8::password_manager_util::{
    get_match_type_of_form, make_normalized_blocklisted_form, GetLoginMatchType,
};
use components_regional_capabilities_s1::affiliation_utils::is_valid_android_facet_uri;
use components_regional_capabilities_s1::url_env::UrlEnv;
use net_base_s1::registry_controlled_domain::SuffixSet;
use third_party_api::icu::Idna;
use url_s3::origin::Origin;

use components_password_manager_s5::form_saver::FormSaver;

/// What `FormSaverImpl` gets from the global state of the C++ code: the URL
/// parser and IDNA support, the public suffix list, and the clock of
/// `base::Time::Now()`.
#[derive(Clone)]
pub struct FormSaverEnv {
    /// Converts host names outside ASCII.
    pub idna: Rc<dyn Idna>,
    /// The public suffix list.
    pub suffixes: Rc<dyn SuffixSet>,
    /// The source of the times that the saved forms get.
    pub clock: Rc<dyn Clock>,
}

/// Removes all information from `form` that is not required for signature
/// calculation.
fn sanitize_form_data(form: &mut FormData) {
    form.set_main_frame_origin(Origin::default());
    let mut fields: Vec<FormFieldData> = form.extract_fields();
    for field in &mut fields {
        field.set_label(Default::default());
        field.set_value(Default::default());
        field.set_autocomplete_attribute(Default::default());
        field.set_options(Default::default());
        field.set_pattern(Default::default());
        field.set_placeholder(Default::default());
        field.set_css_classes(Default::default());
        field.set_id_attribute(Default::default());
        field.set_name_attribute(Default::default());
    }
    form.set_fields(fields);
}

/// The production code implementation of `FormSaver`.
///
/// The store is shared through `Rc`, because `clone_saver` returns an owned
/// saver. It must outlive the savers, as in C++.
pub struct FormSaverImpl {
    /// Cached pointer to the `PasswordStoreInterface`.
    store: Rc<dyn PasswordStoreInterface>,
    env: FormSaverEnv,
}

/// Runs the no-op completion of a store call, as `base::DoNothing()` does.
fn do_nothing() -> OnceClosure {
    Box::new(|| {})
}

impl FormSaverImpl {
    /// `FormSaverImpl(store)`.
    pub fn new(store: Rc<dyn PasswordStoreInterface>, env: FormSaverEnv) -> Self {
        Self { store, env }
    }

    /// `PostProcessMatches`: cleans up `matches` after `pending` was pushed to
    /// the store.
    fn post_process_matches(
        &self,
        pending: &PasswordForm,
        matches: &[&PasswordForm],
        old_password: &[u16],
    ) {
        debug_assert!(!pending.blocked_by_user);
        let clock: &dyn Clock = &*self.env.clock;
        let idna: &dyn Idna = &*self.env.idna;
        let suffixes: &dyn SuffixSet = &*self.env.suffixes;
        let uenv = UrlEnv::new(idna, suffixes);

        // Update existing matches in the password store.
        for &match_form in matches {
            if match_form.is_federated_credential()
                || are_password_form_unique_keys_equal(pending, match_form)
            {
                continue;
            }
            let match_type = get_match_type_of_form(match_form);
            // Matches that are only grouped (not also PSL or affiliated) belong
            // to other domains and must not be modified or removed when saving
            // a credential for the current site.
            if match_type == GetLoginMatchType::Grouped {
                continue;
            }
            // Delete obsolete empty username credentials.
            let same_password = match_form.password_value == pending.password_value;
            let username_was_added =
                match_form.username_value.is_empty() && !pending.username_value.is_empty();
            let is_affiliated_android_match = match_type == GetLoginMatchType::Affiliated
                && is_valid_android_facet_uri(&uenv, match_form.signon_realm.as_bytes());
            // Upstream note (crbug.com/40262259): include affiliated website matches when
            // Android supports them.
            if same_password
                && username_was_added
                && (match_type == GetLoginMatchType::Exact || is_affiliated_android_match)
            {
                self.store
                    .remove_login(&from_password_form(match_form.clone()));
                continue;
            }
            let same_username = match_form.username_value == pending.username_value;
            if same_username {
                // Maybe update the password value.
                let form_has_old_password = match_form.password_value == *old_password;
                if form_has_old_password {
                    let mut form_to_update = match_form.clone();
                    form_to_update.password_value = pending.password_value.clone();
                    form_to_update.date_password_modified = clock.now();
                    let backup_password = pending.get_password_backup();
                    match backup_password {
                        Some(backup) => {
                            form_to_update.set_password_backup_note(&backup, clock);
                        }
                        None => {
                            // Since the old password was updated and there is no
                            // new backup password, the backup password is now
                            // obsolete.
                            form_to_update.delete_password_backup_note();
                        }
                    }
                    form_to_update.actor_login_approved |= pending.actor_login_approved;
                    sanitize_form_data(&mut form_to_update.form_data);
                    self.store
                        .update_login(from_password_form(form_to_update), do_nothing());
                }
            }
        }
    }
}

impl FormSaver for FormSaverImpl {
    fn blocklist(&mut self, digest: PasswordFormDigest) -> PasswordForm {
        let idna: &dyn Idna = &*self.env.idna;
        let suffixes: &dyn SuffixSet = &*self.env.suffixes;
        let uenv = UrlEnv::new(idna, suffixes);
        let mut blocklisted = make_normalized_blocklisted_form(digest, &uenv);
        blocklisted.date_created = self.env.clock.now();
        self.store
            .add_login(from_password_form(blocklisted.clone()), do_nothing());
        blocklisted
    }

    fn unblocklist(&mut self, digest: &PasswordFormDigest) {
        self.store.unblocklist(digest, None);
    }

    fn save(&mut self, mut pending: PasswordForm, matches: &[&PasswordForm], old_password: &[u16]) {
        sanitize_form_data(&mut pending.form_data);
        pending.date_password_modified = self.env.clock.now();
        self.store
            .add_login(from_password_form(pending.clone()), do_nothing());
        // Update existing matches in the password store.
        self.post_process_matches(&pending, matches, old_password);
    }

    fn update(
        &mut self,
        mut pending: PasswordForm,
        matches: &[&PasswordForm],
        old_password: &[u16],
    ) {
        sanitize_form_data(&mut pending.form_data);
        if pending.password_value != *old_password {
            pending.date_password_modified = self.env.clock.now();
        }
        self.store
            .update_login(from_password_form(pending.clone()), do_nothing());
        // Update existing matches in the password store.
        self.post_process_matches(&pending, matches, old_password);
    }

    fn update_without_post_processing(&mut self, mut pending: PasswordForm) {
        sanitize_form_data(&mut pending.form_data);
        self.store
            .update_login(from_password_form(pending), do_nothing());
    }

    fn update_replace(
        &mut self,
        mut pending: PasswordForm,
        matches: &[&PasswordForm],
        old_password: &[u16],
        old_unique_key: &PasswordForm,
    ) {
        sanitize_form_data(&mut pending.form_data);
        pending.date_password_modified = self.env.clock.now();
        self.store.update_login_with_primary_key(
            from_password_form(pending.clone()),
            &from_password_form(old_unique_key.clone()),
            do_nothing(),
        );
        // Update existing matches in the password store.
        self.post_process_matches(&pending, matches, old_password);
    }

    fn remove(&mut self, form: &PasswordForm) {
        self.store.remove_login(&from_password_form(form.clone()));
    }

    fn clone_saver(&mut self) -> Box<dyn FormSaver> {
        Box::new(FormSaverImpl {
            store: Rc::clone(&self.store),
            env: self.env.clone(),
        })
    }
}

#[cfg(test)]
mod tests;
