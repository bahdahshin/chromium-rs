// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_reuse_manager.h`.
//!
//! The header only declares the interface. The class is implemented elsewhere,
//! so this file holds the trait and the observer trait.

use std::rc::Rc;

use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s2::browser::hash_password_manager::HashPasswordManager;
use components_password_manager_s2::browser::password_hash_data::PasswordHashData;
use components_password_manager_s3::password_reuse_manager_signin_notifier::PasswordReuseManagerSigninNotifier;
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s5::password_manager_metrics_util::GaiaPasswordHashChange;
use components_password_manager_s5::shared_preferences_delegate::SharedPreferencesDelegate;
use components_prefs_s2::pref_service::PrefService;

use crate::password_reuse_detector::{MatchingReusedCredential, PasswordReuseDetector};
use components_password_manager_s3::password_reuse_detector_consumer::PasswordReuseDetectorConsumer;

/// `signin::IdentityManager`. The class is in no crate. The header only passes
/// the pointer through, so this trait names the parameter, and has no method
/// that this file calls.
pub trait IdentityManager {}

/// `PasswordManagerClient`. The class is in no crate. The header only passes
/// the pointer through, so this trait names the parameter, and has no method
/// that this file calls.
pub trait PasswordManagerClient {}

/// `PasswordReuseManager::Observer`.
pub trait PasswordReuseManagerObserver {
    /// `HashPasswordManagerAvailable`.
    fn hash_password_manager_available(&self, hash_password_manager: &HashPasswordManager<'_>);

    /// `HashPasswordStateMaybeChanged`. The hash password data list might have
    /// changed.
    fn hash_password_state_maybe_changed(
        &self,
        username: &str,
        hash_password_manager: &HashPasswordManager<'_>,
    );
}

/// `PasswordReuseManager`. A keyed service that owns the password reuse
/// detector and the hashes of the passwords. Its methods are called on the UI
/// thread.
pub trait PasswordReuseManager: KeyedService {
    /// Initialises the manager. Always call this on the UI thread.
    #[allow(clippy::too_many_arguments)]
    fn init(
        &mut self,
        prefs: &PrefService,
        local_prefs: &PrefService,
        profile_store: &dyn PasswordStoreInterface,
        account_store: Option<&dyn PasswordStoreInterface>,
        password_reuse_detector: Box<dyn PasswordReuseDetector>,
        identity_manager: Option<&dyn IdentityManager>,
        shared_pref_delegate: Option<Box<dyn SharedPreferencesDelegate>>,
    );

    /// Logs whether a sync password hash is saved.
    fn report_metrics(&mut self, username: &str);

    /// Checks that some suffix of `input` equals a password saved on another
    /// registry controlled domain than `domain`. If such a suffix is found,
    /// `consumer.on_reuse_check_done()` is called on the main sequence.
    fn check_reuse(
        &mut self,
        input: &[u16],
        domain: &str,
        consumer: &mut dyn PasswordReuseDetectorConsumer<MatchingReusedCredential>,
    );

    /// Saves `username` and a hash of `password` for GAIA password reuse
    /// checking. `event` is used for metric logging, and for distinguishing a
    /// sync password hash change from another non-sync GAIA password change.
    /// `is_sync_password_for_metrics` is whether the password belongs to the
    /// primary account with sync enabled, used for metrics only.
    fn save_gaia_password_hash(
        &mut self,
        username: &str,
        password: &[u16],
        is_sync_password_for_metrics: bool,
        event: GaiaPasswordHashChange,
    );

    /// Saves `username` and a hash of `password` for enterprise password reuse
    /// checking.
    fn save_enterprise_password_hash(&mut self, username: &str, password: &[u16]);

    /// Saves `sync_password_data` for sync password reuse checking. `event` is
    /// used for metric logging.
    fn save_sync_password_hash(
        &mut self,
        sync_password_data: &PasswordHashData,
        event: GaiaPasswordHashChange,
    );

    /// Clears the saved GAIA password hash for `username`.
    fn clear_gaia_password_hash(&mut self, username: &str);

    /// Clears all the GAIA password hashes.
    fn clear_all_gaia_password_hash(&mut self);

    /// Clears all (non-GAIA) enterprise password hashes.
    fn clear_all_enterprise_password_hash(&mut self);

    /// Clears all GAIA password hashes that are not associated with a Gmail
    /// account.
    fn clear_all_non_gmail_password_hash(&mut self);

    /// Sets the signin notifier. Shouldn't be called more than once.
    fn set_password_reuse_manager_signin_notifier(
        &mut self,
        notifier: Box<
            dyn PasswordReuseManagerSigninNotifier<PasswordReuseManager = dyn PasswordReuseManager>,
        >,
    );

    /// Schedules the update of the enterprise login and change password URLs.
    /// These URLs are used in enterprise password reuse detection.
    fn schedule_enterprise_password_url_update(&mut self);

    /// Saves the hash version of a password if it corresponds to an enterprise
    /// or GAIA password.
    fn maybe_save_password_hash(
        &mut self,
        submitted_form: Option<&PasswordForm>,
        client: &dyn PasswordManagerClient,
        event: Option<GaiaPasswordHashChange>,
    );

    /// Returns `None` if the `HashPasswordManager` is not yet available.
    fn get_hash_password_manager(&self) -> Option<&HashPasswordManager<'_>>;

    /// Adds an observer. Must be called on the UI thread.
    fn add_observer(&self, observer: &Rc<dyn PasswordReuseManagerObserver>);

    /// Removes an observer. Must be called on the UI thread.
    fn remove_observer(&self, observer: &Rc<dyn PasswordReuseManagerObserver>);
}
