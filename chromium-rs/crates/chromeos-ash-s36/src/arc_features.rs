// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/arc_features.{h,cc}`: the feature
//! flags and parameters of ARC.
//!
//! A feature whose C++ definition gives no name has the name of its
//! identifier without the leading `k`. Each parameter is read with
//! `FeatureParam::get` from the `FeatureList` that the caller passes.
//!
//! `kGmsCoreLowMemoryKillerProtection` is declared in the header but defined in
//! no file of the source tree that was given, so it is not here.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `arc::kArcExchangeVersionOnMojoHandshake`.
pub static K_ARC_EXCHANGE_VERSION_ON_MOJO_HANDSHAKE: Feature = Feature {
    name: "ArcExchangeVersionOnMojoHandshake",
    enabled_by_default: false,
};

/// `arc::kArcImeHostSideSettings`.
pub static K_ARC_IME_HOST_SIDE_SETTINGS: Feature = Feature {
    name: "ArcImeHostSideSettings",
    enabled_by_default: true,
};

/// `arc::kArcOnDemandV2`.
pub static K_ARC_ON_DEMAND_V2: Feature = Feature {
    name: "ArcOnDemandV2",
    enabled_by_default: true,
};

/// `arc::kArcOnDemandActivateOnAppLaunch`.
pub static K_ARC_ON_DEMAND_ACTIVATE_ON_APP_LAUNCH: FeatureParam<bool> = FeatureParam {
    feature: &K_ARC_ON_DEMAND_V2,
    name: "activate_on_app_launch",
    default: false,
};

/// `arc::kArcOnDemandInactiveInterval`.
pub static K_ARC_ON_DEMAND_INACTIVE_INTERVAL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &K_ARC_ON_DEMAND_V2,
    name: "inactive_interval",
    default: TimeDelta::from_days(7),
};

/// `arc::kArcOnDemandInactiveIntervalFor4GiB`.
pub static K_ARC_ON_DEMAND_INACTIVE_INTERVAL_FOR_4_GIB: FeatureParam<TimeDelta> = FeatureParam {
    feature: &K_ARC_ON_DEMAND_V2,
    name: "inactive_interval_4gib",
    default: TimeDelta::from_days(0),
};

/// `arc::kArcVmGki`.
pub static K_ARC_VM_GKI: Feature = Feature {
    name: "ArcVmGki",
    enabled_by_default: false,
};

/// `arc::kBlockIoScheduler`.
pub static K_BLOCK_IO_SCHEDULER: Feature = Feature {
    name: "ArcBlockIoScheduler",
    enabled_by_default: true,
};

/// `arc::kEnableDataBlockIoScheduler`.
pub static K_ENABLE_DATA_BLOCK_IO_SCHEDULER: FeatureParam<bool> = FeatureParam {
    feature: &K_BLOCK_IO_SCHEDULER,
    name: "data_block_io_scheduler",
    default: true,
};

/// `arc::kDeferArcActivationUntilUserSessionStartUpTaskCompletion`.
pub static K_DEFER_ARC_ACTIVATION_UNTIL_USER_SESSION_START_UP_TASK_COMPLETION: Feature = Feature {
    name: "DeferArcActivationUntilUserSessionStartUpTaskCompletion",
    enabled_by_default: true,
};

/// `arc::kDeferArcActivationHistoryWindow`.
pub static K_DEFER_ARC_ACTIVATION_HISTORY_WINDOW: FeatureParam<i32> = FeatureParam {
    feature: &K_DEFER_ARC_ACTIVATION_UNTIL_USER_SESSION_START_UP_TASK_COMPLETION,
    name: "history_window",
    default: 5,
};

/// `arc::kDeferArcActivationHistoryThreshold`.
pub static K_DEFER_ARC_ACTIVATION_HISTORY_THRESHOLD: FeatureParam<i32> = FeatureParam {
    feature: &K_DEFER_ARC_ACTIVATION_UNTIL_USER_SESSION_START_UP_TASK_COMPLETION,
    name: "history_threshold",
    default: 3,
};

/// `arc::kEnableArcS2Idle`.
pub static K_ENABLE_ARC_S2_IDLE: Feature = Feature {
    name: "ArcS2Idle",
    enabled_by_default: false,
};

/// `arc::kEnableArcVmDataMigration`.
pub static K_ENABLE_ARC_VM_DATA_MIGRATION: Feature = Feature {
    name: "ArcVmDataMigration",
    enabled_by_default: false,
};

/// `arc::kEnableFriendlierErrorDialog`.
pub static K_ENABLE_FRIENDLIER_ERROR_DIALOG: Feature = Feature {
    name: "FriendlierErrorDialog",
    enabled_by_default: true,
};

/// `arc::kEnablePerVmCoreScheduling`.
pub static K_ENABLE_PER_VM_CORE_SCHEDULING: Feature = Feature {
    name: "ArcEnablePerVmCoreScheduling",
    enabled_by_default: true,
};

/// `arc::kEnableVirtioBlkForData`.
pub static K_ENABLE_VIRTIO_BLK_FOR_DATA: Feature = Feature {
    name: "ArcEnableVirtioBlkForData",
    enabled_by_default: false,
};

/// `arc::kEnableVirtioBlkMultipleWorkers`.
pub static K_ENABLE_VIRTIO_BLK_MULTIPLE_WORKERS: Feature = Feature {
    name: "ArcEnableVirtioBlkMultipleWorkers",
    enabled_by_default: false,
};

/// `arc::kExtendIntentAnrTimeout`.
pub static K_EXTEND_INTENT_ANR_TIMEOUT: Feature = Feature {
    name: "ArcExtendIntentAnrTimeout",
    enabled_by_default: true,
};

/// `arc::kExtendServiceAnrTimeout`.
pub static K_EXTEND_SERVICE_ANR_TIMEOUT: Feature = Feature {
    name: "ArcExtendServiceAnrTimeout",
    enabled_by_default: true,
};

/// `arc::kExternalStorageAccess`.
pub static K_EXTERNAL_STORAGE_ACCESS: Feature = Feature {
    name: "ArcExternalStorageAccess",
    enabled_by_default: true,
};

/// `arc::kLvmApplicationContainers`.
pub static K_LVM_APPLICATION_CONTAINERS: Feature = Feature {
    name: "ArcLvmApplicationContainers",
    enabled_by_default: false,
};

/// `arc::kGuestSwap`.
pub static K_GUEST_SWAP: Feature = Feature {
    name: "ArcGuestZram",
    enabled_by_default: false,
};

/// `arc::kGuestSwapSize`.
pub static K_GUEST_SWAP_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &K_GUEST_SWAP,
    name: "size",
    default: 0,
};

/// `arc::kGuestZramSizePercentage`.
pub static K_GUEST_ZRAM_SIZE_PERCENTAGE: FeatureParam<i32> = FeatureParam {
    feature: &K_GUEST_SWAP,
    name: "size_percentage",
    default: 0,
};

/// `arc::kGuestZramSwappiness`.
pub static K_GUEST_ZRAM_SWAPPINESS: FeatureParam<i32> = FeatureParam {
    feature: &K_GUEST_SWAP,
    name: "swappiness",
    default: 0,
};

/// `arc::kGuestReclaimEnabled`.
pub static K_GUEST_RECLAIM_ENABLED: FeatureParam<bool> = FeatureParam {
    feature: &K_GUEST_SWAP,
    name: "guest_reclaim_enabled",
    default: false,
};

/// `arc::kGuestReclaimOnlyAnonymous`.
pub static K_GUEST_RECLAIM_ONLY_ANONYMOUS: FeatureParam<bool> = FeatureParam {
    feature: &K_GUEST_SWAP,
    name: "guest_reclaim_only_anonymous",
    default: false,
};

/// `arc::kVirtualSwapEnabled`.
pub static K_VIRTUAL_SWAP_ENABLED: FeatureParam<bool> = FeatureParam {
    feature: &K_GUEST_SWAP,
    name: "virtual_swap_enabled",
    default: false,
};

/// `arc::kVirtualSwapIntervalMs`.
pub static K_VIRTUAL_SWAP_INTERVAL_MS: FeatureParam<i32> = FeatureParam {
    feature: &K_GUEST_SWAP,
    name: "virtual_swap_interval_ms",
    default: 1000,
};

/// `arc::kArcVmPvclock`.
pub static K_ARC_VM_PVCLOCK: Feature = Feature {
    name: "ArcEnablePvclock",
    enabled_by_default: true,
};

/// `arc::kNativeBridgeToggleFeature`.
pub static K_NATIVE_BRIDGE_TOGGLE_FEATURE: Feature = Feature {
    name: "ArcNativeBridgeExperiment",
    enabled_by_default: false,
};

/// `arc::kOutOfProcessVideoDecoding`.
pub static K_OUT_OF_PROCESS_VIDEO_DECODING: Feature = Feature {
    name: "OutOfProcessVideoDecoding",
    enabled_by_default: false,
};

/// `arc::kPerAppLanguage`.
pub static K_PER_APP_LANGUAGE: Feature = Feature {
    name: "PerAppLanguage",
    enabled_by_default: true,
};

/// `arc::kResizeCompat`.
pub static K_RESIZE_COMPAT: Feature = Feature {
    name: "ArcResizeCompat",
    enabled_by_default: false,
};

/// `arc::kSaveRawFilesOnTracing`.
pub static K_SAVE_RAW_FILES_ON_TRACING: Feature = Feature {
    name: "ArcSaveRawFilesOnTracing",
    enabled_by_default: false,
};

/// `arc::kShutDownArcPostOobeProvisioning`.
pub static K_SHUT_DOWN_ARC_POST_OOBE_PROVISIONING: Feature = Feature {
    name: "ShutDownArcPostOobeProvisioning",
    enabled_by_default: true,
};

/// `arc::kSkipDropCaches`.
pub static K_SKIP_DROP_CACHES: Feature = Feature {
    name: "ArcSkipDropPageCache",
    enabled_by_default: true,
};

/// `arc::kUnthrottleOnActiveAudioV2`.
pub static K_UNTHROTTLE_ON_ACTIVE_AUDIO_V2: Feature = Feature {
    name: "ArcUnthrottleOnActiveAudioV2",
    enabled_by_default: false,
};

/// `arc::kVideoDecoder`.
pub static K_VIDEO_DECODER: Feature = Feature {
    name: "ArcVideoDecoder",
    enabled_by_default: true,
};

/// `arc::kVmMemorySize`.
pub static K_VM_MEMORY_SIZE: Feature = Feature {
    name: "ArcVmMemorySize",
    enabled_by_default: true,
};

/// `arc::kVmMemorySizeShiftMiB`.
pub static K_VM_MEMORY_SIZE_SHIFT_MIB: FeatureParam<i32> = FeatureParam {
    feature: &K_VM_MEMORY_SIZE,
    name: "shift_mib",
    default: -500,
};

/// `arc::kVmMemorySizeMaxMiB`.
pub static K_VM_MEMORY_SIZE_MAX_MIB: FeatureParam<i32> = FeatureParam {
    feature: &K_VM_MEMORY_SIZE,
    name: "max_mib",
    default: i32::MAX,
};

/// `arc::kVmMemorySizePercentage`.
pub static K_VM_MEMORY_SIZE_PERCENTAGE: FeatureParam<i32> = FeatureParam {
    feature: &K_VM_MEMORY_SIZE,
    name: "ram_percentage",
    default: 100,
};

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;

    use super::*;

    #[test]
    fn default_states_match_the_cpp_definitions() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&K_ARC_EXCHANGE_VERSION_ON_MOJO_HANDSHAKE));
        assert!(features.is_enabled(&K_ARC_IME_HOST_SIDE_SETTINGS));
        assert!(features.is_enabled(&K_ARC_ON_DEMAND_V2));
        assert!(features.is_enabled(&K_BLOCK_IO_SCHEDULER));
        assert!(!features.is_enabled(&K_ENABLE_ARC_S2_IDLE));
        assert!(features.is_enabled(&K_VM_MEMORY_SIZE));
        assert!(!features.is_enabled(&K_GUEST_SWAP));
        assert!(!features.is_enabled(&K_NATIVE_BRIDGE_TOGGLE_FEATURE));
    }

    #[test]
    fn feature_names_follow_the_cpp_identifiers() {
        assert_eq!(K_ARC_IME_HOST_SIDE_SETTINGS.name, "ArcImeHostSideSettings");
        assert_eq!(K_BLOCK_IO_SCHEDULER.name, "ArcBlockIoScheduler");
        assert_eq!(K_GUEST_SWAP.name, "ArcGuestZram");
        assert_eq!(K_ARC_VM_PVCLOCK.name, "ArcEnablePvclock");
        assert_eq!(K_SKIP_DROP_CACHES.name, "ArcSkipDropPageCache");
        assert_eq!(K_VIDEO_DECODER.name, "ArcVideoDecoder");
        assert_eq!(
            K_DEFER_ARC_ACTIVATION_UNTIL_USER_SESSION_START_UP_TASK_COMPLETION.name,
            "DeferArcActivationUntilUserSessionStartUpTaskCompletion"
        );
    }

    #[test]
    fn parameters_default_to_the_cpp_values() {
        let features = FeatureList::default();
        assert!(!K_ARC_ON_DEMAND_ACTIVATE_ON_APP_LAUNCH.get(&features));
        assert_eq!(
            K_ARC_ON_DEMAND_INACTIVE_INTERVAL.get(&features),
            TimeDelta::from_days(7)
        );
        assert_eq!(
            K_ARC_ON_DEMAND_INACTIVE_INTERVAL_FOR_4_GIB.get(&features),
            TimeDelta::from_days(0)
        );
        assert!(K_ENABLE_DATA_BLOCK_IO_SCHEDULER.get(&features));
        assert_eq!(K_DEFER_ARC_ACTIVATION_HISTORY_WINDOW.get(&features), 5);
        assert_eq!(K_DEFER_ARC_ACTIVATION_HISTORY_THRESHOLD.get(&features), 3);
        assert_eq!(K_VIRTUAL_SWAP_INTERVAL_MS.get(&features), 1000);
        assert_eq!(K_VM_MEMORY_SIZE_SHIFT_MIB.get(&features), -500);
        assert_eq!(K_VM_MEMORY_SIZE_MAX_MIB.get(&features), i32::MAX);
        assert_eq!(K_VM_MEMORY_SIZE_PERCENTAGE.get(&features), 100);
    }

    #[test]
    fn parameters_are_read_when_their_feature_is_on() {
        let mut features = FeatureList::default();
        features.set_param(&K_VM_MEMORY_SIZE, "max_mib", "4096");
        assert_eq!(K_VM_MEMORY_SIZE_MAX_MIB.get(&features), 4096);
        features.set_param(
            &K_DEFER_ARC_ACTIVATION_UNTIL_USER_SESSION_START_UP_TASK_COMPLETION,
            "history_window",
            "9",
        );
        assert_eq!(K_DEFER_ARC_ACTIVATION_HISTORY_WINDOW.get(&features), 9);
    }
}
