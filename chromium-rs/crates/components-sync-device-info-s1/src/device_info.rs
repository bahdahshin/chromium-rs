// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync_device_info/device_info.h` and `.cc`: what sync knows about
//! one device of the user.

use chromium_base::time::{Time, TimeDelta};
use components_feature_engagement_s1::features::MobilePromoOnDesktopPromoTypeSet;
use components_sync_base_2::data_type::DataTypeSet;
use std::collections::BTreeSet;

/// `syncer::DeviceInfo`. The fields that are `const` in C++ have no setter.
#[derive(Clone, PartialEq)]
pub struct DeviceInfo {
    guid: String,
    client_name: String,
    chrome_version: String,
    sync_user_agent: String,
    device_type: DeviceType,
    os_type: OsType,
    form_factor: FormFactor,
    signin_scoped_device_id: String,
    public_id: String,
    manufacturer_name: String,
    model_name: String,
    server_determined_model_name: Option<String>,
    full_hardware_class: String,
    android_os_build_fingerprint_prefix: Option<String>,
    last_updated_timestamp: Time,
    pulse_interval: TimeDelta,
    send_tab_to_self_receiving_type: SendTabReceivingType,
    sharing_info: Option<SharingInfo>,
    paask_info: Option<PhoneAsASecurityKeyInfo>,
    fcm_registration_token: String,
    interested_data_types: DataTypeSet,
    auto_sign_out_last_signin_timestamp: Option<Time>,
    desktop_to_ios_promo_receiving_enabled: bool,
    desktop_to_ios_promo_receiving_types: MobilePromoOnDesktopPromoTypeSet,
    glic_experimental_triggering_state: GlicExperimentalTriggeringState,
    glic_experimental_triggering_version: Option<i32>,
    glic_experimental_triggering_capabilities: BTreeSet<String>,
    personal_context_info: Option<PersonalContextInfo>,
    browser_actuator_info: Option<BrowserActuatorInfo>,
}

/// `DeviceInfo::DeviceType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceType {
    #[default]
    Unset,
    Windows,
    Mac,
    Linux,
    ChromeOs,
    Other,
    Phone,
    Tablet,
}

/// `DeviceInfo::SendTabReceivingType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SendTabReceivingType {
    #[default]
    ChromeOrUnspecified,
    ChromeAndPushNotification,
}

/// `DeviceInfo::SharingFeature`. The values are the proto enum values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SharingFeature {
    #[default]
    Unknown = 0,
    SmsFetcher = 3,
    RemoteCopy = 4,
    OptimizationGuidePushNotification = 9,
    OneTimeTokenBackendNotification = 10,
    GlicExperimentalTriggering = 11,
    BrowserActuator = 12,
}

/// `DeviceInfo::SharingTargetInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharingTargetInfo {
    pub fcm_token: String,
    pub p256dh: String,
    pub auth_secret: String,
}

/// `DeviceInfo::SharingInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharingInfo {
    pub sender_id_target_info: SharingTargetInfo,
    pub chime_representative_target_id: String,
    pub enabled_features: BTreeSet<SharingFeature>,
}

impl SharingInfo {
    /// The constructor with arguments.
    pub fn new(
        sender_id_target_info: SharingTargetInfo,
        chime_representative_target_id: String,
        enabled_features: BTreeSet<SharingFeature>,
    ) -> Self {
        Self {
            sender_id_target_info,
            chime_representative_target_id,
            enabled_features,
        }
    }
}

/// `DeviceInfo::SharingInfo::StatusOrInfo`: the value that C++ calls
/// `std::variant<NotReady, std::optional<SharingInfo>>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SharingInfoStatusOrInfo {
    /// `NotReady`.
    NotReady,
    /// The info, or none.
    Info(Option<SharingInfo>),
}

/// `DeviceInfo::PhoneAsASecurityKeyInfo`. Scalars that C++ leaves
/// uninitialized are zero here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneAsASecurityKeyInfo {
    pub tunnel_server_domain: u16,
    pub contact_id: Vec<u8>,
    pub secret: [u8; 32],
    pub id: u32,
    pub peer_public_key_x962: [u8; 65],
}

impl PhoneAsASecurityKeyInfo {
    /// `NonRotatingFieldsEqual`: compares the fields that do not change when
    /// the key rotates.
    pub fn non_rotating_fields_equal(&self, other: &PhoneAsASecurityKeyInfo) -> bool {
        self.tunnel_server_domain == other.tunnel_server_domain
            && self.contact_id == other.contact_id
            && self.peer_public_key_x962 == other.peer_public_key_x962
    }
}

/// `DeviceInfo::PhoneAsASecurityKeyInfo::StatusOrInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhoneAsASecurityKeyStatusOrInfo {
    /// `NotReady`.
    NotReady,
    /// `NoSupport`.
    NoSupport,
    /// The info.
    Info(PhoneAsASecurityKeyInfo),
}

impl Default for PhoneAsASecurityKeyInfo {
    fn default() -> Self {
        Self {
            tunnel_server_domain: 0,
            contact_id: Vec::new(),
            secret: [0; 32],
            id: 0,
            peer_public_key_x962: [0; 65],
        }
    }
}

/// `DeviceInfo::PersonalContextInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersonalContextInfo {
    pub serialized_tink_keyset: Vec<u8>,
    pub eligible_for_spii: bool,
}

/// `DeviceInfo::PersonalContextInfo::StatusOrInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PersonalContextStatusOrInfo {
    /// `NotReady`.
    NotReady,
    /// `NotEligible`.
    NotEligible,
    /// The info.
    Info(PersonalContextInfo),
}

/// `DeviceInfo::BrowserActuatorInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrowserActuatorInfo {
    pub colocation_serialized_tink_keyset: Vec<u8>,
}

/// `DeviceInfo::OsType`. The values are the proto enum values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum OsType {
    #[default]
    Unknown = 0,
    Windows = 1,
    Mac = 2,
    Linux = 3,
    ChromeOsAsh = 4,
    Android = 5,
    Ios = 6,
    ChromeOsLacros = 7,
    Fuchsia = 8,
}

/// `DeviceInfo::FormFactor`. The values are the proto enum values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum FormFactor {
    #[default]
    Unknown = 0,
    Desktop = 1,
    Phone = 2,
    Tablet = 3,
    Automotive = 4,
    Wearable = 5,
    Tv = 6,
}

/// `DeviceInfo::GlicExperimentalTriggeringState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(i32)]
pub enum GlicExperimentalTriggeringState {
    #[default]
    Unavailable = 0,
    NeedsOptIn = 1,
    Ready = 2,
}

impl GlicExperimentalTriggeringState {
    /// `kMaxValue`.
    pub const MAX_VALUE: GlicExperimentalTriggeringState = GlicExperimentalTriggeringState::Ready;
}

/// `DeviceInfo::GlicExperimentalTriggeringInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlicExperimentalTriggeringInfo {
    pub state: GlicExperimentalTriggeringState,
    pub version: Option<i32>,
    pub capabilities: BTreeSet<String>,
}

impl GlicExperimentalTriggeringInfo {
    /// The constructor with arguments.
    pub fn new(
        state: GlicExperimentalTriggeringState,
        version: Option<i32>,
        capabilities: BTreeSet<String>,
    ) -> Self {
        Self {
            state,
            version,
            capabilities,
        }
    }
}

/// `DeviceInfo::GlicExperimentalTriggeringInfo::StatusOrInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlicExperimentalTriggeringStatusOrInfo {
    /// `NotReady`.
    NotReady,
    /// The info.
    Info(GlicExperimentalTriggeringInfo),
}

impl DeviceInfo {
    /// The constructor. Arguments are in the order of the C++ constructor.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        guid: &str,
        client_name: &str,
        chrome_version: &str,
        sync_user_agent: &str,
        device_type: DeviceType,
        os_type: OsType,
        form_factor: FormFactor,
        signin_scoped_device_id: &str,
        manufacturer_name: &str,
        model_name: &str,
        server_determined_model_name: Option<String>,
        full_hardware_class: &str,
        last_updated_timestamp: Time,
        pulse_interval: TimeDelta,
        send_tab_to_self_receiving_type: SendTabReceivingType,
        sharing_info: Option<&SharingInfo>,
        paask_info: Option<&PhoneAsASecurityKeyInfo>,
        fcm_registration_token: &str,
        interested_data_types: DataTypeSet,
        auto_sign_out_last_signin_timestamp: Option<Time>,
        desktop_to_ios_promo_receiving_enabled: bool,
        desktop_to_ios_promo_receiving_types: &MobilePromoOnDesktopPromoTypeSet,
        glic_experimental_triggering_state: GlicExperimentalTriggeringState,
        glic_experimental_triggering_version: Option<i32>,
        glic_experimental_triggering_capabilities: BTreeSet<String>,
        android_os_build_fingerprint_prefix: Option<String>,
        personal_context_info: Option<PersonalContextInfo>,
        browser_actuator_info: Option<BrowserActuatorInfo>,
    ) -> Self {
        Self {
            guid: guid.to_owned(),
            client_name: client_name.to_owned(),
            chrome_version: chrome_version.to_owned(),
            sync_user_agent: sync_user_agent.to_owned(),
            device_type,
            os_type,
            form_factor,
            signin_scoped_device_id: signin_scoped_device_id.to_owned(),
            public_id: String::new(),
            manufacturer_name: manufacturer_name.to_owned(),
            model_name: model_name.to_owned(),
            server_determined_model_name,
            full_hardware_class: full_hardware_class.to_owned(),
            android_os_build_fingerprint_prefix,
            last_updated_timestamp,
            pulse_interval,
            send_tab_to_self_receiving_type,
            sharing_info: sharing_info.cloned(),
            paask_info: paask_info.cloned(),
            fcm_registration_token: fcm_registration_token.to_owned(),
            interested_data_types,
            auto_sign_out_last_signin_timestamp,
            desktop_to_ios_promo_receiving_enabled,
            desktop_to_ios_promo_receiving_types: desktop_to_ios_promo_receiving_types.clone(),
            glic_experimental_triggering_state,
            glic_experimental_triggering_version,
            glic_experimental_triggering_capabilities,
            personal_context_info,
            browser_actuator_info,
        }
    }

    /// `DeepCopyForTesting`.
    pub fn deep_copy_for_testing(&self) -> Box<DeviceInfo> {
        Box::new(self.clone())
    }

    pub fn guid(&self) -> &str {
        &self.guid
    }

    pub fn client_name(&self) -> &str {
        &self.client_name
    }

    pub fn chrome_version(&self) -> &str {
        &self.chrome_version
    }

    pub fn sync_user_agent(&self) -> &str {
        &self.sync_user_agent
    }

    pub fn public_id(&self) -> &str {
        &self.public_id
    }

    pub fn device_type(&self) -> DeviceType {
        self.device_type
    }

    pub fn os_type(&self) -> OsType {
        self.os_type
    }

    pub fn form_factor(&self) -> FormFactor {
        self.form_factor
    }

    pub fn signin_scoped_device_id(&self) -> &str {
        &self.signin_scoped_device_id
    }

    pub fn manufacturer_name(&self) -> &str {
        &self.manufacturer_name
    }

    pub fn model_name(&self) -> &str {
        &self.model_name
    }

    pub fn full_hardware_class(&self) -> &str {
        &self.full_hardware_class
    }

    pub fn android_os_build_fingerprint_prefix(&self) -> Option<&str> {
        self.android_os_build_fingerprint_prefix.as_deref()
    }

    pub fn last_updated_timestamp(&self) -> Time {
        self.last_updated_timestamp
    }

    pub fn pulse_interval(&self) -> TimeDelta {
        self.pulse_interval
    }

    pub fn send_tab_to_self_receiving_type(&self) -> SendTabReceivingType {
        self.send_tab_to_self_receiving_type
    }

    pub fn desktop_to_ios_promo_receiving_enabled(&self) -> bool {
        self.desktop_to_ios_promo_receiving_enabled
    }

    pub fn desktop_to_ios_promo_receiving_types(&self) -> &MobilePromoOnDesktopPromoTypeSet {
        &self.desktop_to_ios_promo_receiving_types
    }

    pub fn glic_experimental_triggering_state(&self) -> GlicExperimentalTriggeringState {
        self.glic_experimental_triggering_state
    }

    pub fn glic_experimental_triggering_version(&self) -> Option<i32> {
        self.glic_experimental_triggering_version
    }

    pub fn glic_experimental_triggering_capabilities(&self) -> &BTreeSet<String> {
        &self.glic_experimental_triggering_capabilities
    }

    pub fn server_determined_model_name(&self) -> Option<&str> {
        self.server_determined_model_name.as_deref()
    }

    pub fn sharing_info(&self) -> Option<&SharingInfo> {
        self.sharing_info.as_ref()
    }

    pub fn paask_info(&self) -> Option<&PhoneAsASecurityKeyInfo> {
        self.paask_info.as_ref()
    }

    pub fn personal_context_info(&self) -> Option<&PersonalContextInfo> {
        self.personal_context_info.as_ref()
    }

    pub fn browser_actuator_info(&self) -> Option<&BrowserActuatorInfo> {
        self.browser_actuator_info.as_ref()
    }

    pub fn fcm_registration_token(&self) -> &str {
        &self.fcm_registration_token
    }

    pub fn interested_data_types(&self) -> DataTypeSet {
        self.interested_data_types
    }

    pub fn auto_sign_out_last_signin_timestamp(&self) -> Option<Time> {
        self.auto_sign_out_last_signin_timestamp
    }

    pub fn set_public_id(&mut self, id: &str) {
        self.public_id = id.to_owned();
    }

    pub fn set_full_hardware_class(&mut self, full_hardware_class: &str) {
        self.full_hardware_class = full_hardware_class.to_owned();
    }

    pub fn set_send_tab_to_self_receiving_type(&mut self, new_value: SendTabReceivingType) {
        self.send_tab_to_self_receiving_type = new_value;
    }

    pub fn set_sharing_info(&mut self, sharing_info: Option<&SharingInfo>) {
        self.sharing_info = sharing_info.cloned();
    }

    pub fn set_paask_info(&mut self, paask_info: Option<PhoneAsASecurityKeyInfo>) {
        self.paask_info = paask_info;
    }

    pub fn set_personal_context_info(
        &mut self,
        personal_context_info: Option<PersonalContextInfo>,
    ) {
        self.personal_context_info = personal_context_info;
    }

    pub fn set_browser_actuator_info(
        &mut self,
        browser_actuator_info: Option<BrowserActuatorInfo>,
    ) {
        self.browser_actuator_info = browser_actuator_info;
    }

    pub fn set_client_name(&mut self, client_name: &str) {
        self.client_name = client_name.to_owned();
    }

    pub fn set_fcm_registration_token(&mut self, fcm_token: &str) {
        self.fcm_registration_token = fcm_token.to_owned();
    }

    pub fn set_interested_data_types(&mut self, data_types: DataTypeSet) {
        self.interested_data_types = data_types;
    }

    pub fn set_auto_sign_out_last_signin_timestamp(&mut self, time: Option<Time>) {
        self.auto_sign_out_last_signin_timestamp = time;
    }

    pub fn set_desktop_to_ios_promo_receiving_enabled(&mut self, new_value: bool) {
        self.desktop_to_ios_promo_receiving_enabled = new_value;
    }

    pub fn set_desktop_to_ios_promo_receiving_types(
        &mut self,
        new_types: &MobilePromoOnDesktopPromoTypeSet,
    ) {
        self.desktop_to_ios_promo_receiving_types = new_types.clone();
    }

    pub fn set_glic_experimental_triggering_state(
        &mut self,
        state: GlicExperimentalTriggeringState,
    ) {
        self.glic_experimental_triggering_state = state;
    }

    pub fn set_glic_experimental_triggering_version(&mut self, version: Option<i32>) {
        self.glic_experimental_triggering_version = version;
    }

    pub fn set_glic_experimental_triggering_capabilities(
        &mut self,
        capabilities: BTreeSet<String>,
    ) {
        self.glic_experimental_triggering_capabilities = capabilities;
    }
}
