// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/internal/identity_manager/account_tracker_service.{h,cc}`:
//! [`AccountTrackerService`], which retrieves and caches what is known about
//! the Google accounts, and keeps it in the preferences and in image files.
//!
//! The service is shared through an `Rc`, and every method takes `&self`. The
//! account map and the callbacks sit in `RefCell`s, and no borrow is held while
//! a callback runs, so a callback may call back into the service (the C++
//! tests remove accounts from inside `OnAccountUpdated`).
//!
//! Image files are read and written at once on the calling thread. The C++
//! runs those file operations on a sequenced task runner, and posts the reply
//! back. Here the reply is posted to the [`TaskQueue`] of the
//! [`TrackerEnvironment`], so it still runs later, on that queue.
//!
//! The ChromeOS code of the C++ (`BUILDFLAG(IS_CHROMEOS)`) is selected by
//! [`TrackerEnvironment::is_chromeos`]. Both sides are ported.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, List, Value};
use components_metrics_s2::signin_constants::NO_HOSTED_DOMAIN_FOUND;
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::pref_registry::{RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedListPrefUpdate;
use components_signin_s1::account_capabilities_constants::{
    IS_SUBJECT_TO_ACCOUNT_LEVEL_ENTERPRISE_POLICIES_CAPABILITY_NAME,
    IS_SUBJECT_TO_ENTERPRISE_POLICIES_CAPABILITY_NAME,
};
use components_signin_s1::signin_pref_names as prefs;
use components_signin_s1::tribool::{tribool_from_bool, Tribool};
use components_signin_s2::signin_metrics::AccessPoint;
use components_signin_s3::signin_switches::GAIA_ACCOUNT_ID_ENFORCEMENT;
use components_signin_s5::account_info::{AccountInfo, AccountInfoBuilder};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_auth_util::{are_emails_same, canonicalize_email};
use google_apis_gaia_s1::gaia_id::GaiaId;
use ui_gfx_s1::image::Image;

use crate::account_capabilities::AccountCapabilities;
use crate::account_info_util::{
    account_info_from_user_info, deserialize_account_info, deserialize_account_info_for_chromeos,
    serialize_account_info, ACCOUNT_CAPABILITY_OVERRIDES_KEY, ACCOUNT_ID_KEY,
    LAST_DOWNLOADED_IMAGE_URL_WITH_SIZE_KEY,
};

/// The account info that the service stores and reports.
pub type TrackedAccountInfo = AccountInfo<AccountCapabilities>;

/// A callback that gets an account, `base::RepeatingCallback<void(const AccountInfo&)>`.
pub type AccountInfoCallback = Rc<dyn Fn(&TrackedAccountInfo)>;

/// `GaiaIdMightBeEmail`: the account key in the preferences. In the past the
/// key was the email address, so it may still be one.
pub type GaiaIdMightBeEmail = String;

/// The folder under the user data directory for the account data.
const ACCOUNTS_FOLDER: &str = "Accounts";
/// The folder under [`ACCOUNTS_FOLDER`] for the avatar images.
const AVATAR_IMAGES_FOLDER: &str = "Avatar Images";

/// `AccountTrackerService::AccountIdMigrationState`. The values are stored in
/// the preferences and reported to logs, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountIdMigrationState {
    /// `MIGRATION_NOT_STARTED`.
    NotStarted = 0,
    /// `MIGRATION_IN_PROGRESS`.
    InProgress = 1,
    /// `MIGRATION_DONE`.
    Done = 2,
}

impl AccountIdMigrationState {
    /// Reads the value of the preference. Any value that is not a known state
    /// is read as `NotStarted`.
    fn from_pref_value(value: i32) -> Self {
        match value {
            1 => Self::InProgress,
            2 => Self::Done,
            _ => Self::NotStarted,
        }
    }
}

/// `AccountInPrefState`: the state of an account that was read from the
/// preferences, recorded as `Signin.AccountInPref.State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AccountInPrefState {
    Valid = 0,
    EmptyAccount = 1,
    EmptyEmailOrGaiaId = 2,
    EmptyAccountId = 3,
}

/// The objects that the service uses but does not own. They replace the
/// global task runner, histogram recorder and feature list of the C++.
#[derive(Clone)]
pub struct TrackerEnvironment {
    /// Runs the replies of the image file operations, and the commit of the
    /// preferences.
    pub task_queue: TaskQueue,
    /// Records the `UMA` histograms of the service.
    pub histograms: Histograms,
    /// Read for `GaiaAccountIdEnforcement`, at the time of each call.
    pub features: FeatureList,
    /// True for the ChromeOS rules (the account ID migration), false for the
    /// rules of the other platforms.
    pub is_chromeos: bool,
}

/// `AccountTrackerService`: retrieves and caches GAIA information about Google
/// accounts.
pub struct AccountTrackerService {
    weak_self: Weak<Self>,
    pref_service: Rc<PrefService>,
    user_data_dir: PathBuf,
    /// Set after the accounts are read from the preferences, as in C++.
    image_storage_enabled: Cell<bool>,
    environment: TrackerEnvironment,
    accounts: RefCell<BTreeMap<CoreAccountId, TrackedAccountInfo>>,
    on_account_updated_callback: RefCell<Option<AccountInfoCallback>>,
    on_account_removed_callback: RefCell<Option<AccountInfoCallback>>,
}

/// Reads a PNG image from disk and decodes it. If the file is missing, or the
/// read or the decoding fails, an empty image is returned.
fn read_image(image_path: &Path) -> Image {
    if !image_path.exists() {
        return Image::default();
    }
    match std::fs::read(image_path) {
        Ok(image_data) => Image::create_from_1x_png_bytes(&image_data),
        Err(_) => Image::default(),
    }
}

/// Saves `png_data` to `image_path`, creating the parent directory first.
fn save_image(png_data: &[u8], image_path: &Path) -> bool {
    if let Some(dir) = image_path.parent() {
        if !dir.is_dir() && std::fs::create_dir_all(dir).is_err() {
            return false;
        }
    }
    std::fs::write(image_path, png_data).is_ok()
}

/// Returns the account dictionary in `list` whose account key is `account_id`.
/// If there is none, a new one is appended, with the key set.
fn find_or_create_dict_for_account<'a>(
    list: &'a mut List,
    account_id: &CoreAccountId,
) -> Option<&'a mut Dict> {
    let index = match list.iter().position(|value| {
        value
            .as_dict()
            .and_then(|dict| dict.get(ACCOUNT_ID_KEY))
            .and_then(Value::as_str)
            == Some(account_id.as_str())
    }) {
        Some(index) => index,
        None => {
            let mut dict = Dict::new();
            dict.insert(
                ACCOUNT_ID_KEY.to_owned(),
                Value::String(account_id.as_str().to_owned()),
            );
            list.push(Value::Dict(dict));
            list.len() - 1
        }
    };
    list.get_mut(index)?.as_dict_mut()
}

/// `AccountsToString`: the accounts as text, for the messages of the
/// assertions. Each entry is `{account_id: (account info)}`.
fn accounts_to_string(accounts: &BTreeMap<CoreAccountId, TrackedAccountInfo>) -> String {
    let entries: Vec<String> = accounts
        .iter()
        .map(|(account_id, info)| format!("{{{account_id}: ({info})}}"))
        .collect();
    format!("[{}]", entries.concat())
}

/// `base::DictValue::Merge`: copies the entries of `source` into `target`.
/// Dictionaries that exist on both sides are merged recursively. Any other
/// entry of `source` replaces the entry of `target`.
fn merge_dict(target: &mut Dict, source: Dict) {
    for (key, value) in source {
        match value {
            Value::Dict(incoming) => {
                if let Some(Value::Dict(existing)) = target.get_mut(&key) {
                    merge_dict(existing, incoming);
                } else {
                    target.insert(key, Value::Dict(incoming));
                }
            }
            other => {
                target.insert(key, other);
            }
        }
    }
}

/// Registers the preferences that the service uses, on a registry of simple
/// types. See [`AccountTrackerService::register_prefs`].
fn register_prefs_on(registry: &PrefRegistry, is_chromeos: bool) {
    registry.register_preference(
        prefs::ACCOUNT_INFO,
        Value::List(List::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    if is_chromeos {
        registry.register_preference(
            prefs::ACCOUNT_ID_MIGRATION_STATE,
            Value::Int(AccountIdMigrationState::NotStarted as i32),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }
}

impl AccountTrackerService {
    /// `AccountTrackerService::AccountTrackerService`. Initializes the list of
    /// accounts from `pref_service`, and loads the images from `user_data_dir`.
    /// If `user_data_dir` is empty, images are neither saved to nor loaded
    /// from disk.
    pub fn new(
        pref_service: Rc<PrefService>,
        user_data_dir: PathBuf,
        environment: TrackerEnvironment,
    ) -> Rc<Self> {
        let tracker = Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            pref_service,
            user_data_dir,
            image_storage_enabled: Cell::new(false),
            environment,
            accounts: RefCell::new(BTreeMap::new()),
            on_account_updated_callback: RefCell::new(None),
            on_account_removed_callback: RefCell::new(None),
        });
        tracker.load_from_prefs();
        if !tracker.user_data_dir.as_os_str().is_empty() {
            tracker.image_storage_enabled.set(true);
            tracker.load_account_images_from_disk();
        }
        tracker
    }

    /// `AccountTrackerService::RegisterPrefs`. Registers the preferences that
    /// the service uses. The migration state is registered on ChromeOS only.
    pub fn register_prefs(registry: &PrefRegistrySimple, is_chromeos: bool) {
        register_prefs_on(registry.registry(), is_chromeos);
    }

    /// `AccountTrackerService::GetAccounts`: the known accounts, in the order
    /// of their account IDs.
    pub fn get_accounts(&self) -> Vec<TrackedAccountInfo> {
        self.accounts.borrow().values().cloned().collect()
    }

    /// `AccountTrackerService::GetAccountInfo`. Returns an empty account when
    /// `account_id` is not known.
    pub fn get_account_info(&self, account_id: &CoreAccountId) -> TrackedAccountInfo {
        self.accounts
            .borrow()
            .get(account_id)
            .cloned()
            .unwrap_or_default()
    }

    /// `AccountTrackerService::FindAccountInfoByGaiaId`. Returns an empty
    /// account when no known account has `gaia_id`.
    pub fn find_account_info_by_gaia_id(&self, gaia_id: &GaiaId) -> TrackedAccountInfo {
        if !gaia_id.empty() {
            let found = self
                .accounts
                .borrow()
                .values()
                .find(|info| info.get_gaia_id() == gaia_id)
                .cloned();
            if let Some(info) = found {
                return info;
            }
        }
        TrackedAccountInfo::default()
    }

    /// `AccountTrackerService::FindAccountInfoByEmail`. The emails are
    /// compared as Gmail addresses (`gaia::AreEmailsSame`). Returns an empty
    /// account when no known account has `email`.
    pub fn find_account_info_by_email(&self, email: &str) -> TrackedAccountInfo {
        if !email.is_empty() {
            let found = self
                .accounts
                .borrow()
                .values()
                .find(|info| are_emails_same(info.get_email(), email))
                .cloned();
            if let Some(info) = found {
                return info;
            }
        }
        TrackedAccountInfo::default()
    }

    /// `AccountTrackerService::PickAccountIdForAccount`. The account ID that
    /// an account with this Gaia ID and email gets, depending on the rules of
    /// the platform and on the migration state.
    pub fn pick_account_id_for_account(&self, gaia: &GaiaId, email: &str) -> CoreAccountId {
        if self
            .environment
            .features
            .is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT)
        {
            assert!(!gaia.empty());
            return CoreAccountId::from_gaia_id(gaia);
        }
        if self.environment.is_chromeos {
            debug_assert!(!email.is_empty());
            return match self.get_migration_state() {
                AccountIdMigrationState::NotStarted => {
                    CoreAccountId::from_email(&canonicalize_email(email))
                }
                AccountIdMigrationState::InProgress | AccountIdMigrationState::Done => {
                    debug_assert!(!gaia.empty());
                    CoreAccountId::from_gaia_id(gaia)
                }
            };
        }
        debug_assert!(!gaia.empty());
        CoreAccountId::from_gaia_id(gaia)
    }

    /// `AccountTrackerService::SeedAccountInfo(gaia, email, access_point)`.
    /// Seeds the account with `gaia` and `email`, and returns its account ID.
    pub fn seed_account_info_from_gaia_id_and_email(
        &self,
        gaia: &GaiaId,
        email: &str,
        access_point: Option<AccessPoint>,
    ) -> CoreAccountId {
        let mut builder = AccountInfoBuilder::create_with_possibly_empty_gaia_id_and_email(
            gaia,
            email,
            &self.environment.features,
        );
        // `ENABLE_DICE_SUPPORT` is on for the builds that this crate targets.
        if let Some(access_point) = access_point {
            builder = builder.set_last_authentication_access_point(access_point);
        }
        let account_info = builder.build(&self.environment.features);
        self.seed_account_info(account_info)
    }

    /// `AccountTrackerService::SeedAccountInfo(AccountInfo)`. Seeds the account
    /// represented by `info`. If the account is already tracked and compatible,
    /// its empty fields are updated with the values of `info`. If the account
    /// is then valid, the updated callback is called. Returns the account ID,
    /// or an empty ID if `info` has none.
    pub fn seed_account_info(&self, info: TrackedAccountInfo) -> CoreAccountId {
        let picked_account_id =
            self.pick_account_id_for_account(info.get_gaia_id(), info.get_email());
        let mut info = info;
        if !picked_account_id.empty() && info.get_account_id() != &picked_account_id {
            info = AccountInfoBuilder::from_account_info(&info)
                .set_account_id(&picked_account_id)
                .build(&self.environment.features);
        }
        self.environment.histograms.record(
            "Signin.AccountTracker.SeedAccountInfo.IsAccountIdEmpty",
            i64::from(info.get_account_id().empty()),
        );

        if info.get_account_id().empty() {
            return CoreAccountId::default();
        }

        let account_id = info.get_account_id().clone();
        let already_exists = self.accounts.borrow().contains_key(&account_id);
        self.start_tracking_account(&account_id);
        let mut account_info = self.account_entry(&account_id);
        debug_assert!(
            !already_exists
                || account_info.get_gaia_id().empty()
                || account_info.get_gaia_id() == info.get_gaia_id()
        );

        // Update the missing fields in `account_info` with `info`. Save to prefs
        // before `update_account_image()` so `kLastDownloadedImageURLWithSizeKey`
        // is not written to prefs before the image is saved to disk. Both steps
        // must precede `maybe_notify_account_updated()`, which may synchronously
        // remove the account.
        let mut modified = account_info.update_with(&info);
        if modified {
            self.save_to_prefs(&account_info);
        }

        if !already_exists {
            if let Some(image) = info.get_avatar_image() {
                let url = info
                    .get_last_downloaded_avatar_url_with_size()
                    .unwrap_or("")
                    .to_owned();
                self.update_account_image(&mut account_info, &url, &image);
                modified = true;
            }
        }
        self.store_account(&account_id, account_info.clone());

        if modified && !account_info.get_gaia_id().empty() {
            self.maybe_notify_account_updated(account_info);
        }

        info.get_account_id().clone()
    }

    /// `AccountTrackerService::SeedAccountsInfo`. Seeds the accounts in
    /// `accounts`. If `primary_account_id` is set, it must be one of them, and
    /// it is never removed. If `should_remove_stale_accounts` is true, the
    /// tracked accounts that are not in `accounts` are removed.
    ///
    /// # Panics
    ///
    /// Panics if `primary_account_id` is set and not in `accounts` (`CHECK`).
    pub fn seed_accounts_info(
        &self,
        accounts: &[TrackedAccountInfo],
        primary_account_id: Option<&CoreAccountId>,
        should_remove_stale_accounts: bool,
    ) {
        if let Some(primary) = primary_account_id {
            assert!(accounts.iter().any(|info| info.get_account_id() == primary));
        }

        if should_remove_stale_accounts {
            // Remove the accounts deleted from the device, but don't remove the
            // primary account.
            for account in self.get_accounts() {
                let current_account_id = account.get_account_id().clone();
                let is_primary = primary_account_id == Some(&current_account_id);
                if !is_primary
                    && !accounts
                        .iter()
                        .any(|info| info.get_account_id() == &current_account_id)
                {
                    self.remove_account(&current_account_id);
                }
            }
        }

        for account in accounts {
            self.seed_account_info(account.clone());
        }
    }

    /// `AccountTrackerService::SetIsChildAccount`. Sets whether the account is
    /// a child account.
    pub fn set_is_child_account(&self, account_id: &CoreAccountId, is_child_account: bool) {
        debug_assert!(self.is_tracking_account(account_id));
        let mut account_info = self.account_entry(account_id);
        let modified = self.update_account_info_child_status(&mut account_info, is_child_account);
        self.store_account(account_id, account_info.clone());
        if !modified {
            return;
        }
        self.save_to_prefs_and_maybe_notify_account_updated(&account_info);
    }

    /// `AccountTrackerService::SetIsAdvancedProtectionAccount`. Sets whether the
    /// account is under advanced protection.
    pub fn set_is_advanced_protection_account(
        &self,
        account_id: &CoreAccountId,
        is_under_advanced_protection: bool,
    ) {
        debug_assert!(self.is_tracking_account(account_id));
        let mut account_info = self.account_entry(account_id);
        if account_info.is_under_advanced_protection() == is_under_advanced_protection {
            return;
        }
        account_info = AccountInfoBuilder::from_account_info(&account_info)
            .set_is_under_advanced_protection(is_under_advanced_protection)
            .build(&self.environment.features);
        self.store_account(account_id, account_info.clone());
        self.save_to_prefs_and_maybe_notify_account_updated(&account_info);
    }

    /// `AccountTrackerService::RemoveAccount`: stops tracking the account.
    pub fn remove_account(&self, account_id: &CoreAccountId) {
        self.stop_tracking_account(account_id);
    }

    /// `AccountTrackerService::SetCapabilityOverride`. Sets or clears the
    /// override of one capability. `None` clears the override.
    pub fn set_capability_override(
        &self,
        account_id: &CoreAccountId,
        capability_name: &str,
        override_value: Option<Tribool>,
    ) {
        let Some(mut account_info) = self.tracked_account(account_id) else {
            return;
        };
        let mut capabilities = account_info.get_account_capabilities().clone();
        capabilities.set_capability_override(capability_name, override_value);
        account_info = AccountInfoBuilder::from_account_info(&account_info)
            .set_account_capabilities(&capabilities)
            .build(&self.environment.features);
        self.store_account(account_id, account_info.clone());
        self.save_to_prefs_and_maybe_notify_account_updated(&account_info);
    }

    /// `AccountTrackerService::GetMigrationState` (ChromeOS).
    pub fn get_migration_state(&self) -> AccountIdMigrationState {
        Self::get_migration_state_from_pref(&self.pref_service)
    }

    /// `AccountTrackerService::SetMigrationDone` (ChromeOS).
    pub fn set_migration_done(&self) {
        self.set_migration_state(AccountIdMigrationState::Done);
    }

    /// `AccountTrackerService::SetOnAccountUpdatedCallback`. The callback is
    /// called whenever the details of a tracked account change.
    pub fn set_on_account_updated_callback(&self, callback: AccountInfoCallback) {
        debug_assert!(self.on_account_updated_callback.borrow().is_none());
        *self.on_account_updated_callback.borrow_mut() = Some(callback);
    }

    /// `AccountTrackerService::SetOnAccountRemovedCallback`. The callback is
    /// called whenever an existing account with a valid Gaia ID stops being
    /// tracked.
    pub fn set_on_account_removed_callback(&self, callback: AccountInfoCallback) {
        debug_assert!(self.on_account_removed_callback.borrow().is_none());
        *self.on_account_removed_callback.borrow_mut() = Some(callback);
    }

    /// `AccountTrackerService::CommitPendingAccountChanges`. Flushes the
    /// preferences to disk. The flush is asynchronous.
    pub fn commit_pending_account_changes(&self) {
        self.pref_service
            .commit_pending_write(None, None, &self.environment.task_queue);
    }

    /// `AccountTrackerService::SetAccountInfoFromUserInfo`. Updates the account
    /// with the user info that was fetched for it. The account ID of the
    /// fetched info must be the one that the account has. Used by the account
    /// fetcher and by the tests.
    ///
    /// # Panics
    ///
    /// Panics if the Gaia ID or the email of `fetched_user_info` is empty
    /// (`CHECK`).
    pub fn set_account_info_from_user_info(
        &self,
        account_id: &CoreAccountId,
        fetched_user_info: &TrackedAccountInfo,
    ) {
        let mut account_info = self.account_entry(account_id);

        let state = if account_info.is_empty() {
            AccountInPrefState::EmptyAccount
        } else if account_info.get_gaia_id().empty() || account_info.get_email().is_empty() {
            // This may happen if account capabilities are fetched first.
            AccountInPrefState::EmptyEmailOrGaiaId
        } else if account_info.get_account_id().empty() {
            // Needed to investigate https://crbug.com/483657395.
            AccountInPrefState::EmptyAccountId
        } else {
            AccountInPrefState::Valid
        };
        self.environment
            .histograms
            .record("Signin.AccountInPref.State", state as i64);

        assert!(!fetched_user_info.get_gaia_id().empty());
        assert!(!fetched_user_info.get_email().is_empty());
        let picked = self.pick_account_id_for_account(
            fetched_user_info.get_gaia_id(),
            fetched_user_info.get_email(),
        );
        let user_info_copy = AccountInfoBuilder::from_account_info(fetched_user_info)
            .set_account_id(&picked)
            .build(&self.environment.features);

        // Whether the existing account in pref matches the fetched account.
        let accounts_matching = user_info_copy.get_account_id() == account_info.get_account_id();
        self.environment.histograms.record(
            "Signin.AccountInPref.MatchingFetchedAccount",
            i64::from(accounts_matching),
        );

        if !accounts_matching {
            return;
        }

        if account_info.update_with(&user_info_copy) {
            self.store_account(account_id, account_info.clone());
            self.save_to_prefs_and_maybe_notify_account_updated(&account_info);
        }
    }

    /// `AccountTrackerService::SetAccountImage`. Updates the avatar image of
    /// the account. Does nothing if the account is not tracked.
    pub fn set_account_image(
        &self,
        account_id: &CoreAccountId,
        image_url_with_size: &str,
        image: &Image,
    ) {
        let Some(mut account_info) = self.tracked_account(account_id) else {
            return;
        };
        self.update_account_image(&mut account_info, image_url_with_size, image);
        self.store_account(account_id, account_info.clone());
        self.maybe_notify_account_updated(account_info);
    }

    /// `AccountTrackerService::SetAccountCapabilities`. Updates the capabilities
    /// of the account. The capabilities that are known in `capabilities` replace
    /// the unknown ones of the account.
    ///
    /// # Panics
    ///
    /// Creates the entry if the account is not tracked, as `accounts_[id]` does.
    pub fn set_account_capabilities(
        &self,
        account_id: &CoreAccountId,
        account_capabilities: &AccountCapabilities,
    ) {
        debug_assert!(self.is_tracking_account(account_id));
        let mut account_info = self.account_entry(account_id);

        let mut updated_capabilities = account_info.get_account_capabilities().clone();
        let mut modified = updated_capabilities.0.update_with(&account_capabilities.0);
        if modified {
            account_info = AccountInfoBuilder::from_account_info(&account_info)
                .update_account_capabilities_with(&updated_capabilities)
                .build(&self.environment.features);
        }

        if !self.environment.is_chromeos {
            // Set the child account status based on the account capabilities.
            let is_subject_to_parental_controls = account_info
                .get_account_capabilities()
                .is_subject_to_parental_controls()
                == Tribool::True;
            let child_modified = self.update_account_info_child_status(
                &mut account_info,
                is_subject_to_parental_controls,
            );
            modified = child_modified || modified;
        }

        self.store_account(account_id, account_info.clone());
        if !modified {
            return;
        }
        self.save_to_prefs_and_maybe_notify_account_updated(&account_info);
    }

    /// `AccountTrackerService::MaybeNotifyAccountUpdated`. Takes the account by
    /// value, since the callback may stop tracking it. Incomplete accounts are
    /// not reported when `GaiaAccountIdEnforcement` is on.
    fn maybe_notify_account_updated(&self, account_info: TrackedAccountInfo) {
        debug_assert!(!account_info.get_gaia_id().empty());
        if account_info.get_email().is_empty()
            && self
                .environment
                .features
                .is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT)
        {
            // Do not notify about incomplete accounts.
            return;
        }
        // Clone the callback out, so that no borrow is held while it runs.
        let callback = self.on_account_updated_callback.borrow().clone();
        if let Some(callback) = callback {
            callback(&account_info);
        }
    }

    /// `AccountTrackerService::MaybeNotifyAccountRemoved`.
    fn maybe_notify_account_removed(&self, account_info: &TrackedAccountInfo) {
        debug_assert!(!account_info.get_gaia_id().empty());
        if account_info.get_email().is_empty()
            && self
                .environment
                .features
                .is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT)
        {
            // Do not notify about incomplete accounts.
            return;
        }
        let callback = self.on_account_removed_callback.borrow().clone();
        if let Some(callback) = callback {
            callback(account_info);
        }
    }

    /// `AccountTrackerService::StartTrackingAccount`. Starts tracking
    /// `account_id`, which must not be empty. Does nothing if it is tracked.
    pub fn start_tracking_account(&self, account_id: &CoreAccountId) {
        // Checked in debug builds only.
        debug_assert!(!account_id.empty());
        if self.accounts.borrow().contains_key(account_id) {
            return;
        }
        let account_info = if self
            .environment
            .features
            .is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT)
        {
            assert!(!account_id.empty());
            // The Gaia ID is the account ID until the account is seeded. This
            // keeps the Gaia ID set, as the C++ does.
            assert!(!account_id.is_email());
            AccountInfoBuilder::create_with_possibly_empty_gaia_id_and_email(
                &GaiaId::new(account_id.as_str().to_owned()),
                "",
                &self.environment.features,
            )
            .set_account_id(account_id)
            .build(&self.environment.features)
        } else {
            AccountInfoBuilder::create_with_possibly_empty_gaia_id_and_email(
                &GaiaId::default(),
                "",
                &self.environment.features,
            )
            .set_account_id(account_id)
            .build(&self.environment.features)
        };
        self.accounts
            .borrow_mut()
            .insert(account_id.clone(), account_info);
    }

    /// `AccountTrackerService::IsTrackingAccount`.
    pub fn is_tracking_account(&self, account_id: &CoreAccountId) -> bool {
        self.accounts.borrow().contains_key(account_id)
    }

    /// `AccountTrackerService::StopTrackingAccount`. Removes the account from the
    /// tracked accounts, the preferences and the image files. The removed
    /// callback runs when the account had a Gaia ID.
    pub fn stop_tracking_account(&self, account_id: &CoreAccountId) {
        let removed = self.accounts.borrow_mut().remove(account_id);
        if let Some(account_info) = removed {
            self.remove_from_prefs(account_info.get_account_id().as_str());
            self.remove_account_image_from_disk(account_info.get_account_id().as_str());
            if !account_info.get_gaia_id().empty() {
                self.maybe_notify_account_removed(&account_info);
            }
        }
    }

    /// `AccountTrackerService::SaveToPrefsAndMaybeNotifyAccountUpdated`.
    fn save_to_prefs_and_maybe_notify_account_updated(&self, account_info: &TrackedAccountInfo) {
        self.save_to_prefs(account_info);
        if !account_info.get_gaia_id().empty() {
            self.maybe_notify_account_updated(account_info.clone());
        }
    }

    /// `AccountTrackerService::LoadFromPrefs`. Reads the accounts from the
    /// preferences. Accounts that cannot be read are removed from the
    /// preferences, and so are their images.
    fn load_from_prefs(&self) {
        // Read a copy, since the loop may change the preferences.
        let list = self.pref_service.get_list(prefs::ACCOUNT_INFO);
        let mut to_remove: BTreeSet<String> = BTreeSet::new();
        // Accounts whose key is not their account ID (ChromeOS migration).
        let mut accounts_to_migrate: Vec<(TrackedAccountInfo, String)> = Vec::new();
        let enforcement = self
            .environment
            .features
            .is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT);

        for value in &list {
            let Some(dict) = value.as_dict() else {
                continue;
            };
            let Some(account_key) = dict.get(ACCOUNT_ID_KEY).and_then(Value::as_str) else {
                continue;
            };
            let account_key = account_key.to_owned();

            // Ignore empty account ids.
            if account_key.is_empty() {
                to_remove.insert(account_key);
                continue;
            }
            // Ignore incorrectly persisted non-canonical account ids.
            if account_key.contains('@') && account_key != canonicalize_email(&account_key) {
                to_remove.insert(account_key);
                continue;
            }

            if enforcement {
                let Some(deserialized) = self.deserialize(dict) else {
                    to_remove.insert(account_key);
                    continue;
                };
                if self.environment.is_chromeos
                    && deserialized.get_account_id().as_str() != account_key
                {
                    accounts_to_migrate.push((deserialized, account_key));
                    // Do not insert into the accounts yet. The list is read
                    // first, so that accounts that were migrated are not
                    // migrated again.
                    continue;
                }
                let account_id = deserialized.get_account_id().clone();
                let stored = self
                    .accounts
                    .borrow_mut()
                    .entry(account_id)
                    .or_insert(deserialized)
                    .clone();
                self.maybe_notify_account_updated(stored);
            } else {
                let account_id = CoreAccountId::from_string(&account_key);
                self.start_tracking_account(&account_id);
                let mut account_info = self.account_entry(&account_id);
                if let Some(deserialized) = self.deserialize(dict) {
                    account_info = deserialized;
                }
                account_info = AccountInfoBuilder::from_account_info(&account_info)
                    .set_account_id(&account_id)
                    .build(&self.environment.features);
                self.store_account(&account_id, account_info.clone());
                if !account_info.get_gaia_id().empty() {
                    self.maybe_notify_account_updated(account_info);
                }
            }
        }

        // Remove any obsolete prefs.
        for account_id in &to_remove {
            self.remove_from_prefs(account_id);
            self.remove_account_image_from_disk(account_id);
        }

        if self.environment.is_chromeos {
            if enforcement {
                if self.get_migration_state() != AccountIdMigrationState::Done {
                    let no_accounts = self.accounts.borrow().is_empty();
                    if no_accounts && accounts_to_migrate.is_empty() {
                        self.set_migration_state(AccountIdMigrationState::Done);
                    } else {
                        self.set_migration_state(AccountIdMigrationState::InProgress);
                        for (account_info, account_key) in accounts_to_migrate {
                            let account_id = account_info.get_account_id().clone();
                            // Do not overwrite accounts that were already
                            // migrated (in case of a partial migration).
                            let already_there = self.accounts.borrow().contains_key(&account_id);
                            if !already_there {
                                self.save_to_prefs(&account_info);
                                self.store_account(&account_id, account_info.clone());
                                self.maybe_notify_account_updated(account_info);
                            }
                            // Remove the information saved under the old account id.
                            self.remove_from_prefs(&account_key);
                            self.remove_account_image_from_disk(&account_key);
                        }
                    }
                }
                assert!(
                    self.all_accounts_migrated(),
                    "state: {}, accounts = {}",
                    self.get_migration_state() as i32,
                    accounts_to_string(&self.accounts.borrow())
                );
            } else {
                if self.get_migration_state() != AccountIdMigrationState::Done {
                    let new_state = self.compute_new_migration_state();
                    self.set_migration_state(new_state);
                    if new_state == AccountIdMigrationState::InProgress {
                        self.migrate_to_gaia_id();
                    }
                }
                debug_assert!(
                    self.get_migration_state() != AccountIdMigrationState::Done
                        || self.all_accounts_migrated(),
                    "state: {}, accounts = {}",
                    self.get_migration_state() as i32,
                    accounts_to_string(&self.accounts.borrow())
                );
            }
            self.environment.histograms.record(
                "Signin.AccountTracker.GaiaIdMigrationState",
                self.get_migration_state() as i64,
            );
        } else {
            debug_assert!(
                self.all_accounts_migrated(),
                "accounts = {}",
                accounts_to_string(&self.accounts.borrow())
            );
        }

        self.environment.histograms.record(
            "Signin.AccountTracker.CountOfLoadedAccounts",
            self.accounts.borrow().len() as i64,
        );
    }

    /// Reads an account from its dictionary in the preferences. The ChromeOS
    /// and the other platforms read different sets of accounts.
    fn deserialize(&self, dict: &Dict) -> Option<TrackedAccountInfo> {
        if self.environment.is_chromeos {
            deserialize_account_info_for_chromeos(dict, &self.environment.features)
        } else {
            deserialize_account_info(dict, &self.environment.features)
        }
    }

    /// `AccountTrackerService::SaveToPrefs`. Writes the account to its
    /// dictionary in the preferences, creating the dictionary if needed. The
    /// capability overrides are not written.
    fn save_to_prefs(&self, account_info: &TrackedAccountInfo) {
        let serialized = serialize_account_info(account_info);
        let account_id = account_info.get_account_id();
        ScopedListPrefUpdate::new(&self.pref_service, prefs::ACCOUNT_INFO).get(|list| {
            if let Some(dict) = find_or_create_dict_for_account(list, account_id) {
                dict.remove(ACCOUNT_CAPABILITY_OVERRIDES_KEY);
                merge_dict(dict, serialized);
            }
        });
    }

    /// `AccountTrackerService::RemoveFromPrefs`. Removes the dictionary of the
    /// account from the preferences.
    fn remove_from_prefs(&self, account_id: &str) {
        ScopedListPrefUpdate::new(&self.pref_service, prefs::ACCOUNT_INFO).get(|list| {
            list.retain(|value| {
                value
                    .as_dict()
                    .and_then(|dict| dict.get(ACCOUNT_ID_KEY))
                    .and_then(Value::as_str)
                    != Some(account_id)
            });
        });
    }

    /// `AccountTrackerService::GetImagePathFor`. The image of an account is in
    /// the avatar folder under the user data directory.
    fn get_image_path_for(&self, account_id: &str) -> PathBuf {
        self.user_data_dir
            .join(ACCOUNTS_FOLDER)
            .join(AVATAR_IMAGES_FOLDER)
            .join(account_id)
    }

    /// `AccountTrackerService::OnAccountImageLoaded`. Sets the avatar image that
    /// was read from disk. An empty image clears the last downloaded URL, so
    /// that the image is downloaded again.
    fn on_account_image_loaded(&self, account_id: &CoreAccountId, image: Image) {
        let Some(mut account_info) = self.tracked_account(account_id) else {
            return;
        };
        if account_info.get_avatar_image().is_some() {
            // Don't do anything if `account_info` already has an avatar image.
            return;
        }

        let mut should_clear_last_downloaded_avatar_url = false;
        let builder = AccountInfoBuilder::from_account_info(&account_info);
        let builder = if !image.is_empty() {
            builder.set_avatar_image(&image)
        } else {
            // An image failed to load. We want to clear the last downloaded
            // avatar URL so that an image can be downloaded again.
            should_clear_last_downloaded_avatar_url = true;
            builder.set_last_downloaded_avatar_url_with_size("")
        };
        account_info = builder.build(&self.environment.features);
        self.store_account(account_id, account_info.clone());
        if should_clear_last_downloaded_avatar_url {
            // Call `on_account_image_updated()` to clear the last downloaded
            // avatar URL.
            self.on_account_image_updated(account_id, "", true);
        }
        self.maybe_notify_account_updated(account_info);
    }

    /// `AccountTrackerService::LoadAccountImagesFromDisk`. Reads the image of
    /// each account. The replies run later, on the task queue.
    fn load_account_images_from_disk(&self) {
        if !self.image_storage_enabled.get() {
            return;
        }
        let account_ids: Vec<CoreAccountId> = self
            .accounts
            .borrow()
            .values()
            .map(|info| info.get_account_id().clone())
            .collect();
        for account_id in account_ids {
            let image = read_image(&self.get_image_path_for(account_id.as_str()));
            let weak = self.weak_self.clone();
            self.environment.task_queue.post(move || {
                if let Some(tracker) = weak.upgrade() {
                    tracker.on_account_image_loaded(&account_id, image);
                }
            });
        }
    }

    /// `AccountTrackerService::SaveAccountImageToDisk`. Writes the image to
    /// disk. The reply, which records the URL in the preferences if the write
    /// succeeded, runs later, on the task queue.
    fn save_account_image_to_disk(
        &self,
        account_id: &CoreAccountId,
        image: &Image,
        image_url_with_size: &str,
    ) {
        if !self.image_storage_enabled.get() {
            return;
        }
        let png_data = image.as_1x_png_bytes();
        let success = save_image(&png_data, &self.get_image_path_for(account_id.as_str()));
        let weak = self.weak_self.clone();
        let account_id = account_id.clone();
        let image_url_with_size = image_url_with_size.to_owned();
        self.environment.task_queue.post(move || {
            if let Some(tracker) = weak.upgrade() {
                tracker.on_account_image_updated(&account_id, &image_url_with_size, success);
            }
        });
    }

    /// `AccountTrackerService::OnAccountImageUpdated`. Records the URL of the
    /// last downloaded image in the account's dictionary. Does nothing if the
    /// write failed, or if the account has no dictionary.
    fn on_account_image_updated(
        &self,
        account_id: &CoreAccountId,
        image_url_with_size: &str,
        success: bool,
    ) {
        if !success {
            return;
        }
        ScopedListPrefUpdate::new(&self.pref_service, prefs::ACCOUNT_INFO).get(|list| {
            for value in list.iter_mut() {
                let Some(dict) = value.as_dict_mut() else {
                    continue;
                };
                let is_account =
                    dict.get(ACCOUNT_ID_KEY).and_then(Value::as_str) == Some(account_id.as_str());
                if is_account {
                    dict.insert(
                        LAST_DOWNLOADED_IMAGE_URL_WITH_SIZE_KEY.to_owned(),
                        Value::String(image_url_with_size.to_owned()),
                    );
                    break;
                }
            }
        });
    }

    /// `AccountTrackerService::RemoveAccountImageFromDisk`. Deletes the image of
    /// the account. A failure is not reported, as in C++.
    fn remove_account_image_from_disk(&self, account_id: &str) {
        if !self.image_storage_enabled.get() {
            return;
        }
        let _ = std::fs::remove_file(self.get_image_path_for(account_id));
    }

    /// `AccountTrackerService::AreAllAccountsMigrated`. True when every account is
    /// keyed by its Gaia ID.
    fn all_accounts_migrated(&self) -> bool {
        self.accounts
            .borrow()
            .iter()
            .all(|(account_id, info)| account_id.as_str() == info.get_gaia_id().as_str())
    }

    /// `AccountTrackerService::MigrateToGaiaId` (ChromeOS). Keys the accounts by
    /// their Gaia ID instead of their normalized email.
    ///
    /// # Panics
    ///
    /// Panics if `GaiaAccountIdEnforcement` is on (`CHECK`).
    fn migrate_to_gaia_id(&self) {
        assert!(!self
            .environment
            .features
            .is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT));
        debug_assert_eq!(
            self.get_migration_state(),
            AccountIdMigrationState::InProgress
        );

        let snapshot: Vec<(CoreAccountId, TrackedAccountInfo)> = self
            .accounts
            .borrow()
            .iter()
            .map(|(account_id, info)| (account_id.clone(), info.clone()))
            .collect();
        let mut to_remove: Vec<CoreAccountId> = Vec::new();
        let mut migrated_accounts: Vec<TrackedAccountInfo> = Vec::new();
        for (account_id, account_info) in &snapshot {
            let new_account_id = CoreAccountId::from_gaia_id(account_info.get_gaia_id());
            if account_id == &new_account_id {
                continue;
            }

            to_remove.push(account_id.clone());

            // If there is already an account keyed to the current account's
            // Gaia ID, assume this is the result of a partial migration and skip
            // the account that is currently inspected.
            if self.accounts.borrow().contains_key(&new_account_id) {
                continue;
            }

            let new_account_info = AccountInfoBuilder::from_account_info(account_info)
                .set_account_id(&new_account_id)
                .build(&self.environment.features);
            self.save_to_prefs(&new_account_info);
            migrated_accounts.push(new_account_info);
        }

        // Insert the new migrated accounts.
        for new_account_info in migrated_accounts {
            let account_id = new_account_info.get_account_id().clone();
            self.save_to_prefs(&new_account_info);
            self.accounts
                .borrow_mut()
                .entry(account_id)
                .or_insert(new_account_info);
        }

        // Remove any obsolete account.
        for account_id in &to_remove {
            debug_assert!(self.accounts.borrow().contains_key(account_id));
            self.remove_account_image_from_disk(account_id.as_str());
            self.remove_from_prefs(account_id.as_str());
            self.accounts.borrow_mut().remove(account_id);
        }
    }

    /// `AccountTrackerService::ComputeNewMigrationState` (ChromeOS). Returns
    /// `Done` when there are no accounts, and `NotStarted` when an account can
    /// not be migrated.
    ///
    /// # Panics
    ///
    /// Panics if `GaiaAccountIdEnforcement` is on (`CHECK`).
    fn compute_new_migration_state(&self) -> AccountIdMigrationState {
        assert!(!self
            .environment
            .features
            .is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT));
        let accounts = self.accounts.borrow();
        if accounts.is_empty() {
            // If there are no accounts in the account tracker service, then we
            // expect that this is a profile that was never signed in to Chrome.
            // Consider the migration done as there are no accounts to migrate.
            return AccountIdMigrationState::Done;
        }

        let mut migration_required = false;
        for (account_id, info) in accounts.iter() {
            // If there is any non-migratable account, skip migration.
            if account_id.empty() || info.get_gaia_id().empty() {
                return AccountIdMigrationState::NotStarted;
            }
            // Migration is required if at least one account is not keyed to its
            // Gaia ID.
            migration_required |= account_id.as_str() != info.get_gaia_id().as_str();
        }

        if migration_required {
            AccountIdMigrationState::InProgress
        } else {
            AccountIdMigrationState::Done
        }
    }

    /// `AccountTrackerService::SetMigrationState` (ChromeOS). Saves the state to
    /// the preferences.
    fn set_migration_state(&self, state: AccountIdMigrationState) {
        debug_assert!(
            state != AccountIdMigrationState::Done || self.all_accounts_migrated(),
            "state: {:?}, accounts = {}",
            state,
            accounts_to_string(&self.accounts.borrow())
        );
        self.pref_service
            .set_integer(prefs::ACCOUNT_ID_MIGRATION_STATE, state as i32);
    }

    /// `AccountTrackerService::GetMigrationState(const PrefService*)` (ChromeOS).
    fn get_migration_state_from_pref(pref_service: &PrefService) -> AccountIdMigrationState {
        AccountIdMigrationState::from_pref_value(
            pref_service.get_integer(prefs::ACCOUNT_ID_MIGRATION_STATE),
        )
    }

    /// `AccountTrackerService::UpdateAccountInfoChildStatus`. Sets the child
    /// status of `account_info`. The caller saves the account and notifies.
    /// Returns true when the status changed.
    fn update_account_info_child_status(
        &self,
        account_info: &mut TrackedAccountInfo,
        is_child_account: bool,
    ) -> bool {
        let new_status = if is_child_account {
            Tribool::True
        } else {
            Tribool::False
        };
        if account_info.is_child_account() == new_status {
            return false;
        }
        *account_info = AccountInfoBuilder::from_account_info(account_info)
            .set_is_child_account(new_status)
            .build(&self.environment.features);
        true
    }

    /// `AccountTrackerService::UpdateAccountImage`. Sets the avatar image and its
    /// URL on `account_info`, and queues the write of the image to disk. The
    /// caller saves the account to the preferences and notifies.
    fn update_account_image(
        &self,
        account_info: &mut TrackedAccountInfo,
        image_url_with_size: &str,
        image: &Image,
    ) {
        let updated = AccountInfoBuilder::from_account_info(account_info)
            .set_avatar_image(image)
            .set_last_downloaded_avatar_url_with_size(image_url_with_size)
            .build(&self.environment.features);
        *account_info = updated;
        self.save_account_image_to_disk(account_info.get_account_id(), image, image_url_with_size);
    }

    /// Returns a copy of the tracked account, or `None` if it is not tracked.
    fn tracked_account(&self, account_id: &CoreAccountId) -> Option<TrackedAccountInfo> {
        self.accounts.borrow().get(account_id).cloned()
    }

    /// Returns a copy of the account. An account that is not tracked gets an
    /// empty entry, as `accounts_[account_id]` does in C++.
    fn account_entry(&self, account_id: &CoreAccountId) -> TrackedAccountInfo {
        self.accounts
            .borrow_mut()
            .entry(account_id.clone())
            .or_default()
            .clone()
    }

    /// Stores `account_info` as the account `account_id`.
    fn store_account(&self, account_id: &CoreAccountId, account_info: TrackedAccountInfo) {
        self.accounts
            .borrow_mut()
            .insert(account_id.clone(), account_info);
    }
}

/// `signin::SimulateSuccessfulFetchOfAccountInfo`: stores the user info of
/// `account_id`, as a successful fetch would, and sets the enterprise
/// capabilities of the account from `hosted_domain`. The C++ helper reaches the
/// tracker through an `IdentityManager`; here the tracker is given directly.
///
/// # Panics
///
/// Does not store anything if the user info has no valid Gaia ID or email.
/// Panics if the managed state of the account is not the one that was set, as
/// the C++ `CHECK_EQ` does.
#[allow(clippy::too_many_arguments)]
pub fn simulate_successful_fetch_of_account_info(
    tracker: &AccountTrackerService,
    account_id: &CoreAccountId,
    email: &str,
    gaia: &GaiaId,
    hosted_domain: &str,
    full_name: &str,
    given_name: &str,
    locale: &str,
    picture_url: &str,
) {
    let mut user_info = Dict::new();
    user_info.insert("id".to_owned(), Value::from(gaia.as_str()));
    user_info.insert("email".to_owned(), Value::from(email));
    user_info.insert("hd".to_owned(), Value::from(hosted_domain));
    user_info.insert("name".to_owned(), Value::from(full_name));
    user_info.insert("given_name".to_owned(), Value::from(given_name));
    user_info.insert("locale".to_owned(), Value::from(locale));
    user_info.insert("picture".to_owned(), Value::from(picture_url));
    if let Some(account_info) =
        account_info_from_user_info(&user_info, &tracker.environment.features)
    {
        tracker.set_account_info_from_user_info(account_id, &account_info);
    }

    let managed = !hosted_domain.is_empty() && hosted_domain != NO_HOSTED_DOMAIN_FOUND;
    let capabilities = AccountCapabilities::from(BTreeMap::from([
        (
            IS_SUBJECT_TO_ENTERPRISE_POLICIES_CAPABILITY_NAME.to_owned(),
            managed,
        ),
        (
            IS_SUBJECT_TO_ACCOUNT_LEVEL_ENTERPRISE_POLICIES_CAPABILITY_NAME.to_owned(),
            managed,
        ),
    ]));
    tracker.set_account_capabilities(account_id, &capabilities);
    assert_eq!(
        tracker.get_account_info(account_id).is_managed(),
        tribool_from_bool(managed),
        "the managed state of the account is the one that was fetched"
    );
}

/// `signin::SimulateAccountImageFetch`: sets the avatar image of `account_id`,
/// as a completed image fetch does. The C++ helper reaches the tracker through
/// an `IdentityManager`; here the tracker is given directly.
pub fn simulate_account_image_fetch(
    tracker: &AccountTrackerService,
    account_id: &CoreAccountId,
    image_url_with_size: &str,
    image: &Image,
) {
    tracker.set_account_image(account_id, image_url_with_size, image);
}

#[cfg(test)]
mod tests;
