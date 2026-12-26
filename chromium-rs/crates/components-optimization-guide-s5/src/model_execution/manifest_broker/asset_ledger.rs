// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/manifest_broker/asset_ledger`.
//!
//! The ledger keeps the state of each on-demand component in the prefs
//! (`kManifestAssetLedger`), as a dictionary per public key.
//!
//! Differences from the C++:
//! - `base::TimeTicks::Now()` is read from the [`TicksClock`] given to
//!   [`AssetLedger::new`]. The retry backoff methods take the time as an
//!   argument, so that the caller of the backoff reads the clock once.
//! - `PrefService&` is `&PrefService`. The Rust prefs take `&self` for writes.
//! - `base::DictValue` is [`Dict`], and `FindInt`, `FindBool`, `FindString` read
//!   only a value of the matching type, as the C++ does.
//! - `CHECK`s are `assert!`s, with a `# Panics` note. `DCHECK`s are
//!   `debug_assert!`s.
//! - `base::FilePath` is [`PathBuf`].
//! - `base::flat_map` is a [`BTreeMap`], which keeps the same key order.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};
use chromium_mojom::components::optimization_guide::public::mojom::model_broker_debug::{
    BrokerAssetInfo, BrokerAssetState,
};
use chromium_proto::components::optimization_guide::proto::manifest::OnDemandComponent;
use components_optimization_guide_s1::on_device_model_names::{
    convert_component_key_to_enum, convert_int_to_base_model, OnDeviceBaseModel,
};
use components_optimization_guide_s1::on_device_prefs::localstate::{
    LAST_TIME_ELIGIBLE_FOR_ON_DEVICE_MODEL_DOWNLOAD, MANIFEST_ASSET_LEDGER,
};
use components_optimization_guide_s3::on_device_capability::ModelInstallState;
use components_optimization_guide_s4::manifest::{
    get_base_model_for_component, Manifest, UninstallReason,
};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_update_client_s1::version::Version;

use crate::model_execution::on_device_telemetry_logger::TicksClock;

/// `kInitialDownloadRetryDelay`: the initial retry delay after a failed
/// foreground download attempt.
pub const INITIAL_DOWNLOAD_RETRY_DELAY: TimeDelta = TimeDelta::from_minutes(5);

/// `kMaxDownloadRetryDelay`: the maximum retry delay.
pub const MAX_DOWNLOAD_RETRY_DELAY: TimeDelta = TimeDelta::from_hours(6);

// Keys for the ledger dictionary.
const ASSET_ID_KEY: &str = "asset_id";
// Stores `proto::ModelId` integer values (matching `OnDeviceBaseModel`).
const MODEL_ID_KEY: &str = "model_id";
const REQUESTED_VERSION_KEY: &str = "requested_version";
const INSTALLED_VERSION_KEY: &str = "installed_version";
const INSTALL_STATE_KEY: &str = "install_state";
const PENDING_UNINSTALL_OBSOLETE_KEY: &str = "pending_uninstall_obsolete";

// We use a dummy "requested version" for the ledger when we've started an
// uninstall of a version. This means it may still require cleanup, but we
// can't treat it as an installation of any real version.
const UNINSTALLING_VERSION: &str = "uninstalling";

fn is_obsolete_uninstall_reason(reason: UninstallReason) -> bool {
    matches!(
        reason,
        UninstallReason::Obsolete | UninstallReason::TargetVersionChanged
    )
}

/// The C++ `DictValue::FindString`, which reads only a string value.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    match dict.get(key) {
        Some(Value::String(value)) => Some(value.as_str()),
        _ => None,
    }
}

/// The C++ `DictValue::FindInt`, which reads only an int value.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    match dict.get(key) {
        Some(Value::Int(value)) => Some(*value),
        _ => None,
    }
}

/// The C++ `DictValue::FindBool`, which reads only a bool value.
fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    match dict.get(key) {
        Some(Value::Bool(value)) => Some(*value),
        _ => None,
    }
}

/// `AssetLedger::DownloadRetryBackoff`: per-component exponential backoff after
/// failed foreground downloads, while ensuring downloads interrupted by a
/// metered connection change do not arm failure backoff.
#[derive(Clone, Debug)]
pub struct DownloadRetryBackoff {
    next_retry_time: TimeTicks,
    current_retry_delay: TimeDelta,
    interrupted_by_metered_change: bool,
}

impl Default for DownloadRetryBackoff {
    fn default() -> Self {
        Self {
            next_retry_time: TimeTicks::default(),
            current_retry_delay: INITIAL_DOWNLOAD_RETRY_DELAY,
            interrupted_by_metered_change: false,
        }
    }
}

impl DownloadRetryBackoff {
    /// Whether the component is currently within a retry backoff window at `now`
    /// (`IsActive`, which reads `TimeTicks::Now()` in C++).
    pub fn is_active(&self, now: TimeTicks) -> bool {
        !self.next_retry_time.is_null() && now < self.next_retry_time
    }

    /// The time before which no retry starts.
    pub fn next_retry_time(&self) -> TimeTicks {
        self.next_retry_time
    }

    /// `OnDownloadStarted`.
    pub fn on_download_started(&mut self) {
        self.interrupted_by_metered_change = false;
    }

    /// `OnMeteredConnectionChanged`.
    pub fn on_metered_connection_changed(&mut self, is_downloading: bool) {
        self.reset();
        if is_downloading {
            self.interrupted_by_metered_change = true;
        }
    }

    /// Updates backoff state after an incomplete foreground download finishes
    /// at `now`. Returns true if the download was interrupted by a temporary
    /// metered transition and should be retried immediately now that the
    /// connection is unmetered again.
    pub fn on_download_incomplete(&mut self, now: TimeTicks, is_connection_metered: bool) -> bool {
        let was_interrupted = std::mem::replace(&mut self.interrupted_by_metered_change, false);
        if was_interrupted || is_connection_metered {
            self.reset();
            return was_interrupted && !is_connection_metered;
        }
        self.next_retry_time = now + self.current_retry_delay;
        // The C++ TimeDelta multiplication saturates.
        let doubled =
            TimeDelta::from_micros(self.current_retry_delay.in_micros().saturating_mul(2));
        self.current_retry_delay = std::cmp::min(doubled, MAX_DOWNLOAD_RETRY_DELAY);
        false
    }

    /// Clears any pending retry backoff and resets the retry delay to
    /// `INITIAL_DOWNLOAD_RETRY_DELAY`.
    pub fn reset(&mut self) {
        self.next_retry_time = TimeTicks::default();
        self.current_retry_delay = INITIAL_DOWNLOAD_RETRY_DELAY;
        self.interrupted_by_metered_change = false;
    }
}

/// A confirmed on-disk install of the requested version, in memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmedInstall {
    pub dir: PathBuf,
    pub version: Version,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegistrationState {
    NotRegistered,
    Registering,
    Registered,
    Uninstalling,
}

/// `AssetLedger::ComponentContext`: the current state of a component.
/// Mutations are made through [`AssetLedger`], so that the in-memory state and
/// the persisted prefs stay in sync.
#[derive(Clone, Debug)]
pub struct ComponentContext {
    // Persistent state (saved to prefs).
    asset_id: String,
    base_model: OnDeviceBaseModel,
    requested_version: String,
    installed_version: Option<String>,
    install_state: ModelInstallState,
    // Whether an in-flight/interrupted uninstall should transition `Installed`
    // to `UninstalledObsolete` rather than `Uninstalled`.
    pending_uninstall_obsolete: bool,

    // Transient state (in memory).
    registration_state: RegistrationState,
    is_downloading_on_demand: bool,
    confirmed_install: Option<ConfirmedInstall>,
    // Bitmask of `ManifestAssetManager::RegistrationMode` values logged since the
    // last `SetRegistering()`.
    logged_registration_modes: u8,
    retry_backoff: DownloadRetryBackoff,
}

impl Default for ComponentContext {
    fn default() -> Self {
        Self {
            asset_id: String::new(),
            base_model: OnDeviceBaseModel::Unknown,
            requested_version: String::new(),
            installed_version: None,
            install_state: ModelInstallState::NeverInstalled,
            pending_uninstall_obsolete: false,
            registration_state: RegistrationState::NotRegistered,
            is_downloading_on_demand: false,
            confirmed_install: None,
            logged_registration_modes: 0,
            retry_backoff: DownloadRetryBackoff::default(),
        }
    }
}

impl ComponentContext {
    /// Whether there is registered or on-disk state that may require uninstall.
    pub fn needs_cleanup(&self) -> bool {
        !self.requested_version.is_empty()
    }

    /// Whether `requested_version` holds a real version string rather than being
    /// empty or holding the "uninstalling" cleanup sentinel.
    pub fn has_valid_requested_version(&self) -> bool {
        !self.requested_version.is_empty() && self.requested_version != UNINSTALLING_VERSION
    }

    /// Whether `requested_version` is confirmed ready in memory.
    pub fn is_ready(&self) -> bool {
        match &self.confirmed_install {
            Some(install) => install.version.get_string() == self.requested_version,
            None => false,
        }
    }

    /// Whether `target_version` is confirmed ready to serve in memory right now.
    pub fn is_ready_for(&self, target_version: &str) -> bool {
        self.is_ready() && self.requested_version == target_version
    }

    /// Returns the install directory if `is_ready_for(target_version)`.
    pub fn get_ready_install_dir(&self, target_version: &str) -> Option<PathBuf> {
        if !self.is_ready_for(target_version) {
            return None;
        }
        self.confirmed_install
            .as_ref()
            .map(|install| install.dir.clone())
    }

    /// Whether `target_version` is currently installed on disk according to this
    /// ledger (either confirmed in memory or persisted from a prior session).
    /// Returns false during an in-progress upgrade to `target_version` until
    /// `target_version` itself becomes ready, and false while uninstalling.
    pub fn is_installed_for(&self, target_version: &str) -> bool {
        self.installed_version.as_deref() == Some(target_version)
    }

    /// Whether an on-disk install directory and version have been confirmed in
    /// this session (may be an older version while upgrading).
    pub fn has_confirmed_install(&self) -> bool {
        self.confirmed_install.is_some()
    }

    pub fn asset_id(&self) -> &str {
        &self.asset_id
    }

    pub fn base_model(&self) -> OnDeviceBaseModel {
        self.base_model
    }

    pub fn requested_version(&self) -> &str {
        &self.requested_version
    }

    pub fn installed_version(&self) -> Option<&str> {
        self.installed_version.as_deref()
    }

    pub fn install_state(&self) -> ModelInstallState {
        self.install_state
    }

    pub fn is_registered(&self) -> bool {
        self.registration_state == RegistrationState::Registered
    }

    pub fn is_registering(&self) -> bool {
        self.registration_state == RegistrationState::Registering
    }

    pub fn is_uninstalling(&self) -> bool {
        self.registration_state == RegistrationState::Uninstalling
    }

    pub fn is_downloading_on_demand(&self) -> bool {
        self.is_downloading_on_demand
    }

    pub fn confirmed_install(&self) -> Option<&ConfirmedInstall> {
        self.confirmed_install.as_ref()
    }

    pub fn retry_backoff(&self) -> &DownloadRetryBackoff {
        &self.retry_backoff
    }

    /// `ToBrokerAssetState`.
    pub fn to_broker_asset_state(&self) -> BrokerAssetState {
        match self.registration_state {
            RegistrationState::Uninstalling => BrokerAssetState::kUninstalling,
            RegistrationState::Registering => {
                if self.is_ready() {
                    BrokerAssetState::kReady
                } else {
                    BrokerAssetState::kRegistering
                }
            }
            RegistrationState::Registered => {
                if self.is_ready() {
                    BrokerAssetState::kReady
                } else if self.is_downloading_on_demand {
                    BrokerAssetState::kForegroundInstalling
                } else {
                    BrokerAssetState::kNotInstalled
                }
            }
            RegistrationState::NotRegistered => BrokerAssetState::kNotInstalled,
        }
    }

    /// `ToBrokerAssetInfo`. `target` is the component of the manifest, if the
    /// manifest still lists it; its target version is then reported.
    pub fn to_broker_asset_info(&self, target: Option<&OnDemandComponent>) -> BrokerAssetInfo {
        let version = match target {
            Some(target) => target.target_version.clone(),
            None => self.requested_version.clone(),
        };
        let error = match &self.confirmed_install {
            Some(install) if self.requested_version != install.version.get_string() => Some(
                format!("Mismatched version: {}", install.version.get_string()),
            ),
            _ => None,
        };
        BrokerAssetInfo {
            name: self.asset_id.clone(),
            version: Some(version),
            state: self.to_broker_asset_state(),
            error,
            ..BrokerAssetInfo::default()
        }
    }

    /// `CheckInvariants`. The C++ `DCHECK`s are `debug_assert!`s here.
    fn check_invariants(&self) {
        // An on-demand download only runs while registered and not yet ready.
        debug_assert!(!self.is_downloading_on_demand || (self.is_registered() && !self.is_ready()));
        // A confirmed in-memory install only exists while registered or
        // registering, and always matches `installed_version` and `Installed`.
        debug_assert!(
            self.confirmed_install.is_none()
                || ((self.is_registered() || self.is_registering())
                    && self
                        .confirmed_install
                        .as_ref()
                        .is_some_and(|install| install.version.is_valid()
                            && self.installed_version.as_deref()
                                == Some(install.version.get_string().as_str()))
                    && self.install_state == ModelInstallState::Installed)
        );
        // Once registration completes, persisted `installed_version` reflects the
        // confirmed in-memory install exactly.
        debug_assert!(
            !self.is_registered()
                || self.installed_version
                    == self
                        .confirmed_install
                        .as_ref()
                        .map(|install| install.version.get_string())
        );
        debug_assert!(self
            .installed_version
            .as_ref()
            .is_none_or(|installed| !installed.is_empty() && self.has_valid_requested_version()));
        debug_assert!(
            !(self.is_registered() || self.is_registering()) || self.has_valid_requested_version()
        );
        debug_assert!(
            !self.is_uninstalling()
                || (self.requested_version == UNINSTALLING_VERSION
                    && self.installed_version.is_none())
        );
        // Checked against `UNINSTALLING_VERSION` rather than `is_uninstalling()`
        // because an interrupted uninstall reloads as `NotRegistered` until resumed.
        debug_assert!(
            !self.pending_uninstall_obsolete || self.requested_version == UNINSTALLING_VERSION
        );
    }

    /// `MarkRegistrationModeLogged`.
    ///
    /// # Panics
    ///
    /// Panics if `mode` is not in `0..8` (`CHECK`).
    pub fn mark_registration_mode_logged(&mut self, mode: i32) -> bool {
        assert!((0..8).contains(&mode), "registration mode out of range");
        let mask = 1u8 << mode;
        if self.logged_registration_modes & mask != 0 {
            return false;
        }
        self.logged_registration_modes |= mask;
        true
    }

    fn set_asset_id(&mut self, asset_id: &str) {
        self.asset_id = asset_id.to_owned();
    }

    fn set_base_model(&mut self, base_model: OnDeviceBaseModel) {
        self.base_model = base_model;
    }

    /// `SetUninstallComplete`. Returns whether `install_state` left `Installed`.
    fn set_uninstall_complete(&mut self) -> bool {
        // A registration could be mid-flight if this was uninstalled externally.
        // We still expect the new registration to finish in that case.
        if !self.is_registering() {
            self.registration_state = RegistrationState::NotRegistered;
            self.requested_version.clear();
        }
        self.is_downloading_on_demand = false;
        self.confirmed_install = None;
        self.installed_version = None;
        self.logged_registration_modes = 0;
        self.retry_backoff.reset();
        let is_obsolete = std::mem::replace(&mut self.pending_uninstall_obsolete, false);
        // Keep `NeverInstalled` when cleaning up incomplete registrations.
        let mut was_installed = false;
        if self.install_state == ModelInstallState::Installed {
            self.install_state = if is_obsolete {
                ModelInstallState::UninstalledObsolete
            } else {
                ModelInstallState::Uninstalled
            };
            was_installed = true;
        }
        self.check_invariants();
        was_installed
    }

    /// `SetRegistering`.
    ///
    /// # Panics
    ///
    /// Panics if `target_version` is empty or is the uninstalling sentinel, or if
    /// the component is already registering or uninstalling (`CHECK`s).
    fn set_registering(&mut self, target_version: &str) {
        assert!(!target_version.is_empty());
        assert_ne!(target_version, UNINSTALLING_VERSION);
        assert!(!self.is_registering() && !self.is_uninstalling());
        self.registration_state = RegistrationState::Registering;
        self.is_downloading_on_demand = false;
        self.requested_version = target_version.to_owned();
        self.confirmed_install = None;
        self.pending_uninstall_obsolete = false;
        self.logged_registration_modes = 0;
        self.retry_backoff.reset();
        self.check_invariants();
    }

    /// `SetRegistered`. Returns whether the persisted `installed_version` was
    /// cleared.
    ///
    /// # Panics
    ///
    /// Panics if the component is not registering (`CHECK`).
    fn set_registered(&mut self) -> bool {
        assert!(self.is_registering());
        self.registration_state = RegistrationState::Registered;
        let mut persisted_changed = false;
        // `on_asset_ready` runs before `InstallerRegistered()` when a valid version
        // is on disk. If it did not run, nothing is installed on disk.
        if self.confirmed_install.is_none() && self.installed_version.is_some() {
            self.installed_version = None;
            persisted_changed = true;
        }
        self.check_invariants();
        persisted_changed
    }

    /// `SetOnDemandDownloading`.
    ///
    /// # Panics
    ///
    /// Panics unless the component is registered, not downloading and not ready
    /// (`CHECK`).
    fn set_on_demand_downloading(&mut self) {
        assert!(self.is_registered() && !self.is_downloading_on_demand && !self.is_ready());
        self.is_downloading_on_demand = true;
        self.retry_backoff.on_download_started();
        self.check_invariants();
    }

    /// `OnDownloadIncomplete` of the component, which returns whether the download
    /// should be retried right away.
    ///
    /// # Panics
    ///
    /// Panics unless the component is downloading on demand (`CHECK`).
    fn on_download_incomplete(&mut self, now: TimeTicks, is_connection_metered: bool) -> bool {
        assert!(self.is_downloading_on_demand);
        self.is_downloading_on_demand = false;
        let retry_immediately = self
            .retry_backoff
            .on_download_incomplete(now, is_connection_metered);
        self.check_invariants();
        retry_immediately
    }

    /// `OnAssetReady`. Returns `(previous_install_state, persisted_changed)`.
    ///
    /// # Panics
    ///
    /// Panics if `version` is not valid, or the component is neither registered
    /// nor registering (`CHECK`s).
    fn on_asset_ready(
        &mut self,
        install_dir: &Path,
        version: &Version,
    ) -> (ModelInstallState, bool) {
        assert!(version.is_valid());
        assert!(self.is_registered() || self.is_registering());
        self.confirmed_install = Some(ConfirmedInstall {
            dir: install_dir.to_path_buf(),
            version: version.clone(),
        });
        if self.is_ready() {
            self.is_downloading_on_demand = false;
            self.retry_backoff.reset();
        }
        let version_str = version.get_string();
        let mut persisted_changed = self.installed_version.as_deref() != Some(version_str.as_str());
        self.installed_version = Some(version_str);
        debug_assert!(!self.pending_uninstall_obsolete);
        let previous_install_state =
            std::mem::replace(&mut self.install_state, ModelInstallState::Installed);
        if previous_install_state != ModelInstallState::Installed {
            persisted_changed = true;
        }
        self.check_invariants();
        (previous_install_state, persisted_changed)
    }

    /// `SetUninstalling`.
    ///
    /// # Panics
    ///
    /// Panics if the component is registering or already uninstalling (`CHECK`).
    fn set_uninstalling(&mut self, reason: UninstallReason) {
        assert!(!self.is_registering() && !self.is_uninstalling());
        let resuming_uninstall = self.requested_version == UNINSTALLING_VERSION;
        self.registration_state = RegistrationState::Uninstalling;
        self.is_downloading_on_demand = false;
        self.requested_version = UNINSTALLING_VERSION.to_owned();
        self.confirmed_install = None;
        self.installed_version = None;
        self.retry_backoff.reset();
        // Preserve any persisted obsolete disposition when resuming an interrupted
        // uninstall after a restart (even if the component is absent under an
        // uninstall manifest such as `InsufficientDisk`).
        if !resuming_uninstall {
            self.pending_uninstall_obsolete = is_obsolete_uninstall_reason(reason);
        }
        self.check_invariants();
    }

    /// `SetOrphaned`.
    ///
    /// # Panics
    ///
    /// Panics unless the component is not registered and has no requested version,
    /// and `version` is valid when present (`CHECK`s).
    fn set_orphaned(&mut self, version: Option<&Version>) {
        assert!(self.registration_state == RegistrationState::NotRegistered);
        assert!(self.requested_version.is_empty());
        assert!(version.is_none_or(Version::is_valid));
        self.pending_uninstall_obsolete = false;
        match version {
            Some(version) => {
                self.requested_version = version.get_string();
                self.installed_version = Some(version.get_string());
                self.install_state = ModelInstallState::Installed;
            }
            None => {
                // Directory exists on disk with no single usable version; mark for
                // cleanup without recording it as installed.
                self.requested_version = UNINSTALLING_VERSION.to_owned();
                self.installed_version = None;
            }
        }
        self.check_invariants();
    }

    /// `FromValue`: reads the prefs entry of a component.
    fn from_value(value: &Dict) -> ComponentContext {
        let mut context = ComponentContext::default();
        if let Some(id) = find_string(value, ASSET_ID_KEY) {
            context.asset_id = id.to_owned();
        }
        let base_model = find_int(value, MODEL_ID_KEY).and_then(convert_int_to_base_model);
        match base_model {
            Some(base_model) if base_model != OnDeviceBaseModel::Unknown => {
                context.base_model = base_model;
            }
            _ => {
                // Fallback for persisted ledger entries written before `MODEL_ID_KEY`
                // was stored. Active entries are backfilled on next
                // registration/uninstall, but already-uninstalled/retired entries are
                // never rewritten on disk; only `get_model_install_state()` reads
                // those entries directly from prefs.
                // Remove once pre-existing ledger entries (crbug.com/582309438)
                // without `MODEL_ID_KEY` no longer need to be recognized.
                context.base_model = convert_component_key_to_enum(context.asset_id.as_bytes());
            }
        }
        if let Some(version) = find_string(value, REQUESTED_VERSION_KEY) {
            context.requested_version = version.to_owned();
        }
        if let Some(state) = find_int(value, INSTALL_STATE_KEY) {
            // Already migrated; read the persisted `ModelInstallState`.
            if (0..=ModelInstallState::MAX_VALUE as i32).contains(&state) {
                if let Some(install_state) = install_state_from_i32(state) {
                    context.install_state = install_state;
                }
            }
        } else if context.has_valid_requested_version() {
            // Populate missing `install_state` as `Installed` for active entries.
            context.install_state = ModelInstallState::Installed;
        }

        if context.has_valid_requested_version() {
            if let Some(installed) = find_string(value, INSTALLED_VERSION_KEY) {
                if !installed.is_empty() {
                    context.installed_version = Some(installed.to_owned());
                }
            } else if context.install_state == ModelInstallState::Installed {
                // Backfill `installed_version` for entries written before it was stored.
                context.installed_version = Some(context.requested_version.clone());
            }
        }

        if context.requested_version == UNINSTALLING_VERSION {
            context.pending_uninstall_obsolete =
                find_bool(value, PENDING_UNINSTALL_OBSOLETE_KEY).unwrap_or(false);
        }

        context.check_invariants();
        context
    }

    /// `ToValue`: writes the prefs entry of a component.
    fn to_value(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            ASSET_ID_KEY.to_owned(),
            Value::String(self.asset_id.clone()),
        );
        if self.base_model != OnDeviceBaseModel::Unknown {
            dict.insert(MODEL_ID_KEY.to_owned(), Value::Int(self.base_model as i32));
        }
        dict.insert(
            REQUESTED_VERSION_KEY.to_owned(),
            Value::String(self.requested_version.clone()),
        );
        // Always write "" when unset so `from_value()` skips legacy backfill.
        dict.insert(
            INSTALLED_VERSION_KEY.to_owned(),
            Value::String(self.installed_version.clone().unwrap_or_default()),
        );
        dict.insert(
            INSTALL_STATE_KEY.to_owned(),
            Value::Int(self.install_state as i32),
        );
        if self.pending_uninstall_obsolete {
            dict.insert(PENDING_UNINSTALL_OBSOLETE_KEY.to_owned(), Value::Bool(true));
        }
        dict
    }
}

/// `static_cast<ModelInstallState>(int)` for the values that are listed.
fn install_state_from_i32(value: i32) -> Option<ModelInstallState> {
    match value {
        0 => Some(ModelInstallState::NeverInstalled),
        1 => Some(ModelInstallState::Installed),
        2 => Some(ModelInstallState::Uninstalled),
        3 => Some(ModelInstallState::UninstalledObsolete),
        _ => None,
    }
}

/// `AssetLedger`: persists component contexts and base model installation
/// history in the prefs.
pub struct AssetLedger<'a> {
    local_state: &'a PrefService,
    clock: Rc<dyn TicksClock>,
    component_contexts: BTreeMap<String, ComponentContext>,
}

impl<'a> AssetLedger<'a> {
    /// The constructor. `clock` is read for `TimeTicks::Now()`.
    pub fn new(local_state: &'a PrefService, clock: Rc<dyn TicksClock>) -> Self {
        Self {
            local_state,
            clock,
            component_contexts: BTreeMap::new(),
        }
    }

    /// Loads all persistent contexts from prefs, used in initialization.
    pub fn load(&mut self) {
        self.component_contexts.clear();
        let ledger_dict = self.local_state.get_dict(MANIFEST_ASSET_LEDGER);
        for (public_key, value) in &ledger_dict {
            let Some(entry_dict) = value.as_dict() else {
                continue;
            };
            self.component_contexts
                .entry(public_key.clone())
                .or_insert_with(|| ComponentContext::from_value(entry_dict));
        }
    }

    /// The tracked contexts, by public key.
    pub fn contexts(&self) -> &BTreeMap<String, ComponentContext> {
        &self.component_contexts
    }

    /// The context of `public_key`, if it is tracked.
    pub fn get_context(&self, public_key: &str) -> Option<&ComponentContext> {
        self.component_contexts.get(public_key)
    }

    /// Ensures the ledger tracks all on-demand components in `manifest` and
    /// persists updated asset IDs and base models for contexts with existing
    /// install/cleanup state.
    pub fn track_assets(&mut self, manifest: &Manifest) {
        let mut keys_to_save: Vec<String> = Vec::new();
        for (asset_id, component) in &manifest.get_assets().on_demand_components {
            let base_model = get_base_model_for_component(asset_id, component);
            let context = self.get_or_create_context(&component.public_key);
            if (context.asset_id != *asset_id || context.base_model != base_model)
                && (context.needs_cleanup()
                    || context.install_state != ModelInstallState::NeverInstalled)
            {
                keys_to_save.push(component.public_key.clone());
            }
            context.set_asset_id(asset_id);
            context.set_base_model(base_model);
        }
        if !keys_to_save.is_empty() {
            self.save_contexts(&keys_to_save);
        }
    }

    /// Marks registration in flight for `target_version`, clearing any confirmed
    /// in-memory install and transient download/retry state.
    ///
    /// # Panics
    ///
    /// Panics if `public_key` is not tracked, or see [`ComponentContext`] (`CHECK`).
    pub fn set_registering(&mut self, public_key: &str, target_version: &str) {
        self.get_mutable_context_checked(public_key)
            .set_registering(target_version);
        self.save_contexts(&[public_key.to_owned()]);
    }

    /// Completes an in-flight registration. Clears any stale persisted
    /// `installed_version` if `on_asset_ready` did not confirm an on-disk install
    /// during registration.
    ///
    /// # Panics
    ///
    /// Panics if `public_key` is not tracked (`CHECK`).
    pub fn set_registered(&mut self, public_key: &str) {
        if self
            .get_mutable_context_checked(public_key)
            .set_registered()
        {
            self.save_contexts(&[public_key.to_owned()]);
        }
    }

    /// Marks a foreground on-demand download as active for a registered,
    /// non-ready component.
    ///
    /// # Panics
    ///
    /// Panics if `public_key` is not tracked (`CHECK`).
    pub fn set_on_demand_downloading(&mut self, public_key: &str) {
        self.get_mutable_context_checked(public_key)
            .set_on_demand_downloading();
    }

    /// Records any valid confirmed on-disk install and marks `install_state` as
    /// `Installed`, even if `version` does not match `requested_version` (which
    /// can make `is_ready()` false). Clears foreground download state and retry
    /// backoff when `version` matches `requested_version`. Returns the previous
    /// `ModelInstallState`.
    ///
    /// # Panics
    ///
    /// Panics if `public_key` is not tracked, or `version` is not valid (`CHECK`).
    pub fn on_asset_ready(
        &mut self,
        public_key: &str,
        install_dir: &Path,
        version: &Version,
    ) -> ModelInstallState {
        let (previous_install_state, persisted_changed) = self
            .get_mutable_context_checked(public_key)
            .on_asset_ready(install_dir, version);
        if persisted_changed {
            self.save_contexts(&[public_key.to_owned()]);
        }
        previous_install_state
    }

    /// Marks an uninstall in flight and persists the uninstalling sentinel and
    /// obsolete disposition for `reason` (preserving any persisted obsolete
    /// disposition when resuming an interrupted uninstall).
    ///
    /// # Panics
    ///
    /// Panics if `public_key` is not tracked (`CHECK`).
    pub fn set_uninstalling(&mut self, public_key: &str, reason: UninstallReason) {
        self.get_mutable_context_checked(public_key)
            .set_uninstalling(reason);
        self.save_contexts(&[public_key.to_owned()]);
    }

    /// Resets the context after the component was uninstalled (or unregistered by
    /// the component updater); an in-flight registration is left to complete.
    /// Returns whether `install_state` transitioned out of `Installed`.
    ///
    /// # Panics
    ///
    /// Panics if `public_key` is not tracked (`CHECK`).
    pub fn set_uninstall_complete(&mut self, public_key: &str) -> bool {
        let was_installed = self
            .get_mutable_context_checked(public_key)
            .set_uninstall_complete();
        self.save_contexts(&[public_key.to_owned()]);
        was_installed
    }

    /// Records an untracked on-disk component discovered during orphan scanning,
    /// creating a ledger entry if `public_key` is absent. Marks the entry as
    /// installed when `version` is present, or for cleanup only when absent.
    ///
    /// # Panics
    ///
    /// Panics if the entry is not in a state that can be orphaned, see
    /// [`ComponentContext`] (`CHECK`).
    pub fn set_orphaned(&mut self, public_key: &str, version: Option<&Version>) {
        self.get_or_create_context(public_key).set_orphaned(version);
        self.save_contexts(&[public_key.to_owned()]);
    }

    /// Marks `mode` (a `ManifestAssetManager::RegistrationMode` value) as logged
    /// for the current registration of `public_key`. Returns true if it had not
    /// been logged since the last `set_registering()`.
    ///
    /// # Panics
    ///
    /// Panics if `public_key` is not tracked, or `mode` is out of range (`CHECK`s).
    pub fn mark_registration_mode_logged(&mut self, public_key: &str, mode: i32) -> bool {
        self.get_mutable_context_checked(public_key)
            .mark_registration_mode_logged(mode)
    }

    /// Clears any pending foreground download retry backoff for `public_key`.
    ///
    /// # Panics
    ///
    /// Panics if `public_key` is not tracked (`CHECK`).
    pub fn reset_retry_backoff(&mut self, public_key: &str) {
        self.get_mutable_context_checked(public_key)
            .retry_backoff
            .reset();
    }

    /// Clears foreground download state and updates retry backoff after an
    /// incomplete on-demand download. Returns true if the download was interrupted
    /// by a temporary metered transition and the caller should retry immediately.
    ///
    /// # Panics
    ///
    /// Panics if `public_key` is not tracked, or it is not downloading on demand
    /// (`CHECK`s).
    pub fn on_download_incomplete(
        &mut self,
        public_key: &str,
        is_connection_metered: bool,
    ) -> bool {
        let now = self.clock.now();
        self.get_mutable_context_checked(public_key)
            .on_download_incomplete(now, is_connection_metered)
    }

    /// Resets retry backoff across tracked contexts on meteredness changes and
    /// marks any active foreground downloads as interrupted.
    pub fn on_metered_connection_changed(&mut self) {
        for context in self.component_contexts.values_mut() {
            let is_downloading = context.is_downloading_on_demand;
            context
                .retry_backoff
                .on_metered_connection_changed(is_downloading);
        }
    }

    /// The install state of `model` according to the prefs.
    pub fn get_model_install_state(
        local_state: &PrefService,
        model: OnDeviceBaseModel,
    ) -> ModelInstallState {
        if model == OnDeviceBaseModel::Unknown {
            return ModelInstallState::NeverInstalled;
        }
        let mut result = ModelInstallState::NeverInstalled;
        let ledger = local_state.get_dict(MANIFEST_ASSET_LEDGER);
        for value in ledger.values() {
            let Some(dict) = value.as_dict() else {
                continue;
            };
            let context = ComponentContext::from_value(dict);
            if context.base_model() != model {
                continue;
            }
            if context.install_state() == ModelInstallState::Installed {
                return ModelInstallState::Installed;
            }
            if context.install_state() == ModelInstallState::UninstalledObsolete {
                result = ModelInstallState::UninstalledObsolete;
            } else if context.install_state() == ModelInstallState::Uninstalled
                && result == ModelInstallState::NeverInstalled
            {
                result = ModelInstallState::Uninstalled;
            }
        }
        result
    }

    /// Returns whether any asset in `MANIFEST_ASSET_LEDGER` is currently installed
    /// and not in the process of uninstalling. Ignores legacy download timestamps,
    /// which are never cleared after uninstall.
    pub fn has_any_installed_model(local_state: &PrefService) -> bool {
        any_ledger_entry(local_state, |context| {
            context.install_state() == ModelInstallState::Installed
                && context.has_valid_requested_version()
        })
    }

    /// Returns whether the client currently has or previously had an on-device
    /// model installed (via either `MANIFEST_ASSET_LEDGER` or the legacy
    /// `LAST_TIME_ELIGIBLE_FOR_ON_DEVICE_MODEL_DOWNLOAD` pref). Retaining
    /// previously uninstalled entries keeps opted-out clients in install-exposed
    /// metric slices after disabling the setting triggers uninstall.
    pub fn has_ever_installed_model(local_state: &PrefService) -> bool {
        if any_ledger_entry(local_state, |context| {
            context.install_state() != ModelInstallState::NeverInstalled
        }) {
            return true;
        }
        local_state.get_time(LAST_TIME_ELIGIBLE_FOR_ON_DEVICE_MODEL_DOWNLOAD)
            != Time::from_origin(TimeDelta::MIN)
    }

    /// `GetMutableContextChecked`.
    ///
    /// # Panics
    ///
    /// Panics if `public_key` is not tracked (`CHECK`).
    fn get_mutable_context_checked(&mut self, public_key: &str) -> &mut ComponentContext {
        self.component_contexts
            .get_mut(public_key)
            .unwrap_or_else(|| panic!("component {public_key} is not tracked"))
    }

    /// `GetOrCreateContext`.
    fn get_or_create_context(&mut self, public_key: &str) -> &mut ComponentContext {
        self.component_contexts
            .entry(public_key.to_owned())
            .or_default()
    }

    /// `SaveContexts`: writes the contexts of `public_keys` to the prefs.
    fn save_contexts(&self, public_keys: &[String]) {
        // The C++ scoped update writes when it is destroyed.
        let mut update = ScopedDictPrefUpdate::new(self.local_state, MANIFEST_ASSET_LEDGER);
        update.get(|dict| {
            for public_key in public_keys {
                if let Some(context) = self.component_contexts.get(public_key) {
                    dict.insert(public_key.clone(), Value::Dict(context.to_value()));
                }
            }
        });
    }
}

/// `AssetLedger::AnyLedgerEntry`: whether a prefs entry satisfies `predicate`.
fn any_ledger_entry(
    local_state: &PrefService,
    predicate: impl Fn(&ComponentContext) -> bool,
) -> bool {
    let ledger = local_state.get_dict(MANIFEST_ASSET_LEDGER);
    ledger.values().any(|value| match value.as_dict() {
        Some(dict) => predicate(&ComponentContext::from_value(dict)),
        None => false,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::rc::Rc;

    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::value::Dict;
    use chromium_proto::components::optimization_guide::proto::manifest as pb;
    use components_optimization_guide_s1::on_device_prefs::localstate::LAST_TIME_ELIGIBLE_FOR_ON_DEVICE_MODEL_DOWNLOAD;
    use components_optimization_guide_s4::manifest::{DeviceCategory, K_MANIFEST_ASSET_NAME};
    use components_prefs_s1::dotted_path::{find_by_dotted_path, set_by_dotted_path};
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use components_prefs_s2::value_conv::time_to_value;

    use super::*;

    /// A ticks clock that the test moves.
    struct FakeTicks(Cell<TimeTicks>);

    impl TicksClock for FakeTicks {
        fn now(&self) -> TimeTicks {
            self.0.get()
        }
    }

    /// A user pref store that keeps its values in memory, as
    /// `TestingPrefServiceSimple` does in C++.
    #[derive(Default)]
    struct InMemoryPrefStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for InMemoryPrefStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for InMemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
        }

        fn remove_value(&self, key: &str, _flags: u32) {
            components_prefs_s1::dotted_path::remove_by_dotted_path(
                &mut self.values.borrow_mut(),
                key,
            );
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match components_prefs_s1::dotted_path::find_by_dotted_path_mut(
                &mut self.values.borrow_mut(),
                key,
            ) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

        fn report_sub_values_changed(
            &self,
            _key: &str,
            _paths: &std::collections::BTreeSet<Vec<String>>,
            _flags: u32,
        ) {
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, _prefix: &str) {}
    }

    impl PersistentPrefStore for InMemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// `AssetLedgerTest`: the local state with the ledger and the last-download
    /// prefs registered, and a clock.
    struct Fixture {
        local_state: Rc<PrefService>,
        clock: Rc<FakeTicks>,
    }

    fn s(value: &str) -> Value {
        Value::String(value.to_owned())
    }

    fn int(value: i32) -> Value {
        Value::Int(value)
    }

    fn entry(pairs: Vec<(&str, Value)>) -> Dict {
        pairs
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect()
    }

    fn state(install_state: ModelInstallState) -> Value {
        int(install_state as i32)
    }

    fn dir(path: &str) -> PathBuf {
        PathBuf::from(path)
    }

    fn version(value: &str) -> Version {
        Version::parse(value)
    }

    const TEST_INSTALL_DIR: &str = "/tmp/model";

    impl Fixture {
        fn new() -> Self {
            // `RegisterLocalStatePrefs` of the on-device prefs for the two prefs
            // that the ledger reads. The C++ registers the same defaults.
            let registry = Rc::new(PrefRegistry::new());
            registry.register_preference(
                MANIFEST_ASSET_LEDGER,
                Value::Dict(Dict::new()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
            registry.register_preference(
                LAST_TIME_ELIGIBLE_FOR_ON_DEVICE_MODEL_DOWNLOAD,
                time_to_value(Time::from_origin(TimeDelta::MIN)),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Time,
            );
            let mut factory = PrefServiceFactory::default();
            factory.set_user_prefs(Some(Rc::new(InMemoryPrefStore::default())));
            Self {
                local_state: factory.create(registry),
                clock: Rc::new(FakeTicks(Cell::new(
                    TimeTicks::default() + TimeDelta::from_days(1),
                ))),
            }
        }

        fn ledger(&self) -> AssetLedger<'_> {
            let mut ledger = AssetLedger::new(&self.local_state, self.clock.clone());
            ledger.load();
            ledger
        }

        fn ledger_with_manifest(&self, manifest: &Manifest) -> AssetLedger<'_> {
            let mut ledger = self.ledger();
            ledger.track_assets(manifest);
            ledger
        }

        fn add_ledger_entry(
            &self,
            key: &str,
            requested_version: &str,
            install_state: Option<ModelInstallState>,
        ) {
            let mut fields = vec![
                ("asset_id", s("gemma4_component")),
                ("requested_version", s(requested_version)),
            ];
            if let Some(install_state) = install_state {
                fields.push(("install_state", state(install_state)));
            }
            let mut update = ScopedDictPrefUpdate::new(&self.local_state, MANIFEST_ASSET_LEDGER);
            update.get(|dict| {
                dict.insert(key.to_owned(), Value::Dict(entry(fields)));
            });
        }

        fn seed_ledger(&self, entries: Dict) {
            self.local_state.set_dict(MANIFEST_ASSET_LEDGER, entries);
        }

        fn persisted_entry(&self, public_key: &str) -> Option<Dict> {
            match self
                .local_state
                .get_dict(MANIFEST_ASSET_LEDGER)
                .get(public_key)
            {
                Some(Value::Dict(dict)) => Some(dict.clone()),
                _ => None,
            }
        }

        fn install_asset(
            &self,
            ledger: &mut AssetLedger<'_>,
            public_key: &str,
            version_str: &str,
            install_dir: &str,
        ) {
            ledger.set_registering(public_key, version_str);
            ledger.on_asset_ready(public_key, &dir(install_dir), &version(version_str));
            ledger.set_registered(public_key);
        }

        fn create_single_asset_manifest(
            &self,
            asset_id: &str,
            public_key: &str,
            version_str: &str,
        ) -> Manifest {
            let manifest =
                add_use_case_asset(pb::Manifest::default(), asset_id, public_key, version_str);
            Manifest::create_for_testing(
                &PathBuf::new(),
                manifest,
                DeviceCategory::Cpu,
                &version("100.0.0.0"),
                &FeatureList::default(),
                &Histograms::default(),
            )
            .expect("the manifest is valid")
        }
    }

    /// `AddUseCaseAsset` of the C++ test: the component, a base model recipe that
    /// names its weights, a solution that uses the recipe, and a CPU use case.
    fn add_use_case_asset(
        mut manifest: pb::Manifest,
        asset_id: &str,
        public_key: &str,
        version_str: &str,
    ) -> pb::Manifest {
        let file = |asset: &str, relative_path: &str| pb::FileReference {
            asset_id: asset.to_owned(),
            relative_path: relative_path.to_owned(),
            ..pb::FileReference::default()
        };
        manifest
            .assets
            .get_or_insert_with(Default::default)
            .on_demand_components
            .insert(
                asset_id.to_owned(),
                pb::OnDemandComponent {
                    public_key: public_key.to_owned(),
                    target_version: version_str.to_owned(),
                    ..pb::OnDemandComponent::default()
                },
            );
        let recipes = manifest.recipes.get_or_insert_with(Default::default);
        let recipe_id = format!("{asset_id}_recipe");
        recipes.base_models.insert(
            recipe_id.clone(),
            pb::BaseModelRecipe {
                weights_file: Some(file(asset_id, "weights.bin")),
                backend_type: pb::BaseModelRecipe_BackendType::BACKEND_TYPE_CPU,
                performance_hint:
                    pb::BaseModelRecipe_PerformanceHint::PERFORMANCE_HINT_FASTEST_INFERENCE,
                supported_adaptation_ranks: vec![1],
                max_tokens: 1024,
                ..pb::BaseModelRecipe::default()
            },
        );
        let solution_id = format!("{asset_id}_solution");
        recipes.solutions.insert(
            solution_id.clone(),
            pb::SolutionRecipe {
                model_recipe_id: recipe_id,
                config_file: Some(file(K_MANIFEST_ASSET_NAME, "config.pb")),
                ..pb::SolutionRecipe::default()
            },
        );
        manifest
            .category_configs
            .entry(DeviceCategory::Cpu.to_string())
            .or_default()
            .use_cases
            .entry(format!("{asset_id}_use_case"))
            .or_default()
            .solution_recipe_id = solution_id;
        manifest
    }

    fn installed_version_of(ledger: &AssetLedger<'_>, key: &str) -> Option<String> {
        ledger
            .get_context(key)
            .and_then(|context| context.installed_version().map(str::to_owned))
    }

    #[test]
    fn has_ever_installed_model_empty_state_returns_false() {
        let fixture = Fixture::new();
        assert!(!AssetLedger::has_ever_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_ever_installed_model_never_installed_returns_false() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "1.0.0.0", Some(ModelInstallState::NeverInstalled));
        assert!(!AssetLedger::has_ever_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_ever_installed_model_active_installed_returns_true() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "1.0.0.0", Some(ModelInstallState::Installed));
        assert!(AssetLedger::has_ever_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_ever_installed_model_uninstalling_entry_returns_true() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "uninstalling", Some(ModelInstallState::Installed));
        assert!(AssetLedger::has_ever_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_ever_installed_model_uninstalled_entry_returns_true() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "", Some(ModelInstallState::Uninstalled));
        assert!(AssetLedger::has_ever_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_ever_installed_model_uninstalled_obsolete_entry_returns_true() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "", Some(ModelInstallState::UninstalledObsolete));
        assert!(AssetLedger::has_ever_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_ever_installed_model_legacy_entry_without_install_state_returns_true() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "1.0.0.0", None);
        assert!(AssetLedger::has_ever_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_ever_installed_model_legacy_uninstalling_entry_without_install_state_is_ignored() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "uninstalling", None);
        assert!(!AssetLedger::has_ever_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_ever_installed_model_legacy_download_timestamp_returns_true() {
        let fixture = Fixture::new();
        fixture.local_state.set_time(
            LAST_TIME_ELIGIBLE_FOR_ON_DEVICE_MODEL_DOWNLOAD,
            Time::from_time_t(1_700_000_000),
        );
        assert!(AssetLedger::has_ever_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_ever_installed_model_malformed_entries_are_ignored() {
        let fixture = Fixture::new();
        let mut entries = Dict::new();
        entries.insert("not_a_dict".to_owned(), s("bad"));
        entries.insert("empty_dict".to_owned(), Value::Dict(Dict::new()));
        entries.insert(
            "out_of_range_state".to_owned(),
            Value::Dict(entry(vec![
                ("requested_version", s("1.0.0.0")),
                (
                    "install_state",
                    int(ModelInstallState::MAX_VALUE as i32 + 1),
                ),
            ])),
        );
        fixture.seed_ledger(entries);
        assert!(!AssetLedger::has_ever_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_any_installed_model_empty_state_returns_false() {
        let fixture = Fixture::new();
        assert!(!AssetLedger::has_any_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_any_installed_model_never_installed_returns_false() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "1.0.0.0", Some(ModelInstallState::NeverInstalled));
        assert!(!AssetLedger::has_any_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_any_installed_model_active_installed_returns_true() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "1.0.0.0", Some(ModelInstallState::Installed));
        assert!(AssetLedger::has_any_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_any_installed_model_uninstalling_entry_returns_false() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "uninstalling", Some(ModelInstallState::Installed));
        assert!(!AssetLedger::has_any_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_any_installed_model_uninstalled_entry_returns_false() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "", Some(ModelInstallState::Uninstalled));
        assert!(!AssetLedger::has_any_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_any_installed_model_uninstalled_obsolete_entry_returns_false() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "", Some(ModelInstallState::UninstalledObsolete));
        assert!(!AssetLedger::has_any_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_any_installed_model_legacy_entry_without_install_state_returns_true() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "1.0.0.0", None);
        assert!(AssetLedger::has_any_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_any_installed_model_legacy_uninstalling_entry_without_install_state_is_ignored() {
        let fixture = Fixture::new();
        fixture.add_ledger_entry("key", "uninstalling", None);
        assert!(!AssetLedger::has_any_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_any_installed_model_legacy_download_timestamp_is_ignored() {
        let fixture = Fixture::new();
        fixture.local_state.set_time(
            LAST_TIME_ELIGIBLE_FOR_ON_DEVICE_MODEL_DOWNLOAD,
            Time::from_time_t(1_700_000_000),
        );
        assert!(!AssetLedger::has_any_installed_model(&fixture.local_state));
    }

    #[test]
    fn has_any_installed_model_malformed_entries_are_ignored() {
        let fixture = Fixture::new();
        let mut entries = Dict::new();
        entries.insert("not_a_dict".to_owned(), s("bad"));
        entries.insert("empty_dict".to_owned(), Value::Dict(Dict::new()));
        entries.insert(
            "out_of_range_state".to_owned(),
            Value::Dict(entry(vec![
                ("requested_version", s("1.0.0.0")),
                (
                    "install_state",
                    int(ModelInstallState::MAX_VALUE as i32 + 1),
                ),
            ])),
        );
        fixture.seed_ledger(entries);
        assert!(!AssetLedger::has_any_installed_model(&fixture.local_state));
    }

    #[test]
    fn persisted_install_not_ready_until_confirmed() {
        let fixture = Fixture::new();
        fixture.seed_ledger(entry(vec![(
            "base_key",
            Value::Dict(entry(vec![
                ("asset_id", s("old_base_name")),
                ("requested_version", s("1.0")),
                ("install_state", state(ModelInstallState::Installed)),
            ])),
        )]));
        let manifest = fixture.create_single_asset_manifest("base_component", "base_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        // Persisted `base_key` is installed on disk via backfill, but not yet
        // confirmed ready in memory.
        let context = ledger.get_context("base_key").expect("tracked");
        assert!(context.is_installed_for("1.0"));
        assert!(!context.is_ready_for("1.0"));
        assert_eq!(context.get_ready_install_dir("1.0"), None);
        assert!(context.needs_cleanup());
        let base_dir = "/tmp/base_v1";
        fixture.install_asset(&mut ledger, "base_key", "1.0", base_dir);
        let context = ledger.get_context("base_key").expect("tracked");
        assert!(context.is_ready_for("1.0"));
        assert_eq!(context.get_ready_install_dir("1.0"), Some(dir(base_dir)));
    }

    #[test]
    fn in_progress_upgrade_preserves_installed_version_across_load() {
        let fixture = Fixture::new();
        let manifest = fixture.create_single_asset_manifest("adapt_component", "adapt_key", "2.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        fixture.install_asset(&mut ledger, "adapt_key", "1.0", TEST_INSTALL_DIR);
        // Starting an upgrade from v1.0 to v2.0 must not treat v2.0 as installed
        // either in-session or across a restart before v2.0 finishes.
        ledger.set_registering("adapt_key", "2.0");
        assert!(!ledger
            .get_context("adapt_key")
            .unwrap()
            .is_installed_for("2.0"));
        assert_eq!(
            installed_version_of(&ledger, "adapt_key").as_deref(),
            Some("1.0")
        );
        let reloaded = fixture.ledger_with_manifest(&manifest);
        assert!(!reloaded
            .get_context("adapt_key")
            .unwrap()
            .is_installed_for("2.0"));
        assert_eq!(
            installed_version_of(&reloaded, "adapt_key").as_deref(),
            Some("1.0")
        );
        assert_eq!(
            reloaded
                .get_context("adapt_key")
                .unwrap()
                .requested_version(),
            "2.0"
        );
        drop(reloaded);
        // Completing v2.0 persists `installed_version` = "2.0" across reload while
        // in-memory readiness resets on reload.
        let adapt_dir = "/tmp/adapt_v2";
        ledger.on_asset_ready("adapt_key", &dir(adapt_dir), &version("2.0"));
        ledger.set_registered("adapt_key");
        let context = ledger.get_context("adapt_key").unwrap();
        assert!(context.is_installed_for("2.0"));
        assert!(context.is_ready_for("2.0"));
        assert_eq!(context.get_ready_install_dir("2.0"), Some(dir(adapt_dir)));
        let reloaded_after_install = fixture.ledger_with_manifest(&manifest);
        assert_eq!(
            installed_version_of(&reloaded_after_install, "adapt_key").as_deref(),
            Some("2.0")
        );
        let context = reloaded_after_install.get_context("adapt_key").unwrap();
        assert!(context.is_installed_for("2.0"));
        assert!(!context.is_ready_for("2.0"));
    }

    #[test]
    fn legacy_pref_missing_state_and_version_backfills_version() {
        let fixture = Fixture::new();
        fixture.seed_ledger(entry(vec![(
            "missing_both_key",
            Value::Dict(entry(vec![
                ("asset_id", s("missing_both_asset")),
                ("requested_version", s("1.0")),
            ])),
        )]));
        let ledger = fixture.ledger();
        let context = ledger.get_context("missing_both_key").expect("tracked");
        assert_eq!(context.install_state(), ModelInstallState::Installed);
        assert_eq!(context.installed_version(), Some("1.0"));
    }

    #[test]
    fn legacy_pref_non_installed_states_do_not_backfill_version() {
        let fixture = Fixture::new();
        fixture.seed_ledger(entry(vec![
            (
                "never_installed_key",
                Value::Dict(entry(vec![
                    ("asset_id", s("never_installed_asset")),
                    ("requested_version", s("1.0")),
                    ("install_state", state(ModelInstallState::NeverInstalled)),
                ])),
            ),
            (
                "uninstalled_key",
                Value::Dict(entry(vec![
                    ("asset_id", s("uninstalled_asset")),
                    ("requested_version", s("1.0")),
                    ("install_state", state(ModelInstallState::Uninstalled)),
                ])),
            ),
        ]));
        let ledger = fixture.ledger();
        let context = ledger.get_context("never_installed_key").expect("tracked");
        assert_eq!(context.install_state(), ModelInstallState::NeverInstalled);
        assert_eq!(context.installed_version(), None);
        let context = ledger.get_context("uninstalled_key").expect("tracked");
        assert_eq!(context.install_state(), ModelInstallState::Uninstalled);
        assert_eq!(context.installed_version(), None);
    }

    #[test]
    fn legacy_pref_explicit_empty_installed_version_does_not_backfill() {
        let fixture = Fixture::new();
        fixture.seed_ledger(entry(vec![(
            "explicit_empty_key",
            Value::Dict(entry(vec![
                ("asset_id", s("explicit_empty_asset")),
                ("requested_version", s("1.0")),
                ("installed_version", s("")),
                ("install_state", state(ModelInstallState::Installed)),
            ])),
        )]));
        let ledger = fixture.ledger();
        let context = ledger.get_context("explicit_empty_key").expect("tracked");
        assert_eq!(context.install_state(), ModelInstallState::Installed);
        assert_eq!(context.installed_version(), None);
    }

    #[test]
    fn set_registered_without_on_asset_ready_clears_installed_version() {
        let fixture = Fixture::new();
        fixture.seed_ledger(entry(vec![(
            "installed_key",
            Value::Dict(entry(vec![
                ("asset_id", s("installed_asset")),
                ("requested_version", s("1.0")),
                ("installed_version", s("1.0")),
                ("install_state", state(ModelInstallState::Installed)),
            ])),
        )]));
        let manifest =
            fixture.create_single_asset_manifest("installed_asset", "installed_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        assert_eq!(
            installed_version_of(&ledger, "installed_key").as_deref(),
            Some("1.0")
        );
        // Completing registration without a preceding `on_asset_ready()` means
        // nothing was found on disk, so stale `installed_version` is cleared and
        // persisted as "" (preventing legacy backfill on reload).
        ledger.set_registering("installed_key", "1.0");
        ledger.set_registered("installed_key");
        assert_eq!(installed_version_of(&ledger, "installed_key"), None);
        let reloaded = fixture.ledger();
        assert_eq!(installed_version_of(&reloaded, "installed_key"), None);
    }

    #[test]
    fn absent_asset_downloads_after_registration_and_retries() {
        let fixture = Fixture::new();
        let manifest = fixture.create_single_asset_manifest("asset_a", "key_a", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        ledger.set_registering("key_a", "1.0");
        assert!(ledger.get_context("key_a").unwrap().is_registering());
        assert!(!ledger.get_context("key_a").unwrap().is_registered());
        ledger.set_registered("key_a");
        assert!(!ledger.get_context("key_a").unwrap().is_registering());
        assert!(ledger.get_context("key_a").unwrap().is_registered());
        assert!(!ledger.get_context("key_a").unwrap().is_ready());
        assert!(!ledger.get_context("key_a").unwrap().has_confirmed_install());
        ledger.set_on_demand_downloading("key_a");
        assert!(ledger
            .get_context("key_a")
            .unwrap()
            .is_downloading_on_demand());
        assert!(!ledger.on_download_incomplete("key_a", false));
        assert!(!ledger
            .get_context("key_a")
            .unwrap()
            .is_downloading_on_demand());
        let dir_a = "/tmp/a_v1";
        ledger.set_on_demand_downloading("key_a");
        ledger.on_asset_ready("key_a", &dir(dir_a), &version("1.0"));
        assert!(ledger.get_context("key_a").unwrap().is_registered());
        assert!(!ledger
            .get_context("key_a")
            .unwrap()
            .is_downloading_on_demand());
        assert!(ledger.get_context("key_a").unwrap().is_ready());
        assert!(ledger.get_context("key_a").unwrap().has_confirmed_install());
    }

    #[test]
    fn already_on_disk_notifies_ready_before_registered() {
        let fixture = Fixture::new();
        let manifest = fixture.create_single_asset_manifest("asset_b", "key_b", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        // Already on disk during registration: `on_asset_ready()` runs before
        // `set_registered()`. `set_registered()` must preserve the confirmed install
        // and clear `is_registering()`.
        ledger.set_registering("key_b", "1.0");
        let dir_b = "/tmp/b_v1";
        ledger.on_asset_ready("key_b", &dir(dir_b), &version("1.0"));
        assert!(ledger.get_context("key_b").unwrap().is_registering());
        assert!(!ledger.get_context("key_b").unwrap().is_registered());
        assert!(ledger.get_context("key_b").unwrap().is_ready_for("1.0"));
        ledger.set_registered("key_b");
        let context = ledger.get_context("key_b").unwrap();
        assert!(!context.is_registering());
        assert!(context.is_registered());
        assert!(context.is_ready_for("1.0"));
        assert_eq!(
            context
                .confirmed_install()
                .map(|install| install.dir.clone()),
            Some(dir(dir_b))
        );
    }

    #[test]
    fn upgrade_retains_older_confirmed_install_until_new_ready() {
        let fixture = Fixture::new();
        let manifest = fixture.create_single_asset_manifest("asset_a", "key_a", "2.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        let dir_a = "/tmp/a_v1";
        fixture.install_asset(&mut ledger, "key_a", "1.0", dir_a);
        // Component Updater reports `on_asset_ready()` for older v1.0 before
        // `set_registered()` for v2.0. The older version is not ready for v2.0 and
        // stays available as a confirmed install while v2.0 downloads.
        ledger.set_registering("key_a", "2.0");
        ledger.on_asset_ready("key_a", &dir(dir_a), &version("1.0"));
        let context = ledger.get_context("key_a").unwrap();
        assert!(context.is_registering());
        assert!(!context.is_ready());
        assert!(context.has_confirmed_install());
        ledger.set_registered("key_a");
        let context = ledger.get_context("key_a").unwrap();
        assert!(context.is_registered());
        assert!(!context.is_registering());
        assert_eq!(
            context
                .confirmed_install()
                .map(|install| install.dir.clone()),
            Some(dir(dir_a))
        );
        assert_eq!(context.installed_version(), Some("1.0"));
        assert!(!context.is_ready_for("2.0"));
        assert!(!context.is_installed_for("2.0"));
    }

    #[test]
    fn mismatched_on_asset_ready_clears_readiness_and_persists_version() {
        let fixture = Fixture::new();
        let manifest = fixture.create_single_asset_manifest("asset_b", "key_b", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        let dir_b = "/tmp/b_v1";
        fixture.install_asset(&mut ledger, "key_b", "1.0", dir_b);
        // A mismatched `on_asset_ready()` arriving on an already-ready component
        // makes `is_ready()` false while staying registered and persists the new
        // `installed_version` even though `install_state` was already `Installed`.
        ledger.on_asset_ready("key_b", &dir(dir_b), &version("2.0"));
        let context = ledger.get_context("key_b").unwrap();
        assert!(context.is_registered());
        assert!(!context.is_ready());
        assert_eq!(context.installed_version(), Some("2.0"));
        let persisted = fixture.persisted_entry("key_b").expect("persisted");
        assert_eq!(persisted.get("installed_version"), Some(&s("2.0")));
    }

    #[test]
    fn mismatched_on_asset_ready_during_foreground_download_keeps_downloading_and_retries() {
        let fixture = Fixture::new();
        let manifest = fixture.create_single_asset_manifest("asset_a", "key_a", "2.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        ledger.set_registering("key_a", "2.0");
        ledger.set_registered("key_a");
        ledger.set_on_demand_downloading("key_a");
        assert!(ledger
            .get_context("key_a")
            .unwrap()
            .is_downloading_on_demand());
        // Receiving an older/mismatched version while an on-demand download for
        // v2.0 is active must preserve `is_downloading_on_demand()` so the
        // subsequent `on_download_incomplete()` clears it and arms retry backoff.
        ledger.on_asset_ready("key_a", &dir(TEST_INSTALL_DIR), &version("1.0"));
        assert!(ledger
            .get_context("key_a")
            .unwrap()
            .is_downloading_on_demand());
        assert!(!ledger.get_context("key_a").unwrap().is_ready());
        assert_eq!(
            installed_version_of(&ledger, "key_a").as_deref(),
            Some("1.0")
        );
        assert!(!ledger.on_download_incomplete("key_a", false));
        assert!(!ledger
            .get_context("key_a")
            .unwrap()
            .is_downloading_on_demand());
        assert!(ledger
            .get_context("key_a")
            .unwrap()
            .retry_backoff()
            .is_active(fixture.clock.now()));
    }

    #[test]
    fn from_value_sanitizes_corrupt_pref_combinations() {
        let fixture = Fixture::new();
        fixture.seed_ledger(entry(vec![
            (
                "empty_requested_key",
                Value::Dict(entry(vec![
                    ("asset_id", s("asset_a")),
                    ("requested_version", s("")),
                    ("installed_version", s("1.0")),
                    ("install_state", state(ModelInstallState::Installed)),
                    ("pending_uninstall_obsolete", Value::Bool(true)),
                ])),
            ),
            (
                "uninstalling_with_installed_key",
                Value::Dict(entry(vec![
                    ("asset_id", s("asset_b")),
                    ("requested_version", s("uninstalling")),
                    ("installed_version", s("1.0")),
                    ("install_state", state(ModelInstallState::Installed)),
                ])),
            ),
            (
                "invalid_state_key",
                Value::Dict(entry(vec![
                    ("asset_id", s("asset_c")),
                    ("requested_version", s("1.0")),
                    ("installed_version", s("1.0")),
                    ("install_state", int(999)),
                ])),
            ),
        ]));
        let ledger = fixture.ledger();
        let empty_requested = ledger.get_context("empty_requested_key").expect("tracked");
        assert_eq!(empty_requested.installed_version(), None);
        assert!(!empty_requested.needs_cleanup());
        let uninstalling = ledger
            .get_context("uninstalling_with_installed_key")
            .expect("tracked");
        assert_eq!(uninstalling.installed_version(), None);
        assert!(uninstalling.needs_cleanup());
        let invalid_state = ledger.get_context("invalid_state_key").expect("tracked");
        assert_eq!(
            invalid_state.install_state(),
            ModelInstallState::NeverInstalled
        );
        assert_eq!(invalid_state.installed_version(), Some("1.0"));
    }

    #[test]
    fn interrupted_obsolete_uninstall_preserves_obsolete_state() {
        let fixture = Fixture::new();
        let manifest =
            fixture.create_single_asset_manifest("obsolete_asset", "obsolete_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        fixture.install_asset(&mut ledger, "obsolete_key", "1.0", TEST_INSTALL_DIR);
        ledger.set_uninstalling("obsolete_key", UninstallReason::Obsolete);
        let persisted = fixture.persisted_entry("obsolete_key").expect("persisted");
        assert_eq!(
            persisted.get("pending_uninstall_obsolete"),
            Some(&Value::Bool(true))
        );
        let mut reloaded = fixture.ledger_with_manifest(&manifest);
        assert!(reloaded
            .get_context("obsolete_key")
            .unwrap()
            .needs_cleanup());
        assert!(!reloaded
            .get_context("obsolete_key")
            .unwrap()
            .is_installed_for("1.0"));
        reloaded.set_uninstalling(
            "obsolete_key",
            UninstallReason::InterruptedUninstallOrInvalidDir,
        );
        assert!(reloaded.set_uninstall_complete("obsolete_key"));
        assert_eq!(
            reloaded
                .get_context("obsolete_key")
                .unwrap()
                .install_state(),
            ModelInstallState::UninstalledObsolete
        );
        let persisted = fixture.persisted_entry("obsolete_key").expect("persisted");
        assert_eq!(persisted.get("pending_uninstall_obsolete"), None);
    }

    #[test]
    fn interrupted_target_version_changed_uninstall_preserves_obsolete_state() {
        let fixture = Fixture::new();
        let manifest =
            fixture.create_single_asset_manifest("upgraded_asset", "upgraded_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        fixture.install_asset(&mut ledger, "upgraded_key", "1.0", TEST_INSTALL_DIR);
        ledger.set_uninstalling("upgraded_key", UninstallReason::TargetVersionChanged);
        let persisted = fixture.persisted_entry("upgraded_key").expect("persisted");
        assert_eq!(
            persisted.get("pending_uninstall_obsolete"),
            Some(&Value::Bool(true))
        );
        let mut reloaded = fixture.ledger_with_manifest(&manifest);
        reloaded.set_uninstalling(
            "upgraded_key",
            UninstallReason::InterruptedUninstallOrInvalidDir,
        );
        assert!(reloaded.set_uninstall_complete("upgraded_key"));
        assert_eq!(
            reloaded
                .get_context("upgraded_key")
                .unwrap()
                .install_state(),
            ModelInstallState::UninstalledObsolete
        );
    }

    #[test]
    fn interrupted_obsolete_uninstall_ignores_new_reason_on_resume() {
        let fixture = Fixture::new();
        let manifest =
            fixture.create_single_asset_manifest("obsolete_asset", "obsolete_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        fixture.install_asset(&mut ledger, "obsolete_key", "1.0", TEST_INSTALL_DIR);
        ledger.set_uninstalling("obsolete_key", UninstallReason::Obsolete);
        // Resuming under an uninstall-manifest reason (e.g. `InsufficientDisk`)
        // still preserves `UninstalledObsolete`.
        let mut reloaded = fixture.ledger_with_manifest(&manifest);
        reloaded.set_uninstalling("obsolete_key", UninstallReason::InsufficientDisk);
        assert!(reloaded.set_uninstall_complete("obsolete_key"));
        assert_eq!(
            reloaded
                .get_context("obsolete_key")
                .unwrap()
                .install_state(),
            ModelInstallState::UninstalledObsolete
        );
    }

    #[test]
    fn interrupted_obsolete_uninstall_survives_multiple_restarts() {
        let fixture = Fixture::new();
        let manifest =
            fixture.create_single_asset_manifest("obsolete_asset", "obsolete_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        fixture.install_asset(&mut ledger, "obsolete_key", "1.0", TEST_INSTALL_DIR);
        ledger.set_uninstalling("obsolete_key", UninstallReason::Obsolete);
        let mut second_run = fixture.ledger_with_manifest(&manifest);
        second_run.set_uninstalling("obsolete_key", UninstallReason::InsufficientDisk);
        let mut third_run = fixture.ledger_with_manifest(&manifest);
        third_run.set_uninstalling(
            "obsolete_key",
            UninstallReason::InterruptedUninstallOrInvalidDir,
        );
        assert!(third_run.set_uninstall_complete("obsolete_key"));
        assert_eq!(
            third_run
                .get_context("obsolete_key")
                .unwrap()
                .install_state(),
            ModelInstallState::UninstalledObsolete
        );
    }

    #[test]
    fn interrupted_user_uninstall_preserves_non_obsolete_state() {
        let fixture = Fixture::new();
        let manifest = fixture.create_single_asset_manifest("user_asset", "user_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        fixture.install_asset(&mut ledger, "user_key", "1.0", TEST_INSTALL_DIR);
        ledger.set_uninstalling("user_key", UninstallReason::UserRequested);
        // Resuming an interrupted user-requested uninstall keeps the non-obsolete
        // disposition even if a newer manifest classifies the asset as obsolete.
        let mut reloaded = fixture.ledger_with_manifest(&manifest);
        reloaded.set_uninstalling("user_key", UninstallReason::Obsolete);
        assert!(reloaded.set_uninstall_complete("user_key"));
        assert_eq!(
            reloaded.get_context("user_key").unwrap().install_state(),
            ModelInstallState::Uninstalled
        );
    }

    #[test]
    fn interrupted_obsolete_uninstall_of_never_installed_asset_stays_never_installed() {
        let fixture = Fixture::new();
        let manifest = fixture.create_single_asset_manifest("pending_asset", "pending_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        ledger.set_registering("pending_key", "1.0");
        ledger.set_registered("pending_key");
        ledger.set_uninstalling("pending_key", UninstallReason::Obsolete);
        let mut reloaded = fixture.ledger_with_manifest(&manifest);
        reloaded.set_uninstalling(
            "pending_key",
            UninstallReason::InterruptedUninstallOrInvalidDir,
        );
        assert!(!reloaded.set_uninstall_complete("pending_key"));
        assert_eq!(
            reloaded.get_context("pending_key").unwrap().install_state(),
            ModelInstallState::NeverInstalled
        );
    }

    #[test]
    fn reregistering_clears_interrupted_obsolete_disposition() {
        let fixture = Fixture::new();
        let manifest =
            fixture.create_single_asset_manifest("reinstall_asset", "reinstall_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        fixture.install_asset(&mut ledger, "reinstall_key", "1.0", TEST_INSTALL_DIR);
        ledger.set_uninstalling("reinstall_key", UninstallReason::TargetVersionChanged);
        let persisted = fixture.persisted_entry("reinstall_key").expect("persisted");
        assert_eq!(
            persisted.get("pending_uninstall_obsolete"),
            Some(&Value::Bool(true))
        );
        let mut reloaded = fixture.ledger_with_manifest(&manifest);
        reloaded.set_registering("reinstall_key", "1.0");
        let persisted = fixture.persisted_entry("reinstall_key").expect("persisted");
        assert_eq!(persisted.get("pending_uninstall_obsolete"), None);
        reloaded.on_asset_ready("reinstall_key", &dir(TEST_INSTALL_DIR), &version("1.0"));
        // Calling `set_uninstall_complete()` directly simulates an external
        // uninstall without first resetting `pending_uninstall_obsolete` via
        // `set_uninstalling()`.
        assert!(reloaded.set_uninstall_complete("reinstall_key"));
        assert_eq!(
            reloaded
                .get_context("reinstall_key")
                .unwrap()
                .install_state(),
            ModelInstallState::Uninstalled
        );
    }

    #[test]
    fn load_ignores_stale_pending_uninstall_obsolete_on_active_entry() {
        let fixture = Fixture::new();
        fixture.seed_ledger(entry(vec![(
            "active_key",
            Value::Dict(entry(vec![
                ("asset_id", s("active_asset")),
                ("requested_version", s("1.0")),
                ("install_state", state(ModelInstallState::Installed)),
                ("pending_uninstall_obsolete", Value::Bool(true)),
            ])),
        )]));
        let manifest = fixture.create_single_asset_manifest("active_asset", "active_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        // Stale `pending_uninstall_obsolete: true` on an active entry is ignored and
        // dropped on save.
        assert!(ledger.set_uninstall_complete("active_key"));
        let persisted = fixture.persisted_entry("active_key").expect("persisted");
        assert_eq!(persisted.get("pending_uninstall_obsolete"), None);
        assert_eq!(
            ledger.get_context("active_key").unwrap().install_state(),
            ModelInstallState::Uninstalled
        );
    }

    #[test]
    fn load_defaults_missing_or_malformed_pending_uninstall_obsolete_to_non_obsolete() {
        let fixture = Fixture::new();
        fixture.seed_ledger(entry(vec![
            (
                "non_bool_key",
                Value::Dict(entry(vec![
                    ("asset_id", s("non_bool_asset")),
                    ("requested_version", s("uninstalling")),
                    ("install_state", state(ModelInstallState::Installed)),
                    ("pending_uninstall_obsolete", s("true")),
                ])),
            ),
            (
                "legacy_key",
                Value::Dict(entry(vec![
                    ("asset_id", s("legacy_asset")),
                    ("requested_version", s("uninstalling")),
                    ("install_state", state(ModelInstallState::Installed)),
                ])),
            ),
        ]));
        let manifest =
            fixture.create_single_asset_manifest("non_bool_asset", "non_bool_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        for key in ["non_bool_key", "legacy_key"] {
            ledger.set_uninstalling(key, UninstallReason::InterruptedUninstallOrInvalidDir);
            assert!(ledger.set_uninstall_complete(key), "{key}");
            assert_eq!(
                ledger.get_context(key).unwrap().install_state(),
                ModelInstallState::Uninstalled,
                "{key}"
            );
        }
    }

    #[test]
    fn set_orphaned_with_valid_version_persists_installed_state() {
        let fixture = Fixture::new();
        let manifest = fixture.create_single_asset_manifest("valid_asset", "valid_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        ledger.set_orphaned("valid_key", Some(&version("1.0")));
        let context = ledger.get_context("valid_key").unwrap();
        assert!(context.is_installed_for("1.0"));
        assert!(!context.is_ready());
        assert!(context.needs_cleanup());
        assert_eq!(context.install_state(), ModelInstallState::Installed);
        let reloaded = fixture.ledger_with_manifest(&manifest);
        assert_eq!(
            installed_version_of(&reloaded, "valid_key").as_deref(),
            Some("1.0")
        );
        assert!(reloaded
            .get_context("valid_key")
            .unwrap()
            .is_installed_for("1.0"));
    }

    #[test]
    fn set_orphaned_without_version_marks_cleanup_only() {
        let fixture = Fixture::new();
        let manifest = fixture.create_single_asset_manifest("corrupt_asset", "corrupt_key", "1.0");
        let mut ledger = fixture.ledger_with_manifest(&manifest);
        ledger.set_orphaned("corrupt_key", None);
        let context = ledger.get_context("corrupt_key").unwrap();
        assert!(!context.is_installed_for("1.0"));
        assert!(context.needs_cleanup());
        assert!(!context.has_valid_requested_version());
        assert_eq!(context.installed_version(), None);
        assert_eq!(context.install_state(), ModelInstallState::NeverInstalled);
        let reloaded = fixture.ledger_with_manifest(&manifest);
        let context = reloaded.get_context("corrupt_key").unwrap();
        assert!(!context.has_valid_requested_version());
        assert!(context.needs_cleanup());
        assert_eq!(context.install_state(), ModelInstallState::NeverInstalled);
    }
}
