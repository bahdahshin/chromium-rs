// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync_device_info/device_info_sync_client.h` and `.cc`: the
//! services that the device info code asks for the local device.

use components_feature_engagement_s1::features::MobilePromoOnDesktopPromoTypeSet;
use components_sync_base_2::data_type::DataTypeSet;
use components_sync_device_info_s1::device_info::{
    BrowserActuatorInfo, GlicExperimentalTriggeringStatusOrInfo, PersonalContextStatusOrInfo,
    PhoneAsASecurityKeyStatusOrInfo, SendTabReceivingType, SharingInfoStatusOrInfo,
};

/// `syncer::DeviceInfoSyncClient`: the interface of the local device for the
/// device info code. Every method is required except
/// [`get_local_browser_actuator_info`](Self::get_local_browser_actuator_info),
/// which by default publishes nothing.
pub trait DeviceInfoSyncClient {
    /// `GetSigninScopedDeviceId()`.
    fn get_signin_scoped_device_id(&self) -> String;

    /// `GetSendTabToSelfReceivingType()`.
    fn get_send_tab_to_self_receiving_type(&self) -> SendTabReceivingType;

    /// `GetLocalSharingInfo()`: the sharing info of this device. `None` clears
    /// a stored value, `NotReady` keeps it.
    fn get_local_sharing_info(&self) -> SharingInfoStatusOrInfo;

    /// `GetFCMRegistrationToken()`: the token, empty if the invalidation
    /// service is not enabled, `None` while the token is being fetched.
    fn get_fcm_registration_token(&self) -> Option<String>;

    /// `GetInterestedDataTypes()`: the enabled data types, `None` while the
    /// invalidation service is not initialized.
    fn get_interested_data_types(&self) -> Option<DataTypeSet>;

    /// `GetPhoneAsASecurityKeyInfo()`.
    fn get_phone_as_a_security_key_info(&self) -> PhoneAsASecurityKeyStatusOrInfo;

    /// `IsUmaEnabledOnCrOSDevice()`: false on a device that is not ChromeOS.
    fn is_uma_enabled_on_cros_device(&self) -> bool;

    /// `GetDesktopToIOSPromoReceivingEnabled()`.
    fn get_desktop_to_ios_promo_receiving_enabled(&self) -> bool;

    /// `GetDesktopToIOSPromoReceivingTypes()`.
    fn get_desktop_to_ios_promo_receiving_types(&self) -> MobilePromoOnDesktopPromoTypeSet;

    /// `GetGlicExperimentalTriggeringInfo()`.
    fn get_glic_experimental_triggering_info(&self) -> GlicExperimentalTriggeringStatusOrInfo;

    /// `GetLocalPersonalContextInfo()`.
    fn get_local_personal_context_info(&self) -> PersonalContextStatusOrInfo;

    /// `GetLocalBrowserActuatorInfo()`: the browser actuation data to publish,
    /// or `None` to publish none. The default is `None`.
    fn get_local_browser_actuator_info(&self) -> Option<BrowserActuatorInfo> {
        None
    }
}
