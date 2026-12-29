// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_form_manager_for_ui.h`.
//!
//! `PasswordFormMetricsRecorder` (`password_form_metrics_recorder.h`) is not
//! ported in any crate yet, so the recorder is an associated type.

use components_password_manager_s1::browser::password_store::interactions_stats::InteractionsStats;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::browser::password_form::{PasswordForm, Store};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use url_s2::gurl::GURL;

use crate::password_manager_metrics_util::CredentialSourceType;

/// `password_manager::PasswordFormManagerForUI`: the interface that the UI
/// uses to save, update and block a form.
pub trait PasswordFormManagerForUI {
    /// `PasswordFormMetricsRecorder`, the recorder of the form that
    /// [`PasswordFormManagerForUI::get_metrics_recorder`] returns.
    type MetricsRecorder: ?Sized;

    fn get_url(&self) -> &GURL;

    fn get_best_matches(&self) -> &[StoredCredential];

    fn get_federated_matches(&self) -> &[StoredCredential];

    fn get_pending_credentials(&self) -> &PasswordForm;

    fn get_credential_source(&self) -> CredentialSourceType;

    /// `GetMetricsRecorder()`. The C++ pointer may be null, so this is an
    /// `Option`.
    fn get_metrics_recorder(&mut self) -> Option<&mut Self::MetricsRecorder>;

    fn get_interactions_stats(&self) -> &[InteractionsStats];

    fn get_insecure_credentials(&self) -> &[StoredCredential];

    fn is_blocklisted(&self) -> bool;

    fn is_fetch_completed(&self) -> bool;

    fn is_movable_to_account_store(&self) -> bool;

    fn save(&mut self);

    fn is_password_update(&self) -> bool;

    fn is_update_affecting_passwords_stored_in_the_google_account(&self) -> bool;

    /// `OnUpdateUsernameFromPrompt`. `new_username` is UTF-16.
    fn on_update_username_from_prompt(&mut self, new_username: &[u16]);

    fn on_update_password_from_prompt(&mut self, new_password: &PasswordString);

    fn on_nope_update_clicked(&mut self);

    fn on_never_clicked(&mut self);

    fn on_no_interaction(&mut self, is_update: bool);

    fn blocklist(&mut self);

    fn on_passwords_revealed(&mut self);

    fn move_credentials_to_account_store(&mut self);

    fn block_moving_credentials_to_account_store(&mut self);

    fn get_password_store_for_saving(&self, password_form: &PasswordForm) -> Store;
}
