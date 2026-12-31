// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/remote_actor/remote_actor_credential_saving_controller.h/.cc`.
//!
//! The controller is shared through an `Rc`, because the password stores call
//! it back as a consumer and as an observer. Those calls hold only a `Weak`
//! reference, so a store does not keep the controller alive.
//!
//! The state is in a `RefCell`. No borrow of it is held while a store, the
//! sharing service or the result callback runs, because those may call back
//! into the controller.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s1::common::password_manager_pref_names::CREDENTIALS_ENABLE_SERVICE;
use components_password_manager_s14::remote_actor_credential_saving_result::{
    log_remote_actor_credential_saving_result, RemoteActorCredentialSavingMode,
    RemoteActorCredentialSavingResult,
};
use components_password_manager_s15::remote_actor_utils::{
    check_remote_actor_identity_and_vault_state, get_origin_from_domain_or_origin,
    get_remote_actor_synced_store, is_remote_actor_store_ready_for_saving, GoogleOrGaiaUrlChecks,
    RemoteActorIdentityAndVaultState, RemoteActorIdentityManager, RemoteActorSyncService,
    RemoteActorSyncedStoreError,
};
use components_password_manager_s3::remote_actor_credential_sharing_policy::{
    is_remote_actor_manual_authentication_enabled_for_actor, RemoteActorType,
};
use components_password_manager_s3::remote_actor_features::{
    remote_actor_credential_sharing_save_new_credential_enabled,
    remote_actor_credential_sharing_upload_new_credential_enabled,
};
use components_password_manager_s4::browser::password_form::{Scheme, Store, Type};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::clone_stored_credential;
use components_password_manager_s4::browser::password_store::password_store_change::{
    ChangeType, PasswordStoreChangeList,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    PasswordStoreInterface, PasswordStoreInterfaceObserver,
};
use components_password_manager_s4::browser::password_store::stored_credential::{
    are_stored_credential_unique_keys_equal, StoredCredential,
};
use components_password_manager_s7::password_proto_utils::specifics_data_from_stored_credential;
use components_password_manager_s7::remote_actor_credential_sharing_service::{
    RemoteActorCredentialSharingService, ShareParameters,
};
use components_password_manager_s8::password_manager_util::get_signon_realm;
use components_prefs_s2::pref_service::PrefService;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `ResultCallback`: receives the result once the operation is over.
pub type ResultCallback = Box<dyn FnOnce(RemoteActorCredentialSavingResult)>;

/// Parameters of a new credential, as `NewCredentialParameters`.
pub struct NewCredentialParameters {
    pub source: Source,
    pub gaia_id: String,
    pub domain_or_origin: String,
    /// Required when `save_to_passbox` is true.
    pub task_id: String,
    pub username: Vec<u16>,
    pub password: PasswordString,
    pub save_to_gpm: bool,
    pub save_to_passbox: bool,
}

impl NewCredentialParameters {
    /// The default parameters, as in the C++ struct: `save_to_gpm` is true,
    /// the others are empty or false.
    pub fn new() -> Self {
        Self {
            source: Source::AgentSave,
            gaia_id: String::new(),
            domain_or_origin: String::new(),
            task_id: String::new(),
            username: Vec::new(),
            password: PasswordString::default(),
            save_to_gpm: true,
            save_to_passbox: false,
        }
    }
}

impl Default for NewCredentialParameters {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod default_parameters_tests {
    use super::*;

    #[test]
    fn default_saves_to_gpm_only() {
        let params = NewCredentialParameters::default();
        assert!(params.save_to_gpm);
        assert!(!params.save_to_passbox);
        assert_eq!(params.source, Source::AgentSave);
        assert!(params.task_id.is_empty());
        assert!(params.username.is_empty());
        assert!(params.password.empty());
    }
}

/// `NewCredentialParameters::Source`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// Agent-initiated `saveAgentPassword` flow.
    #[default]
    AgentSave,
    /// User-submitted manual authentication flow.
    ManualAuthentication,
}

/// A store with the kind of the synced storage that it is.
#[derive(Clone)]
pub struct SyncedStore {
    pub store: Rc<dyn PasswordStoreInterface>,
    pub store_type: Store,
}

/// The dependencies of a controller. Each of them may be absent. A request
/// that needs an absent dependency fails closed, as in the C++ controller.
pub struct Dependencies<U, G, S> {
    pub url: U,
    pub google_checks: G,
    pub identity_manager: Option<Rc<dyn RemoteActorIdentityManager>>,
    pub sync_service: Option<Rc<S>>,
    pub profile_store: Option<Rc<dyn PasswordStoreInterface>>,
    pub account_store: Option<Rc<dyn PasswordStoreInterface>>,
    pub sharing_service: Option<Rc<RefCell<dyn RemoteActorCredentialSharingService>>>,
    pub pref_service: Option<Rc<PrefService>>,
    pub clock: Rc<dyn Clock>,
    pub histograms: Histograms,
    pub task_queue: TaskQueue,
}

/// The state of one `Start()` call.
pub struct State<U, G, S> {
    actor_type: Option<RemoteActorType>,
    actor_oauth_client_id: String,
    task_namespace_id: Option<i32>,
    has_started: bool,
    result_logged: bool,
    source: Source,
    gaia_id: String,
    task_id: String,
    origin: Origin,
    save_to_gpm: bool,
    save_to_passbox: bool,
    target_store: Option<Rc<dyn PasswordStoreInterface>>,
    pending_credential: Option<StoredCredential>,
    existing_credentials_to_update: Vec<StoredCredential>,
    save_confirmed: bool,
    callback: Option<ResultCallback>,
    /// The consumer and observer of the target store. Dropping it stops the
    /// store from calling back, as `InvalidateWeakPtrs()` does in the C++.
    callbacks: Option<Rc<ControllerCallbacks<U, G, S>>>,
    /// The store that observes the controller, and the observer handle.
    observation: Option<(
        Rc<dyn PasswordStoreInterface>,
        Rc<dyn PasswordStoreInterfaceObserver>,
    )>,
}

impl<U, G, S> State<U, G, S> {
    fn new() -> Self {
        Self {
            actor_type: None,
            actor_oauth_client_id: String::new(),
            task_namespace_id: None,
            has_started: false,
            result_logged: false,
            source: Source::AgentSave,
            gaia_id: String::new(),
            task_id: String::new(),
            origin: Origin::new(),
            save_to_gpm: false,
            save_to_passbox: false,
            target_store: None,
            pending_credential: None,
            existing_credentials_to_update: Vec::new(),
            save_confirmed: false,
            callback: None,
            callbacks: None,
            observation: None,
        }
    }

    fn is_manual_authentication(&self) -> bool {
        self.source == Source::ManualAuthentication
    }
}

/// Receives the store notifications for the controller. It holds the
/// controller only weakly.
pub struct ControllerCallbacks<U, G, S> {
    controller: Weak<RemoteActorCredentialSavingController<U, G, S>>,
}

/// `RemoteActorCredentialSavingController`.
pub struct RemoteActorCredentialSavingController<U, G, S> {
    deps: Dependencies<U, G, S>,
    state: RefCell<State<U, G, S>>,
    weak_self: Weak<Self>,
}

/// Returns whether `store` is the same object as `target`.
fn same_store(
    store: &dyn PasswordStoreInterface,
    target: Option<&Rc<dyn PasswordStoreInterface>>,
) -> bool {
    target.is_some_and(|target| std::ptr::addr_eq(store as *const _, Rc::as_ptr(target)))
}

/// `IsPasswordSavingDisabledByPolicy`.
fn is_password_saving_disabled_by_policy(pref_service: Option<&PrefService>) -> bool {
    match pref_service {
        None => true,
        Some(pref_service) => {
            pref_service.is_managed_preference(CREDENTIALS_ENABLE_SERVICE)
                && !pref_service.get_boolean(CREDENTIALS_ENABLE_SERVICE)
        }
    }
}

/// `MapStoreError`.
fn map_store_error(error: RemoteActorSyncedStoreError) -> RemoteActorCredentialSavingResult {
    match error {
        RemoteActorSyncedStoreError::NoSyncOrAccountStorage => {
            RemoteActorCredentialSavingResult::NoSyncOrAccountStorage
        }
        RemoteActorSyncedStoreError::StoreUnavailable => {
            RemoteActorCredentialSavingResult::OtherError
        }
    }
}

/// What to do after a store callback, decided while the state is borrowed.
enum Next {
    Finish(RemoteActorCredentialSavingResult),
    StartPassboxShare,
    SaveToPasswordStore,
}

impl<U, G, S> RemoteActorCredentialSavingController<U, G, S>
where
    U: UrlFunctions + 'static,
    G: GoogleOrGaiaUrlChecks + 'static,
    S: RemoteActorSyncService + 'static,
{
    /// Creates a controller that is shared through an `Rc`. Dependencies are
    /// set with `deps`. A controller is used once: see [`Self::start`].
    pub fn new(deps: Dependencies<U, G, S>) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            deps,
            state: RefCell::new(State::new()),
            weak_self: weak_self.clone(),
        })
    }

    /// Starts the save and share flow for `params`. Must be called once, with
    /// the actor set by [`Self::set_actor_parameters`] if needed.
    ///
    /// # Panics
    ///
    /// Panics if the controller was started before.
    pub fn start(&self, params: NewCredentialParameters, callback: ResultCallback) {
        {
            let mut st = self.state.borrow_mut();
            assert!(!st.has_started, "CHECK(!has_started_)");
            st.has_started = true;
            st.callback = Some(callback);
            st.source = params.source;
            st.save_to_gpm = params.save_to_gpm;
            st.save_to_passbox = params.save_to_passbox;
        }

        let (is_manual_auth, feature_enabled) = {
            let st = self.state.borrow();
            let is_manual_auth = st.is_manual_authentication();
            let feature_enabled = if is_manual_auth {
                is_remote_actor_manual_authentication_enabled_for_actor(
                    st.actor_type.unwrap_or(RemoteActorType::Gemini),
                )
            } else {
                remote_actor_credential_sharing_save_new_credential_enabled()
            };
            (is_manual_auth, feature_enabled)
        };
        if !feature_enabled {
            self.respond_async(RemoteActorCredentialSavingResult::OtherError);
            return;
        }

        let origin = get_origin_from_domain_or_origin(
            &self.deps.url,
            &self.deps.google_checks,
            &params.domain_or_origin,
        );
        let (save_to_gpm, save_to_passbox) = {
            let st = self.state.borrow();
            (st.save_to_gpm, st.save_to_passbox)
        };
        let Some(origin) = origin.filter(|_| {
            !params.password.empty()
                && (save_to_gpm || save_to_passbox)
                && !(is_manual_auth && !save_to_passbox)
                && !(save_to_passbox && params.task_id.is_empty())
        }) else {
            self.respond_async(RemoteActorCredentialSavingResult::OtherError);
            return;
        };

        let synced_store = {
            let mut st = self.state.borrow_mut();
            match self.check_or_degrade_preconditions(&mut st, &params.gaia_id, true) {
                Err(error) => {
                    drop(st);
                    self.respond_async(error);
                    return;
                }
                Ok(synced_store) => synced_store,
            }
        };

        let url: GURL = origin.get_url(&self.deps.url);
        let signon_realm = get_signon_realm(&url);
        let now = self.deps.clock.now();
        let mut pending = StoredCredential {
            scheme: Scheme::Html,
            url: url.clone(),
            signon_realm: signon_realm.clone(),
            username_value: params.username,
            password_value: params.password,
            r#type: Type::ManuallyAdded,
            date_created: now,
            date_password_modified: now,
            ..Default::default()
        };

        let (save_to_gpm, target) = {
            let mut st = self.state.borrow_mut();
            st.gaia_id = params.gaia_id;
            st.task_id = params.task_id;
            st.origin = origin;
            if st.save_to_gpm {
                if let Some(synced) = &synced_store {
                    st.target_store = Some(synced.store.clone());
                    pending.in_store = synced.store_type;
                }
            }
            st.pending_credential = Some(pending);
            (st.save_to_gpm, st.target_store.clone())
        };

        if !save_to_gpm {
            self.start_passbox_share();
            return;
        }
        let Some(target) = target else {
            self.finish(RemoteActorCredentialSavingResult::OtherError);
            return;
        };

        let digest = PasswordFormDigest::new(Scheme::Html, signon_realm, url);
        let consumer = self.ensure_callbacks();
        let consumer: Rc<dyn PasswordStoreConsumer> = consumer;
        target.get_logins(&digest, Rc::downgrade(&consumer));
    }

    /// Stores the actor identity and the Passbox parameters for the next
    /// [`Self::start`]. Must be called before `start`.
    ///
    /// # Panics
    ///
    /// Panics if the controller was started before.
    pub fn set_actor_parameters(
        &self,
        actor_type: RemoteActorType,
        actor_oauth_client_id: &str,
        task_namespace_id: Option<i32>,
    ) {
        let mut st = self.state.borrow_mut();
        assert!(!st.has_started, "CHECK(!has_started_)");
        st.actor_type = Some(actor_type);
        st.actor_oauth_client_id = actor_oauth_client_id.to_string();
        st.task_namespace_id = task_namespace_id;
    }

    /// Returns true while a save or share operation is in progress.
    pub fn is_active(&self) -> bool {
        self.state.borrow().callback.is_some()
    }

    /// Cancels an operation in progress without invoking its callback.
    pub fn cancel(&self) {
        if !self.is_active() {
            return;
        }
        let observation = {
            let mut st = self.state.borrow_mut();
            st.callbacks = None;
            st.observation.take()
        };
        if let Some((store, observer)) = observation {
            store.remove_observer(&observer);
        }
        {
            let mut st = self.state.borrow_mut();
            st.save_confirmed = false;
            st.pending_credential = None;
            st.existing_credentials_to_update.clear();
            st.target_store = None;
        }
        // The result is logged before the callback is dropped, as in C++.
        self.log_result(RemoteActorCredentialSavingResult::Cancelled);
        let callback = self.state.borrow_mut().callback.take();
        drop(callback);
    }

    fn ensure_callbacks(&self) -> Rc<ControllerCallbacks<U, G, S>> {
        let mut st = self.state.borrow_mut();
        if let Some(callbacks) = &st.callbacks {
            return callbacks.clone();
        }
        let callbacks = Rc::new(ControllerCallbacks {
            controller: self.weak_self.clone(),
        });
        st.callbacks = Some(callbacks.clone());
        callbacks
    }

    /// `OnGetPasswordStoreResultsOrErrorFrom`.
    fn on_get_password_store_results_or_error_from(
        &self,
        store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        let next = {
            let mut st = self.state.borrow_mut();
            if st.callback.is_none() || st.pending_credential.is_none() {
                return;
            }
            let is_manual_auth = st.is_manual_authentication();
            let target_matches = same_store(store, st.target_store.as_ref());
            let ready = is_remote_actor_store_ready_for_saving(
                Some(store),
                self.deps.sync_service.as_deref(),
            );
            match results_or_error {
                Ok(logins) if target_matches && ready => {
                    if let Some(error) = self.process_existing_logins(&mut st, &logins) {
                        Next::Finish(error)
                    } else {
                        // Re-verify preconditions, since they may have degraded
                        // while `GetLogins()` was in flight.
                        let gaia_id = st.gaia_id.clone();
                        match self.check_or_degrade_preconditions(&mut st, &gaia_id, false) {
                            Err(error) => Next::Finish(error),
                            Ok(_) => {
                                if st.save_to_passbox {
                                    Next::StartPassboxShare
                                } else {
                                    Next::SaveToPasswordStore
                                }
                            }
                        }
                    }
                }
                _ if is_manual_auth => {
                    // Degrade to Passbox-only when the GPM lookup fails during
                    // manual authentication.
                    st.save_to_gpm = false;
                    st.target_store = None;
                    let gaia_id = st.gaia_id.clone();
                    match self.check_or_degrade_preconditions(&mut st, &gaia_id, false) {
                        Err(error) => Next::Finish(error),
                        Ok(_) => Next::StartPassboxShare,
                    }
                }
                _ => Next::Finish(RemoteActorCredentialSavingResult::OtherError),
            }
        };
        self.run_next(next);
    }

    fn run_next(&self, next: Next) {
        match next {
            Next::Finish(result) => self.finish(result),
            Next::StartPassboxShare => self.start_passbox_share(),
            Next::SaveToPasswordStore => self.save_to_password_store(),
        }
    }

    /// `ProcessExistingLogins`. Returns the error to finish with, or `None` to
    /// go on. For manual authentication it fills the updates or clears the GPM
    /// write.
    fn process_existing_logins(
        &self,
        st: &mut State<U, G, S>,
        logins: &[StoredCredential],
    ) -> Option<RemoteActorCredentialSavingResult> {
        let pending = st.pending_credential.as_ref()?;
        let mut blocked_by_user = false;
        let mut credential_already_exists = false;
        let mut stale_matching_html_logins: Vec<&StoredCredential> = Vec::new();
        for login in logins {
            // Only entries on the exact target signon_realm count. Affiliated,
            // PSL and grouped matches are ignored.
            if login.signon_realm != pending.signon_realm {
                continue;
            }
            if login.blocked_by_user {
                blocked_by_user = true;
                break;
            }
            let is_html_password_entry =
                login.scheme == Scheme::Html && !login.federation_origin.is_valid();
            if is_html_password_entry && login.username_value == pending.username_value {
                credential_already_exists = true;
                if login.password_value != pending.password_value {
                    stale_matching_html_logins.push(login);
                }
            } else if are_stored_credential_unique_keys_equal(login, pending) {
                credential_already_exists = true;
            }
        }

        if !st.is_manual_authentication() {
            if blocked_by_user {
                return Some(RemoteActorCredentialSavingResult::OtherError);
            }
            if credential_already_exists {
                return Some(RemoteActorCredentialSavingResult::CredentialAlreadyExists);
            }
            return None;
        }

        if blocked_by_user {
            // Respect the user's "Never saved" blocklist while still uploading
            // to Passbox.
            st.save_to_gpm = false;
            st.target_store = None;
        } else if !stale_matching_html_logins.is_empty() {
            // Overwrite every stale matching HTML entry, so that no sibling row
            // shadows the updated password.
            let now = self.deps.clock.now();
            let password = pending.password_value.clone();
            st.existing_credentials_to_update = stale_matching_html_logins
                .into_iter()
                .map(|login| {
                    let mut updated = clone_stored_credential(login);
                    updated.password_value = password.clone();
                    updated.date_password_modified = now;
                    updated.password_issues.clear();
                    updated.delete_password_backup_note();
                    updated
                })
                .collect();
        } else if credential_already_exists {
            // Exact matches with no stale siblings, and unique-key collisions
            // that cannot be updated, are a GPM no-op while still uploading to
            // Passbox.
            st.save_to_gpm = false;
            st.target_store = None;
        }
        None
    }

    /// `OnLoginsChanged`.
    fn on_logins_changed(
        &self,
        store: &dyn PasswordStoreInterface,
        changes: &PasswordStoreChangeList,
    ) {
        let mut st = self.state.borrow_mut();
        if !same_store(store, st.target_store.as_ref()) {
            return;
        }
        let Some(pending) = st.pending_credential.as_ref() else {
            return;
        };
        let confirmed = changes.iter().any(|change| {
            change.change_type() == ChangeType::Add
                && are_stored_credential_unique_keys_equal(change.credential(), pending)
                && change.credential().password_value == pending.password_value
        });
        if confirmed {
            st.save_confirmed = true;
        }
    }

    /// `CheckOrDegradePreconditions`. For manual authentication a GPM-only
    /// failure degrades to Passbox-only. Returns the synced store when GPM
    /// saving remains enabled and `want_synced` is true.
    fn check_or_degrade_preconditions(
        &self,
        st: &mut State<U, G, S>,
        gaia_id: &str,
        want_synced: bool,
    ) -> Result<Option<SyncedStore>, RemoteActorCredentialSavingResult> {
        if st.is_manual_authentication() {
            self.check_preconditions(true, gaia_id, false, st.save_to_passbox, None)?;
            let mut synced_store = None;
            if st.save_to_gpm {
                match self.check_preconditions(true, gaia_id, true, false, st.target_store.as_ref())
                {
                    Ok(store) => {
                        if want_synced {
                            synced_store = store;
                        }
                    }
                    Err(_) => {
                        st.save_to_gpm = false;
                        st.target_store = None;
                        st.existing_credentials_to_update.clear();
                    }
                }
            }
            return Ok(synced_store);
        }
        let synced_store = self.check_preconditions(
            false,
            gaia_id,
            st.save_to_gpm,
            st.save_to_passbox,
            st.target_store.as_ref(),
        )?;
        Ok(if want_synced { synced_store } else { None })
    }

    /// `CheckPreconditions`. `expected_store` is checked against the synced
    /// store when it is given. The synced store is returned only when
    /// `save_to_gpm` is true.
    fn check_preconditions(
        &self,
        is_manual_auth: bool,
        gaia_id: &str,
        save_to_gpm: bool,
        save_to_passbox: bool,
        expected_store: Option<&Rc<dyn PasswordStoreInterface>>,
    ) -> Result<Option<SyncedStore>, RemoteActorCredentialSavingResult> {
        let identity_state = check_remote_actor_identity_and_vault_state(
            self.deps.identity_manager.as_deref(),
            self.deps.sync_service.as_deref(),
            gaia_id,
        );
        // Manual authentication uploads user-entered credentials to Passbox even
        // when the sync vault is locked, degrading only the GPM write path.
        let identity_ok = identity_state == RemoteActorIdentityAndVaultState::Ready
            || (is_manual_auth
                && !save_to_gpm
                && identity_state == RemoteActorIdentityAndVaultState::VaultLocked);
        if !identity_ok {
            return Err(RemoteActorCredentialSavingResult::UserIdentityOrSyncStateInvalid);
        }

        if save_to_gpm {
            let gpm_disabled = if is_manual_auth {
                self.deps
                    .pref_service
                    .as_deref()
                    .is_none_or(|pref| !pref.get_boolean(CREDENTIALS_ENABLE_SERVICE))
            } else {
                is_password_saving_disabled_by_policy(self.deps.pref_service.as_deref())
            };
            if gpm_disabled {
                return Err(RemoteActorCredentialSavingResult::BlockedByPolicy);
            }
        }

        if save_to_passbox {
            if !is_manual_auth && !remote_actor_credential_sharing_upload_new_credential_enabled() {
                return Err(RemoteActorCredentialSavingResult::BlockedByPolicy);
            }
            if self.deps.sharing_service.is_none() {
                return Err(RemoteActorCredentialSavingResult::SharingServiceUnavailable);
            }
        }

        if !save_to_gpm {
            return Ok(None);
        }
        let synced = get_remote_actor_synced_store(
            self.deps.sync_service.as_deref(),
            self.deps.profile_store.as_deref(),
            self.deps.account_store.as_deref(),
        )
        .map_err(map_store_error)?;
        let store_rc = if synced.store_type == Store::PROFILE_STORE {
            self.deps.profile_store.clone()
        } else {
            self.deps.account_store.clone()
        };
        let Some(store_rc) = store_rc else {
            return Err(RemoteActorCredentialSavingResult::OtherError);
        };
        if expected_store.is_some_and(|expected| !same_store(synced.store, Some(expected)))
            || !is_remote_actor_store_ready_for_saving(
                Some(synced.store),
                self.deps.sync_service.as_deref(),
            )
        {
            return Err(RemoteActorCredentialSavingResult::OtherError);
        }
        Ok(Some(SyncedStore {
            store: store_rc,
            store_type: synced.store_type,
        }))
    }

    /// `StartPassboxShare`.
    fn start_passbox_share(&self) {
        let (params, sharing) = {
            let st = self.state.borrow();
            assert!(st.callback.is_some(), "CHECK(IsActive())");
            let Some(pending) = st.pending_credential.as_ref() else {
                panic!("CHECK(pending_credential_)");
            };
            let Some(sharing) = self.deps.sharing_service.clone() else {
                panic!("CHECK(sharing_service_)");
            };
            let params = ShareParameters {
                obfuscated_gaia_id: st.gaia_id.clone(),
                web_origin: String::from_utf8_lossy(&st.origin.serialize()).into_owned(),
                password_data: specifics_data_from_stored_credential(pending),
                time_to_live: TimeDelta::from_minutes(10),
                task_id: st.task_id.clone(),
                actor_oauth_client_id: st.actor_oauth_client_id.clone(),
                task_namespace_id: st.task_namespace_id,
            };
            (params, sharing)
        };

        let weak = self.weak_self.clone();
        sharing.borrow_mut().share_password(
            &params,
            Box::new(move |success| {
                if let Some(controller) = weak.upgrade() {
                    controller.on_passbox_share_completed(success);
                }
            }),
        );
    }

    /// `OnPassboxShareCompleted`.
    fn on_passbox_share_completed(&self, success: bool) {
        if !self.is_active() {
            return;
        }
        if !success {
            self.finish(RemoteActorCredentialSavingResult::SharingFailed);
            return;
        }
        let save_to_gpm = self.state.borrow().save_to_gpm;
        if !save_to_gpm {
            self.finish(RemoteActorCredentialSavingResult::Success);
            return;
        }
        self.save_to_password_store();
    }

    /// `SaveToPasswordStore`.
    fn save_to_password_store(&self) {
        let target = {
            let st = self.state.borrow();
            assert!(st.callback.is_some(), "CHECK(IsActive())");
            assert!(
                st.pending_credential.is_some(),
                "CHECK(pending_credential_)"
            );
            st.target_store.clone()
        };

        // Re-validate identity, sync state, the saving preference and the
        // synced store, in case they changed during the async Passbox upload.
        let (is_manual_auth, gaia_id) = {
            let st = self.state.borrow();
            (st.is_manual_authentication(), st.gaia_id.clone())
        };
        if let Err(error) =
            self.check_preconditions(is_manual_auth, &gaia_id, true, false, target.as_ref())
        {
            if is_manual_auth {
                // Passbox delivery already succeeded, so a GPM failure degrades
                // to success.
                self.state.borrow_mut().save_to_gpm = false;
                self.finish(RemoteActorCredentialSavingResult::Success);
                return;
            }
            self.finish(error);
            return;
        }
        let Some(target) = target else {
            self.finish(RemoteActorCredentialSavingResult::OtherError);
            return;
        };

        let callbacks = self.ensure_callbacks();
        let observer: Rc<dyn PasswordStoreInterfaceObserver> = callbacks;
        let (pending_clone, updates, weak) = {
            let mut st = self.state.borrow_mut();
            st.save_confirmed = false;
            let updates = std::mem::take(&mut st.existing_credentials_to_update);
            let pending = st.pending_credential.as_ref().map(clone_stored_credential);
            (pending, updates, self.weak_self.clone())
        };
        if !is_manual_auth {
            target.add_observer(&observer);
            self.state.borrow_mut().observation = Some((target.clone(), observer));
        }
        let completion = Box::new(move || {
            if let Some(controller) = weak.upgrade() {
                controller.on_credential_saved();
            }
        });
        if !updates.is_empty() {
            target.update_logins(updates, completion);
            return;
        }
        let Some(pending) = pending_clone else {
            self.finish(RemoteActorCredentialSavingResult::OtherError);
            return;
        };
        target.add_login(pending, completion);
    }

    /// `OnCredentialSaved`.
    fn on_credential_saved(&self) {
        if !self.is_active() {
            return;
        }
        self.reset_observation();
        let (save_confirmed, is_manual_auth) = {
            let st = self.state.borrow();
            (st.save_confirmed, st.is_manual_authentication())
        };
        if !save_confirmed && !is_manual_auth {
            self.finish(RemoteActorCredentialSavingResult::OtherError);
            return;
        }
        self.finish(RemoteActorCredentialSavingResult::Success);
    }

    /// Stops observing the target store.
    fn reset_observation(&self) {
        let observation = self.state.borrow_mut().observation.take();
        if let Some((store, observer)) = observation {
            store.remove_observer(&observer);
        }
    }

    /// `RespondAsync`: logs the result, then finishes on the task queue.
    fn respond_async(&self, result: RemoteActorCredentialSavingResult) {
        self.log_result(result);
        let weak = self.weak_self.clone();
        let _ = self.deps.task_queue.post(move || {
            if let Some(controller) = weak.upgrade() {
                controller.finish(result);
            }
        });
    }

    /// `Finish`: runs the callback once with `result`.
    fn finish(&self, result: RemoteActorCredentialSavingResult) {
        self.log_result(result);
        self.reset_observation();
        let callback = {
            let mut st = self.state.borrow_mut();
            st.save_confirmed = false;
            st.pending_credential = None;
            st.existing_credentials_to_update.clear();
            st.target_store = None;
            st.callback.take()
        };
        // A finish that was posted before `cancel()` finds no callback. The
        // posted task is dropped in the C++, so this does nothing.
        if let Some(callback) = callback {
            callback(result);
        }
    }

    /// `LogResult`: records the result once, except for manual authentication,
    /// which has its own histograms.
    fn log_result(&self, result: RemoteActorCredentialSavingResult) {
        let (actor_type, save_mode) = {
            let mut st = self.state.borrow_mut();
            if st.result_logged {
                return;
            }
            st.result_logged = true;
            if st.is_manual_authentication() {
                return;
            }
            let save_mode = match (st.save_to_gpm, st.save_to_passbox) {
                (true, true) => Some(RemoteActorCredentialSavingMode::GpmAndPassbox),
                (true, false) => Some(RemoteActorCredentialSavingMode::GpmOnly),
                (false, true) => Some(RemoteActorCredentialSavingMode::PassboxOnly),
                (false, false) => None,
            };
            (st.actor_type, save_mode)
        };
        log_remote_actor_credential_saving_result(
            &self.deps.histograms,
            result,
            actor_type,
            save_mode,
        );
    }
}

impl<U, G, S> Drop for RemoteActorCredentialSavingController<U, G, S> {
    fn drop(&mut self) {
        let st = self.state.get_mut();
        let observation = st.observation.take();
        let is_active = st.callback.is_some();
        let manual = st.source == Source::ManualAuthentication;
        let result_logged = st.result_logged;
        let (save_to_gpm, save_to_passbox) = (st.save_to_gpm, st.save_to_passbox);
        let actor_type = st.actor_type;
        if let Some((store, observer)) = observation {
            store.remove_observer(&observer);
        }
        // A controller that is dropped while active logs a cancellation.
        if is_active && !result_logged && !manual {
            let save_mode = match (save_to_gpm, save_to_passbox) {
                (true, true) => Some(RemoteActorCredentialSavingMode::GpmAndPassbox),
                (true, false) => Some(RemoteActorCredentialSavingMode::GpmOnly),
                (false, true) => Some(RemoteActorCredentialSavingMode::PassboxOnly),
                (false, false) => None,
            };
            log_remote_actor_credential_saving_result(
                &self.deps.histograms,
                RemoteActorCredentialSavingResult::Cancelled,
                actor_type,
                save_mode,
            );
        }
    }
}

impl<U, G, S> PasswordStoreConsumer for ControllerCallbacks<U, G, S>
where
    U: UrlFunctions + 'static,
    G: GoogleOrGaiaUrlChecks + 'static,
    S: RemoteActorSyncService + 'static,
{
    fn on_get_password_store_results_or_error_from(
        &self,
        store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        if let Some(controller) = self.controller.upgrade() {
            controller.on_get_password_store_results_or_error_from(store, results_or_error);
        }
    }
}

impl<U, G, S> PasswordStoreInterfaceObserver for ControllerCallbacks<U, G, S>
where
    U: UrlFunctions + 'static,
    G: GoogleOrGaiaUrlChecks + 'static,
    S: RemoteActorSyncService + 'static,
{
    fn on_logins_changed(
        &self,
        store: &dyn PasswordStoreInterface,
        changes: &PasswordStoreChangeList,
    ) {
        if let Some(controller) = self.controller.upgrade() {
            controller.on_logins_changed(store, changes);
        }
    }

    fn on_logins_retained(
        &self,
        _store: &dyn PasswordStoreInterface,
        _retained_credentials: &[StoredCredential],
    ) {
    }
}

#[cfg(test)]
pub(crate) mod tests;
