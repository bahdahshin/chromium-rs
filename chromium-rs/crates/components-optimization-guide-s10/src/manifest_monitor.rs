// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/manifest_broker/manifest_monitor.h`
//! and `manifest_monitor.cc`.
//!
//! [`ManifestMonitor`] selects the on-device model manifest from the inputs
//! that decide it: the enterprise policy, the user setting, the performance
//! class, the free disk space and the manifest that is on disk.
//!
//! Differences from the C++:
//! - The C++ `raw_ref` members are owned handles here: an `Rc<PrefService>`,
//!   a [`PerformanceClassifier`] handle, an `Rc<DiskSpaceStatus>` and the
//!   delegate. The delegate is `&'static`, because the callbacks that the
//!   monitor gives to the delegate and to the classifier hold the monitor
//!   weakly and must be `'static`. A service that lives as long as the browser
//!   satisfies this.
//! - The C++ `base::UpdateableSequencedTaskRunner` is the [`TaskQueue`] given to
//!   [`ManifestMonitor::new`]. `chromium-base` task queues have no priority, so
//!   `RaiseLoadPriority` and `CreateLoadTaskRunner` are not ported.
//! - The C++ global `base::FeatureList` is the `Rc<FeatureList>` given to
//!   [`ManifestMonitor::new`], and the Chrome version is the [`Version`] given
//!   to it, as `version_info::GetVersion()` in C++.
//! - The C++ `base::UmaHistogram*` calls record to the `Histograms` given to
//!   [`ManifestMonitor::new`].
//! - The callback of the manifest is called with no borrow of the monitor
//!   held, so it may call back into the monitor.
//! - `TRACE_EVENT` is not ported.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::observers::Subscription;
use chromium_base::task::TaskQueue;
use chromium_mojom::components::optimization_guide::public::mojom::model_broker_debug::BrokerPropertyInfo;
use components_optimization_guide_s1::on_device_prefs::localstate;
use components_optimization_guide_s1::on_device_prefs::{
    get_gen_ai_local_foundational_model_enterprise_policy_settings,
    GenAILocalFoundationalModelEnterprisePolicySettings,
};
use components_optimization_guide_s11::performance_class::{
    PerformanceClassifier, PerformanceInfoRemote,
};
use components_optimization_guide_s4::manifest::{
    DeviceCategory, Manifest, ParseError, UninstallReason,
};
use components_optimization_guide_s6::optimization_guide_features::is_on_device_execution_enabled;
use components_optimization_guide_s9::byte_size::ByteSize;
use components_optimization_guide_s9::disk_space_status::{
    is_free_disk_space_sufficient_for_on_device_model_install,
    is_free_disk_space_too_low_for_on_device_model_install, DiskSpaceStatus,
    DISK_SPACE_REQUIRED_FOR_ON_DEVICE_MODEL_INSTALL,
    DISK_SPACE_REQUIRED_FOR_ON_DEVICE_MODEL_RETAIN,
};
use components_optimization_guide_s9::manifest_asset_manager_delegate::ManifestMonitorDelegate;
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_service::PrefService;
use components_update_client_s1::version::Version;
use services_webnn_s1::on_device_model_features::ON_DEVICE_MODEL_FORCE_CPU_BACKEND;

/// `ManifestMonitor::LoadOutcome`: the outcome of loading and validating the
/// on-device model manifest file. These values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum LoadOutcome {
    Success = 0,
    FileNotFound = 1,
    ProtoParseError = 2,
    DuplicateIdentifier = 3,
    MissingIdentifier = 4,
    ConflictingComponent = 5,
    InvalidUiMetadata = 6,
    InvalidTargetVersion = 7,
}

impl LoadOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::InvalidTargetVersion;

    fn from_parse_result(result: &Result<Manifest, ParseError>) -> Self {
        match result {
            Ok(_) => Self::Success,
            Err(ParseError::FileNotFound) => Self::FileNotFound,
            Err(ParseError::ProtoParseError) => Self::ProtoParseError,
            Err(ParseError::DuplicateIdentifier) => Self::DuplicateIdentifier,
            Err(ParseError::MissingIdentifier) => Self::MissingIdentifier,
            Err(ParseError::ConflictingComponent) => Self::ConflictingComponent,
            Err(ParseError::InvalidUiMetadata) => Self::InvalidUiMetadata,
            Err(ParseError::InvalidTargetVersion) => Self::InvalidTargetVersion,
        }
    }
}

/// `ManifestMonitor::ManifestCallback`: called with the manifest, or `None`
/// when there is no manifest.
pub type ManifestCallback = Rc<dyn Fn(Option<Manifest>)>;

/// The state of the monitor. Callbacks hold it weakly.
struct Inner<R: PerformanceInfoRemote + 'static> {
    performance_classifier: PerformanceClassifier<R>,
    local_state: Rc<PrefService>,
    disk_space_status: Rc<DiskSpaceStatus<'static>>,
    features: Rc<FeatureList>,
    histograms: Histograms,
    chrome_version: Version,
    load_task_runner: TaskQueue,

    /// Whether the initial disk-space evaluation has completed. Distinguishes a
    /// pending startup check from a completed check that failed.
    initial_disk_space_evaluated: bool,
    /// The free space captured once at startup. Intentionally not refreshed
    /// mid-session, so models evicted for low disk space are not redownloaded
    /// within the same session.
    initial_free_space: Option<ByteSize>,
    manifest_dir: Option<PathBuf>,
    notify_manifest_missing: bool,

    manifest: Option<Manifest>,
    on_manifest_changed: ManifestCallback,

    pref_change_registrar: PrefChangeRegistrar,
    manifest_ready_subscription: Option<Subscription>,
}

/// `ManifestMonitor`: selects the on-device model manifest.
pub struct ManifestMonitor<R: PerformanceInfoRemote + 'static> {
    inner: Rc<RefCell<Inner<R>>>,
}

/// Gets the device category of the performance class.
fn get_device_category<R: PerformanceInfoRemote + 'static>(
    features: &FeatureList,
    classifier: &PerformanceClassifier<R>,
) -> DeviceCategory {
    if features.is_enabled(&ON_DEVICE_MODEL_FORCE_CPU_BACKEND)
        || !classifier.is_device_gpu_capable()
    {
        return DeviceCategory::Cpu;
    }
    if classifier.is_low_tier_device() {
        return DeviceCategory::GpuLowTier;
    }
    DeviceCategory::GpuHighTier
}

fn is_allowed_by_policy(features: &FeatureList, local_state: &PrefService) -> bool {
    is_on_device_execution_enabled(features)
        && get_gen_ai_local_foundational_model_enterprise_policy_settings(local_state)
            == GenAILocalFoundationalModelEnterprisePolicySettings::ALLOWED
}

fn is_allowed_by_user_setting(local_state: &PrefService) -> bool {
    local_state.get_boolean(localstate::ON_DEVICE_AI_USER_SETTINGS_ENABLED)
}

/// What the monitor does after the inputs were read.
enum InputsDecision {
    Nothing,
    Uninstall(UninstallReason),
    NotifyMissing(ManifestCallback),
    Load {
        directory: PathBuf,
        category: DeviceCategory,
    },
}

impl<R: PerformanceInfoRemote + 'static> ManifestMonitor<R> {
    /// The constructor. The callbacks are given to the delegate, the classifier
    /// and the disk-space status. None of them runs during the constructor.
    ///
    /// # Panics
    ///
    /// Panics if the disk space was already evaluated as fresh, as the C++
    /// `CHECK` does.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        local_state: Rc<PrefService>,
        performance_classifier: PerformanceClassifier<R>,
        disk_space_status: Rc<DiskSpaceStatus<'static>>,
        delegate: &'static dyn ManifestMonitorDelegate,
        features: Rc<FeatureList>,
        histograms: Histograms,
        chrome_version: Version,
        load_task_runner: TaskQueue,
        on_manifest_changed: Box<dyn Fn(Option<Manifest>)>,
    ) -> Self {
        assert!(
            !disk_space_status.is_fresh(),
            "the disk space must not be fresh yet"
        );
        let inner = Rc::new(RefCell::new(Inner {
            performance_classifier: performance_classifier.clone(),
            local_state: local_state.clone(),
            disk_space_status: disk_space_status.clone(),
            features,
            histograms,
            chrome_version,
            load_task_runner,
            initial_disk_space_evaluated: false,
            initial_free_space: None,
            manifest_dir: None,
            notify_manifest_missing: false,
            manifest: None,
            on_manifest_changed: Rc::from(on_manifest_changed),
            pref_change_registrar: PrefChangeRegistrar::default(),
            manifest_ready_subscription: None,
        }));
        let weak = Rc::downgrade(&inner);
        {
            let state = inner.borrow();
            state.pref_change_registrar.init(&local_state);
        }
        let on_inputs_changed_callback = {
            let weak = weak.clone();
            Rc::new(move |_: &str| {
                if let Some(this) = weak.upgrade() {
                    Self::on_inputs_changed(&this);
                }
            })
        };
        {
            let state = inner.borrow();
            state.pref_change_registrar.add(
                localstate::GEN_AI_LOCAL_FOUNDATIONAL_MODEL_ENTERPRISE_POLICY_SETTINGS,
                on_inputs_changed_callback.clone(),
            );
            state.pref_change_registrar.add(
                localstate::ON_DEVICE_AI_USER_SETTINGS_ENABLED,
                on_inputs_changed_callback,
            );
        }
        let manifest_ready_subscription = {
            let weak = weak.clone();
            delegate.listen_for_manifest_ready(Box::new(move |manifest_dir| {
                if let Some(this) = weak.upgrade() {
                    Self::on_manifest_ready(&this, manifest_dir);
                }
            }))
        };
        {
            let mut state = inner.borrow_mut();
            state.manifest_ready_subscription = Some(manifest_ready_subscription);
        }
        {
            let weak = weak.clone();
            performance_classifier.listen_for_performance_class_available(Box::new(move || {
                if let Some(this) = weak.upgrade() {
                    Self::on_inputs_changed(&this);
                }
            }));
        }
        // `get_free_disk_space()` is guaranteed asynchronous, so neither
        // `on_disk_space_evaluated()` nor `on_manifest_changed` runs
        // synchronously during construction.
        {
            let weak = weak.clone();
            disk_space_status.ensure_evaluated(Some(Box::new(move || {
                if let Some(this) = weak.upgrade() {
                    Self::on_disk_space_evaluated(&this);
                }
            })));
        }
        {
            let weak = weak.clone();
            delegate.get_staging_free_disk_space(Box::new(move |free_space| {
                if let Some(this) = weak.upgrade() {
                    Self::on_staging_disk_space_evaluated(&this, free_space);
                }
            }));
        }
        Self { inner }
    }

    /// Returns the current manifest, once selected.
    pub fn manifest(&self) -> Option<std::cell::Ref<'_, Manifest>> {
        std::cell::Ref::filter_map(self.inner.borrow(), |inner| inner.manifest.as_ref()).ok()
    }

    /// Returns the base install directory for on-demand models.
    pub fn manifest_dir(&self) -> Option<PathBuf> {
        self.inner.borrow().manifest_dir.clone()
    }

    /// Returns a list of properties for the broker state info.
    pub fn get_broker_properties(&self) -> Vec<BrokerPropertyInfo> {
        let inner = self.inner.borrow();
        let features = &inner.features;
        let local_state = &inner.local_state;
        let property = |description: &str, value: &str| BrokerPropertyInfo {
            description: description.to_string(),
            value: value.to_string(),
        };
        let yes_no = |value: bool| if value { "true" } else { "false" };
        let mut properties = vec![
            property(
                "Enabled by feature flag",
                yes_no(is_on_device_execution_enabled(features)),
            ),
            property(
                "Enabled by enterprise policy",
                yes_no(is_allowed_by_policy(features, local_state)),
            ),
            property(
                "Enabled by user setting",
                yes_no(is_allowed_by_user_setting(local_state)),
            ),
        ];
        properties.push(property(
            "Manifest Path",
            &match &inner.manifest_dir {
                Some(dir) => dir.to_string_lossy().into_owned(),
                None => "N/A".to_string(),
            },
        ));

        let mut disk_space_install_string = "N/A".to_string();
        let mut disk_space_retain_string = "N/A".to_string();
        if let Some(free_space) = inner.initial_free_space {
            let install_required = DISK_SPACE_REQUIRED_FOR_ON_DEVICE_MODEL_INSTALL;
            let retain_required = DISK_SPACE_REQUIRED_FOR_ON_DEVICE_MODEL_RETAIN;
            let is_install_available =
                is_free_disk_space_sufficient_for_on_device_model_install(free_space);
            let is_retain_available =
                !is_free_disk_space_too_low_for_on_device_model_install(free_space);
            disk_space_install_string = format!(
                "{} ({} MiB available, {} MiB required)",
                yes_no(is_install_available),
                free_space.in_mib(),
                install_required.in_mib()
            );
            disk_space_retain_string = format!(
                "{} ({} MiB available, {} MiB required)",
                yes_no(is_retain_available),
                free_space.in_mib(),
                retain_required.in_mib()
            );
        }
        properties.push(property(
            "Enough disk space to install",
            &disk_space_install_string,
        ));
        properties.push(property(
            "Enough disk space to retain",
            &disk_space_retain_string,
        ));

        let manifest_state = match &inner.manifest {
            // Uninstall manifests are directory-less placeholders.
            // Open issue crbug.com/595817773: surface the active UninstallReason.
            Some(manifest) if manifest.get_directory().as_os_str().is_empty() => {
                "Uninstall Manifest"
            }
            Some(_) => "Loaded",
            None => "Not Loaded",
        };
        properties.push(property("Manifest State", manifest_state));
        properties
    }

    /// `OnDiskSpaceEvaluated`: called once when the initial disk-space
    /// evaluation completes.
    fn on_disk_space_evaluated(this: &Rc<RefCell<Inner<R>>>) {
        {
            let mut inner = this.borrow_mut();
            inner.initial_disk_space_evaluated = true;
            inner.initial_free_space = inner.disk_space_status.free_space();
            if let Some(free_space) = inner.initial_free_space {
                inner.histograms.record(
                    "OptimizationGuide.OnDeviceModel.FreeDiskSpace",
                    free_space.in_mib(),
                );
            }
        }
        Self::on_inputs_changed(this);
    }

    /// `OnStagingDiskSpaceEvaluated`.
    fn on_staging_disk_space_evaluated(this: &Rc<RefCell<Inner<R>>>, free_space: Option<ByteSize>) {
        if let Some(free_space) = free_space {
            this.borrow().histograms.record(
                "OptimizationGuide.OnDeviceModel.StagingFreeDiskSpace",
                free_space.in_mib(),
            );
        }
    }

    /// `OnManifestReady`: called when the manifest is ready, updated, or
    /// missing (`None`).
    fn on_manifest_ready(this: &Rc<RefCell<Inner<R>>>, manifest_dir: Option<PathBuf>) {
        {
            let mut inner = this.borrow_mut();
            match manifest_dir {
                None => {
                    if inner.manifest_dir.is_some() {
                        return;
                    }
                    inner.notify_manifest_missing = true;
                }
                Some(dir) => {
                    inner.manifest_dir = Some(dir);
                    inner.notify_manifest_missing = false;
                }
            }
        }
        Self::on_inputs_changed(this);
    }

    /// `OnInputsChanged`: called when an input changes, to determine whether
    /// the manifest should change.
    fn on_inputs_changed(this: &Rc<RefCell<Inner<R>>>) {
        let decision = {
            let mut inner = this.borrow_mut();
            // Always wait for the performance class and the initial disk-space
            // evaluation before selecting any manifest, including uninstall
            // manifests, so `DiskSpaceStatus` has been evaluated before the first
            // manifest arrives.
            if !inner
                .performance_classifier
                .is_performance_class_available()
                || !inner.initial_disk_space_evaluated
            {
                InputsDecision::Nothing
            } else if !is_allowed_by_policy(&inner.features, &inner.local_state) {
                InputsDecision::Uninstall(UninstallReason::DisallowedByPolicy)
            } else if !is_allowed_by_user_setting(&inner.local_state) {
                InputsDecision::Uninstall(UninstallReason::DisallowedByUser)
            } else if !inner.performance_classifier.is_device_capable() {
                InputsDecision::Uninstall(UninstallReason::DeviceNotCapable)
            } else if inner
                .initial_free_space
                .is_some_and(is_free_disk_space_too_low_for_on_device_model_install)
            {
                InputsDecision::Uninstall(UninstallReason::InsufficientDisk)
            } else if let Some(directory) = inner.manifest_dir.clone() {
                InputsDecision::Load {
                    directory,
                    category: get_device_category(&inner.features, &inner.performance_classifier),
                }
            } else {
                let notify = std::mem::replace(&mut inner.notify_manifest_missing, false);
                if notify && inner.manifest.is_none() {
                    InputsDecision::NotifyMissing(inner.on_manifest_changed.clone())
                } else {
                    InputsDecision::Nothing
                }
            }
        };
        match decision {
            InputsDecision::Nothing => {}
            InputsDecision::Uninstall(reason) => Self::use_uninstall_manifest(this, reason),
            InputsDecision::NotifyMissing(callback) => callback(None),
            InputsDecision::Load {
                directory,
                category,
            } => {
                let (load_task_runner, features, chrome_version, histograms) = {
                    let inner = this.borrow();
                    (
                        inner.load_task_runner.clone(),
                        inner.features.clone(),
                        inner.chrome_version.clone(),
                        inner.histograms.clone(),
                    )
                };
                let weak: Weak<RefCell<Inner<R>>> = Rc::downgrade(this);
                Manifest::load(
                    &load_task_runner,
                    directory,
                    category,
                    chrome_version,
                    features,
                    histograms,
                    Box::new(move |result| {
                        if let Some(this) = weak.upgrade() {
                            Self::on_manifest_loaded(&this, result);
                        }
                    }),
                );
            }
        }
    }

    /// `UseUninstallManifest`: selects the manifest that uninstalls every asset.
    fn use_uninstall_manifest(this: &Rc<RefCell<Inner<R>>>, reason: UninstallReason) {
        let notification = {
            let mut inner = this.borrow_mut();
            let replace = match &inner.manifest {
                None => true,
                Some(manifest) => manifest.has_assets(),
            };
            if replace {
                let manifest = Manifest::new(reason);
                inner.manifest = Some(manifest.clone());
                Some((inner.on_manifest_changed.clone(), manifest))
            } else {
                None
            }
        };
        if let Some((callback, manifest)) = notification {
            callback(Some(manifest));
        }
    }

    /// `OnManifestLoaded`: called when the manifest is loaded.
    fn on_manifest_loaded(this: &Rc<RefCell<Inner<R>>>, result: Result<Manifest, ParseError>) {
        let outcome = LoadOutcome::from_parse_result(&result);
        let histograms = this.borrow().histograms.clone();
        histograms.record(
            "OptimizationGuide.OnDeviceModel.ManifestLoadOutcome",
            i64::from(outcome as i32),
        );
        let (policy_allowed, user_allowed) = {
            let inner = this.borrow();
            (
                is_allowed_by_policy(&inner.features, &inner.local_state),
                is_allowed_by_user_setting(&inner.local_state),
            )
        };
        if !policy_allowed {
            Self::use_uninstall_manifest(this, UninstallReason::DisallowedByPolicy);
            return;
        }
        if !user_allowed {
            Self::use_uninstall_manifest(this, UninstallReason::DisallowedByUser);
            return;
        }
        match result {
            Err(_) => {
                // Report load failures only before any manifest is selected, so a
                // loaded valid or uninstall manifest stays active.
                // Open issue crbug.com/590201016: reject invalid manifests at install
                // time so the last valid manifest stays on disk and features also
                // work after restarts.
                let notification = {
                    let inner = this.borrow();
                    if inner.manifest.is_none() {
                        Some(inner.on_manifest_changed.clone())
                    } else {
                        None
                    }
                };
                if let Some(callback) = notification {
                    callback(None);
                }
            }
            Ok(manifest) => {
                let callback = {
                    let mut inner = this.borrow_mut();
                    inner.manifest = Some(manifest.clone());
                    inner.on_manifest_changed.clone()
                };
                callback(Some(manifest));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_outcome_values_are_the_logged_numbers() {
        assert_eq!(LoadOutcome::Success as i32, 0);
        assert_eq!(LoadOutcome::InvalidTargetVersion as i32, 7);
        assert_eq!(LoadOutcome::MAX_VALUE as i32, 7);
    }
}
