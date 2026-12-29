// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `components/sync/service/device_statistics_tracker.h` and
//! `device_statistics_tracker.cc`.
//!
//! The tracker sends a `DeviceStatisticsRequest` for every account on the
//! device and, once they all complete, records metrics about the result.
//!
//! The C++ class reads global state, which this port takes as seams:
//! - [`IdentityManager`] is the part of `signin::IdentityManager` that the
//!   tracker calls.
//! - [`chromium_base::time::Clock`] stands in for `base::Time::Now()`.
//! - [`TaskPoster`] stands in for the sequenced task runner that runs the
//!   callback after the tracker has finished without requests.
//! - [`SecureRandom`] stands in for `base::RandBytesAsVector()` in the cache
//!   GUID.
//! - [`LocalBuild`] says which operating system this build runs on, in place
//!   of the `BUILDFLAG(IS_*)` checks of `GetLocalPlatform()`.
//! - The histograms are a [`Histograms`] value, which records each sample that
//!   the C++ code records through `base::UmaHistogram*`.

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::strings::base64_encode;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics;
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use chromium_proto::components::sync::protocol::sync_enums::{
    SyncEnums_DeviceFormFactor, SyncEnums_OsType,
};
use components_history_s2::base::sync_util::is_igsa_sync_user_agent;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::data_type::{get_data_type_from_specifics_field_number, DataType};
use components_sync_s1::base::time::proto_time_to_time;
use components_sync_s3::engine::net::url_translator::append_sync_query_string;
use components_sync_s3::service::device_statistics_request::{
    DeviceStatisticsRequest, DeviceStatisticsRequestState,
};
use google_apis_gaia_s1::gaia_id::GaiaId;
use third_party_api::crypto::SecureRandom;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// A device is considered active if it has been used within this amount of
/// time: `kDeviceActivityTimeRange`.
const DEVICE_ACTIVITY_TIME_RANGE: TimeDelta = TimeDelta::from_days(28);

/// The `signin::IdentityManager` calls of the tracker.
pub trait IdentityManager {
    /// `GetPrimaryAccountInfo(consent_level)`.
    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo;

    /// `AreRefreshTokensLoaded()`.
    fn are_refresh_tokens_loaded(&self) -> bool;

    /// `GetAccountsWithRefreshTokens()`.
    fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo>;
}

/// Posts a task that runs later, on the sequence of the tracker. The task may
/// run after the caller has returned, as `SequencedTaskRunner::PostTask` does.
pub trait TaskPoster {
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// Which operating system the running build is for. `GetLocalPlatform()` maps
/// it to a [`Platform`]. `Other` is a system that the tracker does not know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalBuild {
    Windows,
    Mac,
    Linux,
    ChromeOs,
    Android,
    Ios,
    Other,
}

/// `GetLocalPlatform()`.
pub fn get_local_platform(local_build: LocalBuild) -> Option<Platform> {
    match local_build {
        LocalBuild::Windows => Some(Platform::Windows),
        LocalBuild::Mac => Some(Platform::Mac),
        LocalBuild::Linux => Some(Platform::Linux),
        LocalBuild::ChromeOs => Some(Platform::ChromeOs),
        LocalBuild::Android => Some(Platform::Android),
        LocalBuild::Ios => Some(Platform::Ios),
        LocalBuild::Other => None,
    }
}

/// Makes a request for `DeviceStatisticsTracker`: `RequestFactory`.
pub type RequestFactory = Rc<dyn Fn(&CoreAccountInfo, &GURL) -> Box<dyn DeviceStatisticsRequest>>;

/// The seams and the histogram sink that the tracker uses.
pub struct TrackerDeps {
    pub identity_manager: Rc<dyn IdentityManager>,
    pub clock: Rc<dyn Clock>,
    pub task_poster: Rc<dyn TaskPoster>,
    pub random: Rc<dyn SecureRandom>,
    pub local_build: LocalBuild,
}

/// `DeviceStatisticsTracker::RequestsCompletedSuccess`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RequestsCompletedSuccess {
    /// Overall successful, metrics will be recorded.
    AllSucceeded = 0,
    PrimarySucceededButNonPrimaryFailed = 1,
    /// Overall failed, no further metrics will be recorded.
    PrimaryFailedButNonPrimarySucceeded = 2,
    AllFailed = 3,
    PrimaryAccountChangedOrRemoved = 4,
    PrimaryNaAndSomeNonPrimaryFailed = 5,
}

impl RequestsCompletedSuccess {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::PrimaryNaAndSomeNonPrimaryFailed;
}

/// `DeviceStatisticsTracker::AccountsHaveOtherDevicesSummary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AccountsHaveOtherDevicesSummary {
    PrimaryYesNonPrimaryNa = 0,
    PrimaryNoNonPrimaryNa = 1,
    PrimaryYesNonPrimaryYes = 2,
    PrimaryYesNonPrimaryNo = 3,
    PrimaryNoNonPrimaryYes = 4,
    PrimaryNoNonPrimaryNo = 5,
    PrimaryNaNonPrimaryYes = 6,
    PrimaryNaNonPrimaryNo = 7,
    NoAccounts = 8,
}

impl AccountsHaveOtherDevicesSummary {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoAccounts;
}

/// `DeviceStatisticsTracker::AccountsHaveOtherPlatformsSummary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AccountsHaveOtherPlatformsSummary {
    PrimaryYesNonPrimaryNa = 0,
    PrimaryNoNonPrimaryNa = 1,
    PrimaryYesNonPrimaryYes = 2,
    PrimaryYesNonPrimaryNo = 3,
    PrimaryNoNonPrimaryYes = 4,
    PrimaryNoNonPrimaryNo = 5,
    PrimaryNaNonPrimaryYes = 6,
    PrimaryNaNonPrimaryNo = 7,
    NoAccounts = 8,
}

impl AccountsHaveOtherPlatformsSummary {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoAccounts;
}

/// `DeviceStatisticsTracker::MultiDeviceReadiness`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MultiDeviceReadiness {
    /// There is no primary account on the current device.
    SignedOut = 0,
    /// There is a primary account on the current device, but no other devices.
    SingleDevice = 1,
    /// There are other devices, but there is no history opt-in across this
    /// device and others.
    MultiDeviceWithoutHistory = 2,
    /// There are other devices, and both this device plus at least one other
    /// device have history opt-in.
    MultiDeviceWithHistory = 3,
}

impl MultiDeviceReadiness {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MultiDeviceWithHistory;
}

/// `DeviceStatisticsTracker::MultiPlatformReadiness`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MultiPlatformReadiness {
    /// There is no primary account on the current device.
    SignedOut = 0,
    /// There is a primary account on the current device, but no other
    /// platforms.
    SinglePlatform = 1,
    /// There are other platforms, but there is no history opt-in across this
    /// platform and others.
    MultiPlatformWithoutHistory = 2,
    /// There are other platforms, and both this platform plus at least one
    /// other platform have history opt-in.
    MultiPlatformWithHistory = 3,
}

impl MultiPlatformReadiness {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MultiPlatformWithHistory;
}

/// `DeviceStatisticsTracker::Platform`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum Platform {
    Windows = 0,
    Mac = 1,
    Linux = 2,
    ChromeOs = 3,
    Android = 4,
    Ios = 5,
}

impl Platform {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Ios;
}

/// `DeviceStatisticsTracker::PlatformAndFormFactor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PlatformAndFormFactor {
    WindowsDesktop = 0,
    WindowsOther = 1,
    MacDesktop = 2,
    MacOther = 3,
    LinuxDesktop = 4,
    LinuxOther = 5,
    ChromeOsDesktop = 6,
    ChromeOsTablet = 7,
    ChromeOsOther = 8,
    AndroidPhone = 9,
    AndroidTablet = 10,
    AndroidDesktop = 11,
    AndroidOther = 12,
    IosPhone = 13,
    IosTablet = 14,
    IosOther = 15,
}

impl PlatformAndFormFactor {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::IosOther;
}

/// `DeviceStatisticsTracker::HistoryOptInDevicesSummary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum HistoryOptInDevicesSummary {
    ThisDeviceYesOtherDevicesNa = 0,
    ThisDeviceNoOtherDevicesNa = 1,
    ThisDeviceYesOtherDevicesYes = 2,
    ThisDeviceYesOtherDevicesNo = 3,
    ThisDeviceNoOtherDevicesYes = 4,
    ThisDeviceNoOtherDevicesNo = 5,
}

impl HistoryOptInDevicesSummary {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ThisDeviceNoOtherDevicesNo;
}

/// `DeviceStatisticsTracker::HistoryOptInPlatformsSummary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum HistoryOptInPlatformsSummary {
    ThisPlatformYesOtherPlatformsNa = 0,
    ThisPlatformNoOtherPlatformsNa = 1,
    ThisPlatformYesOtherPlatformsYes = 2,
    ThisPlatformYesOtherPlatformsNo = 3,
    ThisPlatformNoOtherPlatformsYes = 4,
    ThisPlatformNoOtherPlatformsNo = 5,
}

impl HistoryOptInPlatformsSummary {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ThisPlatformNoOtherPlatformsNo;
}

/// `DeviceStatisticsTracker::DeviceData`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceData {
    pub platform_and_form_factor: PlatformAndFormFactor,
    pub history_opt_in: bool,
}

/// `DeviceStatisticsTracker::RequestFailed`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequestFailed;

/// The results of each request: the devices of the account, or a failure.
pub type OtherDevicesByGaia = BTreeMap<GaiaId, Result<Vec<DeviceData>, RequestFailed>>;

/// `DeviceStatisticsTracker::GetPlatform`.
pub fn get_platform(platform_and_form_factor: PlatformAndFormFactor) -> Platform {
    match platform_and_form_factor {
        PlatformAndFormFactor::WindowsDesktop | PlatformAndFormFactor::WindowsOther => {
            Platform::Windows
        }
        PlatformAndFormFactor::MacDesktop | PlatformAndFormFactor::MacOther => Platform::Mac,
        PlatformAndFormFactor::LinuxDesktop | PlatformAndFormFactor::LinuxOther => Platform::Linux,
        PlatformAndFormFactor::ChromeOsDesktop
        | PlatformAndFormFactor::ChromeOsTablet
        | PlatformAndFormFactor::ChromeOsOther => Platform::ChromeOs,
        PlatformAndFormFactor::AndroidPhone
        | PlatformAndFormFactor::AndroidTablet
        | PlatformAndFormFactor::AndroidDesktop
        | PlatformAndFormFactor::AndroidOther => Platform::Android,
        PlatformAndFormFactor::IosPhone
        | PlatformAndFormFactor::IosTablet
        | PlatformAndFormFactor::IosOther => Platform::Ios,
    }
}

/// `PlatformFromProto`. The OS types that are unknown, deprecated or not
/// interesting give `None`, as in C++. A number that is not in the enum also
/// gives `None`, where the C++ `switch` has no case.
fn platform_from_proto(os_type: SyncEnums_OsType) -> Option<Platform> {
    match os_type {
        SyncEnums_OsType::OS_TYPE_WINDOWS => Some(Platform::Windows),
        SyncEnums_OsType::OS_TYPE_MAC => Some(Platform::Mac),
        SyncEnums_OsType::OS_TYPE_LINUX => Some(Platform::Linux),
        SyncEnums_OsType::OS_TYPE_CHROME_OS_ASH => Some(Platform::ChromeOs),
        SyncEnums_OsType::OS_TYPE_ANDROID => Some(Platform::Android),
        SyncEnums_OsType::OS_TYPE_IOS => Some(Platform::Ios),
        _ => None,
    }
}

/// `PlatformAndFormFactorFromProto`.
fn platform_and_form_factor_from_proto(
    os_type: SyncEnums_OsType,
    form_factor: SyncEnums_DeviceFormFactor,
) -> Option<PlatformAndFormFactor> {
    let platform = platform_from_proto(os_type)?;
    let desktop = form_factor == SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_DESKTOP;
    let tablet = form_factor == SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TABLET;
    let phone = form_factor == SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE;
    Some(match platform {
        Platform::Windows => {
            if desktop {
                PlatformAndFormFactor::WindowsDesktop
            } else {
                PlatformAndFormFactor::WindowsOther
            }
        }
        Platform::Mac => {
            if desktop {
                PlatformAndFormFactor::MacDesktop
            } else {
                PlatformAndFormFactor::MacOther
            }
        }
        Platform::Linux => {
            if desktop {
                PlatformAndFormFactor::LinuxDesktop
            } else {
                PlatformAndFormFactor::LinuxOther
            }
        }
        Platform::ChromeOs => {
            if desktop {
                PlatformAndFormFactor::ChromeOsDesktop
            } else if tablet {
                PlatformAndFormFactor::ChromeOsTablet
            } else {
                PlatformAndFormFactor::ChromeOsOther
            }
        }
        Platform::Android => {
            if phone {
                PlatformAndFormFactor::AndroidPhone
            } else if tablet {
                PlatformAndFormFactor::AndroidTablet
            } else if desktop {
                PlatformAndFormFactor::AndroidDesktop
            } else {
                PlatformAndFormFactor::AndroidOther
            }
        }
        Platform::Ios => {
            if phone {
                PlatformAndFormFactor::IosPhone
            } else if tablet {
                PlatformAndFormFactor::IosTablet
            } else {
                PlatformAndFormFactor::IosOther
            }
        }
    })
}

/// `IsOptedInToHistory`: whether the device is interested in history
/// invalidations. Checks `HISTORY_DELETE_DIRECTIVES` rather than `HISTORY`,
/// since Android devices are generally not subscribed to `HISTORY`.
fn is_opted_in_to_history(device_info: &DeviceInfoSpecifics) -> bool {
    device_info
        .invalidation_fields()
        .interested_data_type_ids
        .iter()
        .any(|&data_type_number| {
            get_data_type_from_specifics_field_number(data_type_number)
                == DataType::HistoryDeleteDirectives
        })
}

/// `GenerateCacheGUID`: 128 bits of randomness, base64 encoded.
fn generate_cache_guid(random: &dyn SecureRandom) -> String {
    const GUID_BYTES: usize = 128 / 8;
    let mut bytes = vec![0u8; GUID_BYTES];
    random.fill(&mut bytes);
    base64_encode(&bytes)
}

/// `ShouldRecordOutcomeMetrics`.
fn should_record_outcome_metrics(success: RequestsCompletedSuccess) -> bool {
    match success {
        RequestsCompletedSuccess::AllSucceeded
        | RequestsCompletedSuccess::PrimarySucceededButNonPrimaryFailed
        | RequestsCompletedSuccess::PrimaryNaAndSomeNonPrimaryFailed => true,
        RequestsCompletedSuccess::PrimaryFailedButNonPrimarySucceeded
        | RequestsCompletedSuccess::AllFailed
        | RequestsCompletedSuccess::PrimaryAccountChangedOrRemoved => false,
    }
}

/// `DeduplicateEntities`. Keeps one entry per device that is recently used,
/// and whose activity time range does not overlap with a newer entity of the
/// same form factor and OS.
fn deduplicate_entities(
    entities: &[SyncEntity],
    current_device_cache_guids: &BTreeSet<String>,
    now: Time,
    use_legacy_early_exclusion_of_current_device: bool,
) -> Vec<DeviceData> {
    // Group all the relevant DeviceInfos by OS and form factor.
    let mut devices_by_type: BTreeMap<(i32, i32), Vec<&SyncEntity>> = BTreeMap::new();
    for entity in entities {
        let device = entity.specifics().device_info();
        // Only consider Chrome devices (not Google Play Services or iGSA).
        if !device.has_chrome_version_info() || is_igsa_sync_user_agent(device.sync_user_agent()) {
            continue;
        }

        if use_legacy_early_exclusion_of_current_device
            && current_device_cache_guids.contains(device.cache_guid())
        {
            continue;
        }

        // Only consider recently-used devices.
        let last_updated_time = proto_time_to_time(device.last_updated_timestamp());
        if now - last_updated_time > DEVICE_ACTIVITY_TIME_RANGE {
            continue;
        }

        // This is a relevant device.
        devices_by_type
            .entry((device.device_form_factor().0, device.os_type().0))
            .or_default()
            .push(entity);
    }

    let mut deduped_devices = Vec::new();

    // Heuristically de-dupe entities based on their activity time ranges:
    // If two entries have non-overlapping activity times (ctime/mtime), they
    // most likely represent the same device, just with different cache GUIDs.
    // As an approximation, to avoid an O(n^2) algorithm, just de-dupe all
    // entries against the last-created one.
    for type_entities in devices_by_type.values() {
        assert!(!type_entities.is_empty(), "CHECK(!type_entities.empty())");
        let max_ctime = type_entities
            .iter()
            .map(|entity| entity.ctime())
            .max()
            .unwrap_or(i64::MIN);
        for &entity in type_entities {
            // Don't consider the current device. This is done after computing
            // `max_ctime`, so stale pre-reset entities from the current device
            // are still deduplicated against it.
            let device = entity.specifics().device_info();
            if current_device_cache_guids.contains(device.cache_guid()) {
                assert!(!use_legacy_early_exclusion_of_current_device);
                continue;
            }

            if entity.mtime() < max_ctime {
                // This entity was last used before the newest one was created.
                // That means it's likely the same device, just with a different
                // cache GUID.
                continue;
            }

            // Figure out the platform and form factor of the device, and skip
            // unknown or uninteresting ones.
            let Some(platform_and_form_factor) =
                platform_and_form_factor_from_proto(device.os_type(), device.device_form_factor())
            else {
                continue;
            };

            let platform = platform_from_proto(device.os_type());
            assert_eq!(platform, Some(get_platform(platform_and_form_factor)));

            // Figure out whether the device has opted in to history.
            let history_opt_in = is_opted_in_to_history(device);

            deduped_devices.push(DeviceData {
                platform_and_form_factor,
                history_opt_in,
            });
        }
    }

    deduped_devices
}

/// `GetOverallDevicesOutcome`.
fn get_overall_devices_outcome(
    other_devices_by_gaia: &OtherDevicesByGaia,
    primary_account: &CoreAccountInfo,
) -> AccountsHaveOtherDevicesSummary {
    if other_devices_by_gaia.is_empty() {
        return AccountsHaveOtherDevicesSummary::NoAccounts;
    }

    let mut primary_account_has_other_devices = false;
    let mut non_primary_account_has_other_devices = false;
    for (gaia, other_devices) in other_devices_by_gaia {
        if let Ok(devices) = other_devices {
            if !devices.is_empty() {
                if *gaia == primary_account.gaia {
                    primary_account_has_other_devices = true;
                } else {
                    non_primary_account_has_other_devices = true;
                }
            }
        }
    }

    if !primary_account.is_empty() {
        assert!(other_devices_by_gaia.contains_key(&primary_account.gaia));
        let has_non_primary_account = other_devices_by_gaia.len() > 1;
        if has_non_primary_account {
            match (
                non_primary_account_has_other_devices,
                primary_account_has_other_devices,
            ) {
                (true, true) => AccountsHaveOtherDevicesSummary::PrimaryYesNonPrimaryYes,
                (true, false) => AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryYes,
                (false, true) => AccountsHaveOtherDevicesSummary::PrimaryYesNonPrimaryNo,
                (false, false) => AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryNo,
            }
        } else if primary_account_has_other_devices {
            AccountsHaveOtherDevicesSummary::PrimaryYesNonPrimaryNa
        } else {
            AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryNa
        }
    } else if non_primary_account_has_other_devices {
        AccountsHaveOtherDevicesSummary::PrimaryNaNonPrimaryYes
    } else {
        AccountsHaveOtherDevicesSummary::PrimaryNaNonPrimaryNo
    }
}

/// `GetPrimaryAccountMultiDeviceReadiness`.
fn get_primary_account_multi_device_readiness(
    has_primary_account: bool,
    primary_account_history_opt_in: bool,
    other_devices: usize,
    other_devices_with_history_opt_in: usize,
) -> MultiDeviceReadiness {
    if !has_primary_account {
        return MultiDeviceReadiness::SignedOut;
    }
    if other_devices == 0 {
        return MultiDeviceReadiness::SingleDevice;
    }
    if !primary_account_history_opt_in || other_devices_with_history_opt_in == 0 {
        return MultiDeviceReadiness::MultiDeviceWithoutHistory;
    }
    MultiDeviceReadiness::MultiDeviceWithHistory
}

/// `GetHistoryOptInDevicesSummary`.
fn get_history_opt_in_devices_summary(
    primary_account_history_opt_in: bool,
    other_devices: usize,
    other_devices_with_history_opt_in: usize,
) -> HistoryOptInDevicesSummary {
    if other_devices == 0 {
        return if primary_account_history_opt_in {
            HistoryOptInDevicesSummary::ThisDeviceYesOtherDevicesNa
        } else {
            HistoryOptInDevicesSummary::ThisDeviceNoOtherDevicesNa
        };
    }

    if other_devices_with_history_opt_in > 0 {
        return if primary_account_history_opt_in {
            HistoryOptInDevicesSummary::ThisDeviceYesOtherDevicesYes
        } else {
            HistoryOptInDevicesSummary::ThisDeviceNoOtherDevicesYes
        };
    }

    if primary_account_history_opt_in {
        HistoryOptInDevicesSummary::ThisDeviceYesOtherDevicesNo
    } else {
        HistoryOptInDevicesSummary::ThisDeviceNoOtherDevicesNo
    }
}

/// `RecordOverallDevicesOutcome`.
fn record_overall_devices_outcome(
    histograms: &Histograms,
    other_devices_by_gaia: &OtherDevicesByGaia,
    primary_account: &CoreAccountInfo,
    histogram_version: &str,
) {
    let outcome = get_overall_devices_outcome(other_devices_by_gaia, primary_account);
    histograms.record(
        &format!("Sync.DeviceStatistics.Outcome.Overall{histogram_version}"),
        outcome as i64,
    );
}

/// `RecordPrimaryAccountMultiDeviceReadiness`.
fn record_primary_account_multi_device_readiness(
    histograms: &Histograms,
    has_primary_account: bool,
    primary_account_history_opt_in: bool,
    other_devices: usize,
    other_devices_with_history_opt_in: usize,
    histogram_version: &str,
) {
    let readiness = get_primary_account_multi_device_readiness(
        has_primary_account,
        primary_account_history_opt_in,
        other_devices,
        other_devices_with_history_opt_in,
    );
    histograms.record(
        &format!(
            "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness{histogram_version}"
        ),
        readiness as i64,
    );
}

/// `RecordDevicesOutcomeMetrics`.
fn record_devices_outcome_metrics(
    histograms: &Histograms,
    other_devices_by_gaia: &OtherDevicesByGaia,
    primary_account: &CoreAccountInfo,
    primary_account_history_opt_in: bool,
    histogram_version: &str,
) {
    record_overall_devices_outcome(
        histograms,
        other_devices_by_gaia,
        primary_account,
        histogram_version,
    );

    for (gaia, other_devices) in other_devices_by_gaia {
        // The statistics request for this account failed, so nothing to record.
        let Ok(other_devices) = other_devices else {
            continue;
        };

        let is_primary = *gaia == primary_account.gaia;
        let infix = if is_primary {
            "PrimaryAccount"
        } else {
            "NonPrimaryAccount"
        };

        histograms.record(
            &format!(
                "Sync.DeviceStatistics.Outcome.{infix}.NumberOfAdditionalClients{histogram_version}"
            ),
            other_devices.len() as i64,
        );

        let other_devices_with_history_opt_in = other_devices
            .iter()
            .filter(|device| device.history_opt_in)
            .count();
        histograms.record(
            &format!(
                "Sync.DeviceStatistics.Outcome.{infix}.NumberOfAdditionalClientsWithHistoryOptIn{histogram_version}"
            ),
            other_devices_with_history_opt_in as i64,
        );

        if is_primary {
            record_primary_account_multi_device_readiness(
                histograms,
                true,
                primary_account_history_opt_in,
                other_devices.len(),
                other_devices_with_history_opt_in,
                histogram_version,
            );

            histograms.record(
                &format!(
                    "Sync.DeviceStatistics.Outcome.PrimaryAccount.HistoryOptIn{histogram_version}"
                ),
                get_history_opt_in_devices_summary(
                    primary_account_history_opt_in,
                    other_devices.len(),
                    other_devices_with_history_opt_in,
                ) as i64,
            );
        }

        for device in other_devices {
            histograms.record(
                &format!(
                    "Sync.DeviceStatistics.Outcome.{infix}.PlatformOfAdditionalClient{histogram_version}"
                ),
                get_platform(device.platform_and_form_factor) as i64,
            );
            histograms.record(
                &format!(
                    "Sync.DeviceStatistics.Outcome.{infix}.PlatformAndFormFactorOfAdditionalClient{histogram_version}"
                ),
                device.platform_and_form_factor as i64,
            );
        }
    }
}

/// The state of one tracker. Callbacks of requests and posted tasks hold a
/// `Weak` reference to it, so that they do nothing once the tracker is gone.
struct Inner {
    identity_manager: Rc<dyn IdentityManager>,
    clock: Rc<dyn Clock>,
    task_poster: Rc<dyn TaskPoster>,
    random: Rc<dyn SecureRandom>,
    local_build: LocalBuild,
    histograms: Histograms,
    sync_server_url: GURL,
    request_factory: RequestFactory,
    current_device_cache_guids: BTreeSet<String>,
    // Cached on construction, to later verify it has not changed. May be empty.
    primary_account: CoreAccountInfo,
    // Whether the primary account is opted in to history (on this device).
    primary_account_history_opt_in: bool,
    // Whether the primary account is opted in to history on any device that
    // has the same platform as this device.
    local_platform_history_opt_in: bool,
    callback: Option<Box<dyn FnOnce()>>,
    // Ongoing requests.
    requests: BTreeMap<GaiaId, Box<dyn DeviceStatisticsRequest>>,
    other_devices_by_gaia: OtherDevicesByGaia,
    // Legacy results where the current device was excluded before
    // deduplication.
    other_devices_by_gaia_legacy: OtherDevicesByGaia,
}

impl Inner {
    /// `GetOverallSuccess`.
    fn get_overall_success(&self) -> RequestsCompletedSuccess {
        let current_primary = self
            .identity_manager
            .get_primary_account_info(ConsentLevel::Signin);
        if self.primary_account.gaia != current_primary.gaia {
            return RequestsCompletedSuccess::PrimaryAccountChangedOrRemoved;
        }

        let mut requests_succeeded = 0usize;
        let mut requests_failed = 0usize;
        let mut primary_failed = false;
        for (gaia, other_devices) in &self.other_devices_by_gaia {
            if other_devices.is_ok() {
                requests_succeeded += 1;
            } else {
                requests_failed += 1;
                if *gaia == self.primary_account.gaia {
                    primary_failed = true;
                }
            }
        }

        if requests_succeeded == self.other_devices_by_gaia.len() {
            RequestsCompletedSuccess::AllSucceeded
        } else if requests_failed == self.other_devices_by_gaia.len() {
            RequestsCompletedSuccess::AllFailed
        } else if self.primary_account.is_empty() {
            RequestsCompletedSuccess::PrimaryNaAndSomeNonPrimaryFailed
        } else if primary_failed {
            RequestsCompletedSuccess::PrimaryFailedButNonPrimarySucceeded
        } else {
            RequestsCompletedSuccess::PrimarySucceededButNonPrimaryFailed
        }
    }

    /// `GetOverallPlatformsOutcome`.
    fn get_overall_platforms_outcome(&self) -> AccountsHaveOtherPlatformsSummary {
        if self.other_devices_by_gaia.is_empty() {
            return AccountsHaveOtherPlatformsSummary::NoAccounts;
        }

        let mut primary_account_has_other_platforms = false;
        let mut non_primary_account_has_other_platforms = false;
        let local_platform = get_local_platform(self.local_build);

        for (gaia, other_devices) in &self.other_devices_by_gaia {
            let Ok(devices) = other_devices else {
                continue;
            };
            if devices.is_empty() {
                continue;
            }
            let has_other_platform = devices.iter().any(|device| match local_platform {
                None => true,
                Some(local) => get_platform(device.platform_and_form_factor) != local,
            });

            if has_other_platform {
                if *gaia == self.primary_account.gaia {
                    primary_account_has_other_platforms = true;
                } else {
                    non_primary_account_has_other_platforms = true;
                }
            }
        }

        if !self.primary_account.is_empty() {
            assert!(self
                .other_devices_by_gaia
                .contains_key(&self.primary_account.gaia));
            let has_non_primary_account = self.other_devices_by_gaia.len() > 1;
            if has_non_primary_account {
                match (
                    non_primary_account_has_other_platforms,
                    primary_account_has_other_platforms,
                ) {
                    (true, true) => AccountsHaveOtherPlatformsSummary::PrimaryYesNonPrimaryYes,
                    (true, false) => AccountsHaveOtherPlatformsSummary::PrimaryNoNonPrimaryYes,
                    (false, true) => AccountsHaveOtherPlatformsSummary::PrimaryYesNonPrimaryNo,
                    (false, false) => AccountsHaveOtherPlatformsSummary::PrimaryNoNonPrimaryNo,
                }
            } else if primary_account_has_other_platforms {
                AccountsHaveOtherPlatformsSummary::PrimaryYesNonPrimaryNa
            } else {
                AccountsHaveOtherPlatformsSummary::PrimaryNoNonPrimaryNa
            }
        } else if non_primary_account_has_other_platforms {
            AccountsHaveOtherPlatformsSummary::PrimaryNaNonPrimaryYes
        } else {
            AccountsHaveOtherPlatformsSummary::PrimaryNaNonPrimaryNo
        }
    }

    /// `GetPrimaryAccountMultiPlatformReadiness`.
    fn get_primary_account_multi_platform_readiness(
        &self,
        other_platforms: usize,
        other_platforms_with_history_opt_in: usize,
    ) -> MultiPlatformReadiness {
        if self.primary_account.is_empty() {
            return MultiPlatformReadiness::SignedOut;
        }
        if other_platforms == 0 {
            return MultiPlatformReadiness::SinglePlatform;
        }
        if !self.primary_account_history_opt_in || other_platforms_with_history_opt_in == 0 {
            return MultiPlatformReadiness::MultiPlatformWithoutHistory;
        }
        MultiPlatformReadiness::MultiPlatformWithHistory
    }

    /// `GetHistoryOptInPlatformsSummary`.
    fn get_history_opt_in_platforms_summary(
        &self,
        other_platforms: usize,
        other_platforms_with_history_opt_in: usize,
    ) -> HistoryOptInPlatformsSummary {
        let local = self.local_platform_history_opt_in;
        if other_platforms == 0 {
            return if local {
                HistoryOptInPlatformsSummary::ThisPlatformYesOtherPlatformsNa
            } else {
                HistoryOptInPlatformsSummary::ThisPlatformNoOtherPlatformsNa
            };
        }

        if other_platforms_with_history_opt_in > 0 {
            return if local {
                HistoryOptInPlatformsSummary::ThisPlatformYesOtherPlatformsYes
            } else {
                HistoryOptInPlatformsSummary::ThisPlatformNoOtherPlatformsYes
            };
        }

        if local {
            HistoryOptInPlatformsSummary::ThisPlatformYesOtherPlatformsNo
        } else {
            HistoryOptInPlatformsSummary::ThisPlatformNoOtherPlatformsNo
        }
    }

    /// `RecordOverallPlatformsOutcome`.
    fn record_overall_platforms_outcome(&self) {
        self.histograms.record(
            "Sync.DeviceStatistics.Outcome.OverallMultiPlatform2",
            self.get_overall_platforms_outcome() as i64,
        );
    }

    /// `RecordPrimaryAccountMultiPlatformReadiness`.
    fn record_primary_account_multi_platform_readiness(
        &self,
        other_platforms: usize,
        other_platforms_with_history_opt_in: usize,
    ) {
        self.histograms.record(
            "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiPlatformReadiness2",
            self.get_primary_account_multi_platform_readiness(
                other_platforms,
                other_platforms_with_history_opt_in,
            ) as i64,
        );
    }

    /// `RecordPlatformsOutcomeMetrics`.
    fn record_platforms_outcome_metrics(&self) {
        self.record_overall_platforms_outcome();

        let local_platform = get_local_platform(self.local_build);
        for (gaia, other_devices) in &self.other_devices_by_gaia {
            // The statistics request for this account failed, so nothing to
            // record.
            let Ok(devices) = other_devices else {
                continue;
            };

            let is_primary = *gaia == self.primary_account.gaia;
            let infix = if is_primary {
                "PrimaryAccount"
            } else {
                "NonPrimaryAccount"
            };

            let mut history_opt_in_by_platform: BTreeMap<Platform, bool> = BTreeMap::new();
            for device in devices {
                let platform = get_platform(device.platform_and_form_factor);
                if Some(platform) != local_platform {
                    *history_opt_in_by_platform.entry(platform).or_insert(false) |=
                        device.history_opt_in;
                }
            }
            let other_platforms = history_opt_in_by_platform.len();
            let other_platforms_with_history_opt_in = history_opt_in_by_platform
                .values()
                .filter(|opt_in| **opt_in)
                .count();

            self.histograms.record(
                &format!("Sync.DeviceStatistics.Outcome.{infix}.NumberOfAdditionalPlatforms2"),
                other_platforms as i64,
            );
            self.histograms.record(
                &format!(
                    "Sync.DeviceStatistics.Outcome.{infix}.NumberOfAdditionalPlatformsWithHistoryOptIn2"
                ),
                other_platforms_with_history_opt_in as i64,
            );

            if is_primary {
                self.record_primary_account_multi_platform_readiness(
                    other_platforms,
                    other_platforms_with_history_opt_in,
                );

                self.histograms.record(
                    "Sync.DeviceStatistics.Outcome.PrimaryAccount.HistoryOptInMultiPlatform2",
                    self.get_history_opt_in_platforms_summary(
                        other_platforms,
                        other_platforms_with_history_opt_in,
                    ) as i64,
                );
            }
        }
    }

    /// `RecordDevicesOutcomeMetrics` for the version 2 and 3 results.
    fn record_outcome_metrics_for_all_devices(&self) {
        record_devices_outcome_metrics(
            &self.histograms,
            &self.other_devices_by_gaia_legacy,
            &self.primary_account,
            self.primary_account_history_opt_in,
            "2",
        );
        record_devices_outcome_metrics(
            &self.histograms,
            &self.other_devices_by_gaia,
            &self.primary_account,
            self.primary_account_history_opt_in,
            "3",
        );
        self.record_platforms_outcome_metrics();
    }
}

/// Sends a `DeviceStatisticsRequest` for every account on the device, and once
/// they all complete, records metrics about this.
pub struct DeviceStatisticsTracker {
    inner: Rc<RefCell<Inner>>,
    histograms: Histograms,
}

impl DeviceStatisticsTracker {
    /// The C++ constructor. `deps.identity_manager` must not be null, which the
    /// type guarantees here.
    pub fn new(
        deps: TrackerDeps,
        sync_server_url: GURL,
        request_factory: RequestFactory,
        current_device_cache_guids: BTreeSet<String>,
    ) -> Self {
        let primary_account = deps
            .identity_manager
            .get_primary_account_info(ConsentLevel::Signin);
        let histograms = Histograms::default();
        let inner = Inner {
            identity_manager: deps.identity_manager,
            clock: deps.clock,
            task_poster: deps.task_poster,
            random: deps.random,
            local_build: deps.local_build,
            histograms: histograms.clone(),
            sync_server_url,
            request_factory,
            current_device_cache_guids,
            primary_account,
            primary_account_history_opt_in: false,
            local_platform_history_opt_in: false,
            callback: None,
            requests: BTreeMap::new(),
            other_devices_by_gaia: BTreeMap::new(),
            other_devices_by_gaia_legacy: BTreeMap::new(),
        };
        Self {
            inner: Rc::new(RefCell::new(inner)),
            histograms,
        }
    }

    /// The histograms that the tracker records. Clones share the samples.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// `Start`. If there was no previous invocation today, sends the
    /// requests for all accounts. Once they all complete, records metrics and
    /// then runs `callback`. If `self` is destroyed, `callback` does not run
    /// anymore. Must only be called after refresh tokens have been loaded.
    ///
    /// `url_functions` builds the URLs of the requests, as `GURL::ReplaceComponents`
    /// and `AppendSyncQueryString` do in C++.
    ///
    /// # Panics
    ///
    /// Panics if `start` was already called, or if the refresh tokens are not
    /// loaded: the C++ `CHECK`s.
    pub fn start<U: UrlFunctions>(&self, url_functions: &U, callback: Box<dyn FnOnce()>) {
        let identity_manager = {
            let inner = self.inner.borrow();
            assert!(inner.callback.is_none(), "CHECK(!callback_)");
            inner.identity_manager.clone()
        };
        assert!(
            identity_manager.are_refresh_tokens_loaded(),
            "CHECK(AreRefreshTokensLoaded())"
        );
        self.inner.borrow_mut().callback = Some(callback);

        let accounts = identity_manager.get_accounts_with_refresh_tokens();
        let primary_account = self.inner.borrow().primary_account.clone();

        if !primary_account.is_empty() && !accounts.contains(&primary_account) {
            // The primary account must have been removed between the
            // constructor and now, or something is wrong with the
            // IdentityManager.
            post_run_callback(&self.inner);
            return;
        }

        if primary_account.is_empty() {
            // Record the PrimaryAccountMulti[Device|Platform]Readiness metrics
            // for the signed-out case.
            let inner = self.inner.borrow();
            record_primary_account_multi_device_readiness(
                &inner.histograms,
                false,
                false,
                0,
                0,
                "2",
            );
            record_primary_account_multi_device_readiness(
                &inner.histograms,
                false,
                false,
                0,
                0,
                "3",
            );
            inner.record_primary_account_multi_platform_readiness(0, 0);
        }

        // If there are no accounts at all, there is not much to do.
        if accounts.is_empty() {
            {
                let inner = self.inner.borrow();
                record_overall_devices_outcome(
                    &inner.histograms,
                    &inner.other_devices_by_gaia_legacy,
                    &inner.primary_account,
                    "2",
                );
                record_overall_devices_outcome(
                    &inner.histograms,
                    &inner.other_devices_by_gaia,
                    &inner.primary_account,
                    "3",
                );
                inner.record_overall_platforms_outcome();
            }
            post_run_callback(&self.inner);
            return;
        }

        let (base_url, request_factory, random, histograms) = {
            let inner = self.inner.borrow();
            (
                request_base_url(url_functions, &inner.sync_server_url),
                inner.request_factory.clone(),
                inner.random.clone(),
                inner.histograms.clone(),
            )
        };

        for account in &accounts {
            let request_url = append_sync_query_string(
                url_functions,
                &base_url,
                &generate_cache_guid(random.as_ref()),
            );
            let request = request_factory(account, &request_url);
            self.inner
                .borrow_mut()
                .requests
                .insert(account.gaia.clone(), request);
        }

        let gaias: Vec<GaiaId> = self.inner.borrow().requests.keys().cloned().collect();
        for gaia in gaias {
            // The request is taken out of the map while it is started, so that
            // the map is not borrowed when the request runs code.
            let request = self.inner.borrow_mut().requests.remove(&gaia);
            let Some(mut request) = request else {
                continue;
            };
            let weak = Rc::downgrade(&self.inner);
            let done_gaia = gaia.clone();
            // The request owns this callback, so `self` is not destroyed
            // while the request runs.
            request.start(Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    request_done_for_gaia_id(&inner, &done_gaia);
                }
            }));
            self.inner.borrow_mut().requests.insert(gaia, request);
        }

        // As in C++, the count is the number of requests that the map holds,
        // which is one per account GAIA ID.
        let started = self.inner.borrow().requests.len();
        histograms.record("Sync.DeviceStatistics.RequestsStartedCount", started as i64);
    }
}

/// `GURL::ReplaceComponents` with the path of the sync server URL followed by
/// `/command/`.
fn request_base_url<U: UrlFunctions>(url_functions: &U, sync_server_url: &GURL) -> GURL {
    let mut path = sync_server_url.get_path();
    path.extend_from_slice(b"/command/");
    let mut path_replacement = Replacements::<u8>::new(
        sync_server_url.spec(),
        sync_server_url.parsed_for_possibly_invalid_spec(),
    );
    path_replacement.set_path_str(&path);
    sync_server_url.replace_components(url_functions, &path_replacement)
}

/// `RunCallback`, posted to the task poster. The callback does not run if the
/// tracker is gone when the task runs.
fn post_run_callback(inner: &Rc<RefCell<Inner>>) {
    let callback = inner.borrow_mut().callback.take();
    let Some(callback) = callback else {
        return;
    };
    let weak: Weak<RefCell<Inner>> = Rc::downgrade(inner);
    let task_poster = inner.borrow().task_poster.clone();
    task_poster.post_task(Box::new(move || {
        let Some(_alive) = weak.upgrade() else {
            return;
        };
        callback();
    }));
}

/// `RequestDoneForGaiaId`.
fn request_done_for_gaia_id(inner: &Rc<RefCell<Inner>>, gaia: &GaiaId) {
    let request = {
        let mut state = inner.borrow_mut();
        let request = state.requests.remove(gaia);
        assert!(request.is_some(), "CHECK(request)");
        request
    };
    let Some(request) = request else {
        return;
    };

    let no_request_left = {
        let mut state = inner.borrow_mut();
        if request.get_state() == DeviceStatisticsRequestState::Complete {
            let now = state.clock.now();
            let results = request.get_results();
            let other_devices =
                deduplicate_entities(results, &state.current_device_cache_guids, now, false);
            let other_devices_legacy =
                deduplicate_entities(results, &state.current_device_cache_guids, now, true);
            state
                .other_devices_by_gaia
                .insert(gaia.clone(), Ok(other_devices));
            state
                .other_devices_by_gaia_legacy
                .insert(gaia.clone(), Ok(other_devices_legacy));

            // If this request was for the primary account, figure out whether
            // the user has opted in to history on the current device, and on any
            // device matching the current platform.
            if *gaia == state.primary_account.gaia {
                let local_platform = get_local_platform(state.local_build);
                let mut primary_opt_in = state.primary_account_history_opt_in;
                let mut local_opt_in = state.local_platform_history_opt_in;
                for entity in results {
                    let device_info = entity.specifics().device_info();
                    if is_opted_in_to_history(device_info) {
                        // `current_device_cache_guids` contains all known cache
                        // GUIDs of the current device, including some that may
                        // belong to other accounts. Since `device_info` belongs
                        // to the primary account, and cache GUIDs are unique,
                        // that is fine.
                        if state
                            .current_device_cache_guids
                            .contains(device_info.cache_guid())
                        {
                            primary_opt_in = true;
                        }
                        if platform_from_proto(device_info.os_type()) == local_platform {
                            local_opt_in = true;
                        }
                    }
                }
                state.primary_account_history_opt_in = primary_opt_in;
                state.local_platform_history_opt_in = local_opt_in;
            }
        } else {
            state
                .other_devices_by_gaia
                .insert(gaia.clone(), Err(RequestFailed));
            state
                .other_devices_by_gaia_legacy
                .insert(gaia.clone(), Err(RequestFailed));
        }
        state.requests.is_empty()
    };

    if no_request_left {
        all_requests_done(inner);
    }
    // The request is destroyed after the callbacks, as the local
    // `std::unique_ptr` of the C++ function is.
    drop(request);
}

/// `AllRequestsDone`.
fn all_requests_done(inner: &Rc<RefCell<Inner>>) {
    let callback = {
        let state = inner.borrow();
        assert!(state.requests.is_empty(), "CHECK(requests_.empty())");
        assert!(state.callback.is_some(), "CHECK(callback_)");

        let success = state.get_overall_success();
        state.histograms.record(
            "Sync.DeviceStatistics.RequestsCompletedSuccess",
            success as i64,
        );

        if should_record_outcome_metrics(success) {
            state.record_outcome_metrics_for_all_devices();
        }
        drop(state);
        inner.borrow_mut().callback.take()
    };

    if let Some(callback) = callback {
        callback();
    }
    // NOTE: the tracker may be destroyed now; nothing else is done here.
}

/// A [`TaskPoster`] that keeps the tasks until they are run. It is for tests
/// and for callers that run the queue themselves.
#[derive(Default)]
pub struct TaskQueue {
    tasks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
}

impl TaskQueue {
    /// Runs the tasks, including the ones that they post, until none is left.
    pub fn run_until_idle(&self) {
        loop {
            let task = self.tasks.borrow_mut().pop_front();
            let Some(task) = task else {
                break;
            };
            task();
        }
    }
}

impl TaskPoster for TaskQueue {
    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push_back(task);
    }
}
