// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sharing_message/sharing_utils.{h,cc}`.
//!
//! The functions take the sync state through [`SharingSyncStatus`], which is
//! the part of `syncer::SyncService` that they use. Every `SyncService` is a
//! `SharingSyncStatus`. A null `SyncService*` is `None`.

use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_device_info_s1::device_info::{DeviceInfo, OsType};
use components_sync_s6::service::sync_service::{SyncService, TransportState};
use components_webapps_s1::sharing_constants::SharingDevicePlatform;

/// The part of `syncer::SyncService` that the sharing functions use.
pub trait SharingSyncStatus {
    /// `SyncService::GetTransportState()`.
    fn transport_state(&self) -> TransportState;
    /// `SyncService::GetActiveDataTypes()`.
    fn active_data_types(&self) -> DataTypeSet;
}

impl<T: SyncService + ?Sized> SharingSyncStatus for T {
    fn transport_state(&self) -> TransportState {
        self.get_transport_state()
    }

    fn active_data_types(&self) -> DataTypeSet {
        self.get_active_data_types()
    }
}

/// `components_sharing_message::FCMChannelConfiguration`: the sender ID channel
/// of a device. The C++ proto has these three fields. They are kept here as a
/// plain struct, because the generated proto in `chromium-proto` has other
/// fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FcmChannelConfiguration {
    pub sender_id_fcm_token: String,
    pub sender_id_p256dh: String,
    pub sender_id_auth_secret: String,
}

/// `CanListDevices`: the device info is synced.
fn can_list_devices(sync_service: &dyn SharingSyncStatus) -> bool {
    sync_service.active_data_types().has(DataType::DeviceInfo)
}

/// `CanSendViaSenderID`: the sharing messages are synced.
pub fn can_send_via_sender_id(sync_service: &dyn SharingSyncStatus) -> bool {
    sync_service
        .active_data_types()
        .has(DataType::SharingMessage)
}

/// `IsSyncEnabledForSharing`: true if the sync service is active, and syncs the
/// device info and the sharing messages.
pub fn is_sync_enabled_for_sharing(sync_service: Option<&dyn SharingSyncStatus>) -> bool {
    let Some(sync_service) = sync_service else {
        return false;
    };
    if !matches!(sync_service.transport_state(), TransportState::Active) {
        return false;
    }
    if !can_list_devices(sync_service) {
        return false;
    }
    if !can_send_via_sender_id(sync_service) {
        return false;
    }
    true
}

/// `IsSyncDisabledForSharing`: true if the sync service is disabled or paused,
/// or is active but does not sync the device info or the sharing messages. A
/// null or a transient state is not disabled.
pub fn is_sync_disabled_for_sharing(sync_service: Option<&dyn SharingSyncStatus>) -> bool {
    // Sync service is not initialized, we can't be sure it's disabled.
    let Some(sync_service) = sync_service else {
        return false;
    };
    match sync_service.transport_state() {
        TransportState::Disabled | TransportState::Paused => return true,
        // Ignore transient states.
        TransportState::Active => {}
        _ => return false,
    }
    if !can_list_devices(sync_service) {
        return true;
    }
    if !can_send_via_sender_id(sync_service) {
        return true;
    }
    false
}

/// `GetFCMChannel`: the FCM channel of the sender ID of `device_info`, or `None`
/// if the device does not share its sharing info.
pub fn get_fcm_channel(device_info: &DeviceInfo) -> Option<FcmChannelConfiguration> {
    let sharing_info = device_info.sharing_info()?;
    let target = &sharing_info.sender_id_target_info;
    Some(FcmChannelConfiguration {
        sender_id_fcm_token: target.fcm_token.clone(),
        sender_id_p256dh: target.p256dh.clone(),
        sender_id_auth_secret: target.auth_secret.clone(),
    })
}

/// `GetDevicePlatform`: the platform of the device. The form factor is not used.
pub fn get_device_platform(device_info: &DeviceInfo) -> SharingDevicePlatform {
    match device_info.os_type() {
        OsType::ChromeOsLacros | OsType::ChromeOsAsh => SharingDevicePlatform::ChromeOs,
        OsType::Linux => SharingDevicePlatform::Linux,
        OsType::Mac => SharingDevicePlatform::Mac,
        OsType::Windows => SharingDevicePlatform::Windows,
        OsType::Android => SharingDevicePlatform::Android,
        OsType::Ios => SharingDevicePlatform::Ios,
        OsType::Unknown | OsType::Fuchsia => SharingDevicePlatform::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chromium_base::time::{Time, TimeDelta};
    use components_sync_device_info_s1::device_info::{
        DeviceInfo, DeviceType, FormFactor, SendTabReceivingType, SharingInfo, SharingTargetInfo,
    };

    use super::*;

    const DEVICE_GUID: &str = "test_guid";
    const DEVICE_NAME: &str = "test_name";
    const SENDER_ID_FCM_TOKEN: &str = "test_sender_id_fcm_token";
    const SENDER_ID_P256DH: &str = "test_sender_id_p256_dh";
    const SENDER_ID_AUTH_SECRET: &str = "test_sender_id_auth_secret";

    /// A fake of the sync service: the transport state and the active types.
    struct FakeSyncService {
        transport_state: TransportState,
        active_data_types: DataTypeSet,
    }

    impl FakeSyncService {
        /// The sync service with every sharing type active.
        fn new() -> Self {
            let mut active_data_types = DataTypeSet::new();
            active_data_types.put(DataType::DeviceInfo);
            active_data_types.put(DataType::SharingMessage);
            Self {
                transport_state: TransportState::Active,
                active_data_types,
            }
        }

        fn with_types(mut self, types: &[DataType]) -> Self {
            self.active_data_types = DataTypeSet::new();
            for data_type in types {
                self.active_data_types.put(*data_type);
            }
            self
        }

        fn with_transport_state(mut self, transport_state: TransportState) -> Self {
            self.transport_state = transport_state;
            self
        }
    }

    impl SharingSyncStatus for FakeSyncService {
        fn transport_state(&self) -> TransportState {
            self.transport_state
        }

        fn active_data_types(&self) -> DataTypeSet {
            self.active_data_types
        }
    }

    /// `syncer::TestDeviceInfoBuilder`: a device with the given OS and sharing
    /// info.
    fn device_info(os_type: OsType, sharing_info: Option<&SharingInfo>) -> DeviceInfo {
        device_info_with_form_factor(os_type, FormFactor::Unknown, sharing_info)
    }

    /// `syncer::TestDeviceInfoBuilder` with the form factor too.
    fn device_info_with_form_factor(
        os_type: OsType,
        form_factor: FormFactor,
        sharing_info: Option<&SharingInfo>,
    ) -> DeviceInfo {
        DeviceInfo::new(
            DEVICE_GUID,
            DEVICE_NAME,
            "",
            "",
            DeviceType::Unset,
            os_type,
            form_factor,
            "",
            "",
            "",
            None,
            "",
            Time::UNIX_EPOCH,
            TimeDelta::default(),
            SendTabReceivingType::default(),
            sharing_info,
            None,
            "",
            DataTypeSet::new(),
            None,
            false,
            &BTreeSet::new(),
            Default::default(),
            None,
            BTreeSet::new(),
            None,
            None,
            None,
        )
    }

    #[test]
    fn sync_enabled_fully_synced() {
        // PREFERENCES is actively synced.
        let sync = FakeSyncService::new().with_types(&[
            DataType::Preferences,
            DataType::DeviceInfo,
            DataType::SharingMessage,
        ]);
        assert!(is_sync_enabled_for_sharing(Some(&sync)));
        assert!(!is_sync_disabled_for_sharing(Some(&sync)));
    }

    #[test]
    fn sync_disabled_fully_synced_missing_data_types() {
        // Missing PREFERENCES and SHARING_MESSAGE.
        let sync = FakeSyncService::new().with_types(&[DataType::Preferences]);
        assert!(!is_sync_enabled_for_sharing(Some(&sync)));
        assert!(is_sync_disabled_for_sharing(Some(&sync)));
    }

    #[test]
    fn sync_enabled_signin_only() {
        // SHARING_MESSAGE is actively synced.
        let sync = FakeSyncService::new();
        assert!(is_sync_enabled_for_sharing(Some(&sync)));
        assert!(!is_sync_disabled_for_sharing(Some(&sync)));
    }

    #[test]
    fn sync_disabled_signin_only_missing_data_types() {
        // Missing SHARING_MESSAGE.
        let sync = FakeSyncService::new().with_types(&[]);
        assert!(!is_sync_enabled_for_sharing(Some(&sync)));
        assert!(is_sync_disabled_for_sharing(Some(&sync)));
    }

    #[test]
    fn sync_disabled_disabled() {
        let sync = FakeSyncService::new()
            .with_types(&[DataType::Preferences])
            .with_transport_state(TransportState::Disabled);
        assert!(!is_sync_enabled_for_sharing(Some(&sync)));
        assert!(is_sync_disabled_for_sharing(Some(&sync)));
    }

    #[test]
    fn sync_disabled_configuring() {
        let sync = FakeSyncService::new()
            .with_types(&[DataType::Preferences])
            .with_transport_state(TransportState::Configuring);
        assert!(!is_sync_enabled_for_sharing(Some(&sync)));
        assert!(!is_sync_disabled_for_sharing(Some(&sync)));
    }

    #[test]
    fn sync_service_not_initialized() {
        assert!(!is_sync_enabled_for_sharing(None));
        assert!(!is_sync_disabled_for_sharing(None));
    }

    #[test]
    fn get_fcm_channel_cases() {
        let sharing_info = SharingInfo::new(
            SharingTargetInfo {
                fcm_token: SENDER_ID_FCM_TOKEN.to_string(),
                p256dh: SENDER_ID_P256DH.to_string(),
                auth_secret: SENDER_ID_AUTH_SECRET.to_string(),
            },
            String::new(),
            BTreeSet::new(),
        );
        let device = device_info(OsType::Linux, Some(&sharing_info));
        let fcm_channel = get_fcm_channel(&device);
        assert_eq!(
            fcm_channel,
            Some(FcmChannelConfiguration {
                sender_id_fcm_token: SENDER_ID_FCM_TOKEN.to_string(),
                sender_id_p256dh: SENDER_ID_P256DH.to_string(),
                sender_id_auth_secret: SENDER_ID_AUTH_SECRET.to_string(),
            })
        );
        assert_eq!(get_fcm_channel(&device_info(OsType::Linux, None)), None);
    }

    #[test]
    fn get_device_platform_cases() {
        let cases = [
            (OsType::ChromeOsAsh, SharingDevicePlatform::ChromeOs),
            (OsType::ChromeOsLacros, SharingDevicePlatform::ChromeOs),
            (OsType::Linux, SharingDevicePlatform::Linux),
            (OsType::Mac, SharingDevicePlatform::Mac),
            (OsType::Windows, SharingDevicePlatform::Windows),
            (OsType::Ios, SharingDevicePlatform::Ios),
            (OsType::Android, SharingDevicePlatform::Android),
            (OsType::Unknown, SharingDevicePlatform::Unknown),
            (OsType::Fuchsia, SharingDevicePlatform::Unknown),
        ];
        for (os_type, platform) in cases {
            assert_eq!(get_device_platform(&device_info(os_type, None)), platform);
        }
        // The form factor does not change the platform.
        assert_eq!(
            get_device_platform(&device_info_with_form_factor(
                OsType::Ios,
                FormFactor::Tablet,
                None
            )),
            SharingDevicePlatform::Ios
        );
        assert_eq!(
            get_device_platform(&device_info_with_form_factor(
                OsType::Android,
                FormFactor::Tablet,
                None
            )),
            SharingDevicePlatform::Android
        );
    }
}
