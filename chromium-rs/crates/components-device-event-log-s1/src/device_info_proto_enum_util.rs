// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync_device_info/device_info_proto_enum_util.{h,cc}`:
//! conversions between the `DeviceInfo` enums and the sync protocol enums.
//!
//! A proto enum value that is not one of the named values gives a fixed
//! value, which the doc comment of each function names.

use chromium_proto::components::sync::protocol::device_info_specifics::SharingSpecificFields_EnabledFeatures;
use chromium_proto::components::sync::protocol::sync_enums::{
    SyncEnums_DeviceFormFactor, SyncEnums_DeviceType, SyncEnums_GlicExperimentalTriggeringState,
    SyncEnums_OsType, SyncEnums_SendTabReceivingType,
};
use components_sync_device_info_s1::device_info::{
    DeviceType, FormFactor, GlicExperimentalTriggeringState, OsType, SendTabReceivingType,
    SharingFeature,
};

/// `DeriveOsFromDeviceType`. A phone or tablet made by "Apple Inc." is iOS,
/// and any other phone or tablet is Android.
pub fn derive_os_from_device_type(
    device_type: SyncEnums_DeviceType,
    manufacturer_name: &str,
) -> OsType {
    match device_type {
        SyncEnums_DeviceType::TYPE_CROS => OsType::ChromeOsAsh,
        SyncEnums_DeviceType::TYPE_LINUX => OsType::Linux,
        SyncEnums_DeviceType::TYPE_MAC => OsType::Mac,
        SyncEnums_DeviceType::TYPE_WIN => OsType::Windows,
        SyncEnums_DeviceType::TYPE_PHONE | SyncEnums_DeviceType::TYPE_TABLET => {
            if manufacturer_name == "Apple Inc." {
                OsType::Ios
            } else {
                OsType::Android
            }
        }
        _ => OsType::Unknown,
    }
}

/// `DeriveFormFactorFromDeviceType`.
pub fn derive_form_factor_from_device_type(device_type: SyncEnums_DeviceType) -> FormFactor {
    match device_type {
        SyncEnums_DeviceType::TYPE_CROS
        | SyncEnums_DeviceType::TYPE_LINUX
        | SyncEnums_DeviceType::TYPE_MAC
        | SyncEnums_DeviceType::TYPE_WIN => FormFactor::Desktop,
        SyncEnums_DeviceType::TYPE_PHONE => FormFactor::Phone,
        SyncEnums_DeviceType::TYPE_TABLET => FormFactor::Tablet,
        _ => FormFactor::Unknown,
    }
}

/// `ToDeviceInfoFormFactor`.
pub fn to_device_info_form_factor(form_factor: SyncEnums_DeviceFormFactor) -> FormFactor {
    match form_factor {
        SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_UNSPECIFIED => FormFactor::Unknown,
        SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_DESKTOP => FormFactor::Desktop,
        SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE => FormFactor::Phone,
        SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TABLET => FormFactor::Tablet,
        SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_AUTOMOTIVE => FormFactor::Automotive,
        SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_WEARABLE => FormFactor::Wearable,
        SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TV => FormFactor::Tv,
        _ => FormFactor::Unknown,
    }
}

/// `ToDeviceFormFactorProto`.
pub fn to_device_form_factor_proto(form_factor: FormFactor) -> SyncEnums_DeviceFormFactor {
    match form_factor {
        FormFactor::Unknown => SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_UNSPECIFIED,
        FormFactor::Desktop => SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_DESKTOP,
        FormFactor::Phone => SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE,
        FormFactor::Tablet => SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TABLET,
        FormFactor::Automotive => SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_AUTOMOTIVE,
        FormFactor::Wearable => SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_WEARABLE,
        FormFactor::Tv => SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TV,
    }
}

/// `ToDeviceInfoOsType`.
pub fn to_device_info_os_type(os_type: SyncEnums_OsType) -> OsType {
    match os_type {
        SyncEnums_OsType::OS_TYPE_UNSPECIFIED => OsType::Unknown,
        SyncEnums_OsType::OS_TYPE_WINDOWS => OsType::Windows,
        SyncEnums_OsType::OS_TYPE_MAC => OsType::Mac,
        SyncEnums_OsType::OS_TYPE_LINUX => OsType::Linux,
        SyncEnums_OsType::OS_TYPE_CHROME_OS_ASH => OsType::ChromeOsAsh,
        SyncEnums_OsType::OS_TYPE_ANDROID => OsType::Android,
        SyncEnums_OsType::OS_TYPE_IOS => OsType::Ios,
        SyncEnums_OsType::OS_TYPE_CHROME_OS_LACROS => OsType::ChromeOsLacros,
        SyncEnums_OsType::OS_TYPE_FUCHSIA => OsType::Fuchsia,
        _ => OsType::Unknown,
    }
}

/// `ToOsTypeProto`.
pub fn to_os_type_proto(os_type: OsType) -> SyncEnums_OsType {
    match os_type {
        OsType::Unknown => SyncEnums_OsType::OS_TYPE_UNSPECIFIED,
        OsType::Windows => SyncEnums_OsType::OS_TYPE_WINDOWS,
        OsType::Mac => SyncEnums_OsType::OS_TYPE_MAC,
        OsType::Linux => SyncEnums_OsType::OS_TYPE_LINUX,
        OsType::ChromeOsAsh => SyncEnums_OsType::OS_TYPE_CHROME_OS_ASH,
        OsType::Android => SyncEnums_OsType::OS_TYPE_ANDROID,
        OsType::Ios => SyncEnums_OsType::OS_TYPE_IOS,
        OsType::ChromeOsLacros => SyncEnums_OsType::OS_TYPE_CHROME_OS_LACROS,
        OsType::Fuchsia => SyncEnums_OsType::OS_TYPE_FUCHSIA,
    }
}

/// `ToDeviceInfoDeviceType`. A value outside the enum gives
/// `DeviceType::Unset`.
pub fn to_device_info_device_type(device_type: SyncEnums_DeviceType) -> DeviceType {
    match device_type {
        SyncEnums_DeviceType::TYPE_UNSET => DeviceType::Unset,
        SyncEnums_DeviceType::TYPE_WIN => DeviceType::Windows,
        SyncEnums_DeviceType::TYPE_MAC => DeviceType::Mac,
        SyncEnums_DeviceType::TYPE_LINUX => DeviceType::Linux,
        SyncEnums_DeviceType::TYPE_CROS => DeviceType::ChromeOs,
        SyncEnums_DeviceType::TYPE_OTHER => DeviceType::Other,
        SyncEnums_DeviceType::TYPE_PHONE => DeviceType::Phone,
        SyncEnums_DeviceType::TYPE_TABLET => DeviceType::Tablet,
        _ => DeviceType::Unset,
    }
}

/// `ToDeviceTypeProto`.
pub fn to_device_type_proto(device_type: DeviceType) -> SyncEnums_DeviceType {
    match device_type {
        DeviceType::Unset => SyncEnums_DeviceType::TYPE_UNSET,
        DeviceType::Windows => SyncEnums_DeviceType::TYPE_WIN,
        DeviceType::Mac => SyncEnums_DeviceType::TYPE_MAC,
        DeviceType::Linux => SyncEnums_DeviceType::TYPE_LINUX,
        DeviceType::ChromeOs => SyncEnums_DeviceType::TYPE_CROS,
        DeviceType::Other => SyncEnums_DeviceType::TYPE_OTHER,
        DeviceType::Phone => SyncEnums_DeviceType::TYPE_PHONE,
        DeviceType::Tablet => SyncEnums_DeviceType::TYPE_TABLET,
    }
}

/// `ToDeviceInfoSendTabReceivingType`. A value outside the enum gives
/// `SendTabReceivingType::ChromeOrUnspecified`.
pub fn to_device_info_send_tab_receiving_type(
    r#type: SyncEnums_SendTabReceivingType,
) -> SendTabReceivingType {
    match r#type {
        SyncEnums_SendTabReceivingType::SEND_TAB_RECEIVING_TYPE_CHROME_OR_UNSPECIFIED => {
            SendTabReceivingType::ChromeOrUnspecified
        }
        SyncEnums_SendTabReceivingType::SEND_TAB_RECEIVING_TYPE_CHROME_AND_PUSH_NOTIFICATION => {
            SendTabReceivingType::ChromeAndPushNotification
        }
        _ => SendTabReceivingType::ChromeOrUnspecified,
    }
}

/// `ToSendTabReceivingTypeProto`.
pub fn to_send_tab_receiving_type_proto(
    r#type: SendTabReceivingType,
) -> SyncEnums_SendTabReceivingType {
    match r#type {
        SendTabReceivingType::ChromeOrUnspecified => {
            SyncEnums_SendTabReceivingType::SEND_TAB_RECEIVING_TYPE_CHROME_OR_UNSPECIFIED
        }
        SendTabReceivingType::ChromeAndPushNotification => {
            SyncEnums_SendTabReceivingType::SEND_TAB_RECEIVING_TYPE_CHROME_AND_PUSH_NOTIFICATION
        }
    }
}

/// `ToDeviceInfoGlicExperimentalTriggeringState`. A value outside the enum
/// gives `GlicExperimentalTriggeringState::Unavailable`.
pub fn to_device_info_glic_experimental_triggering_state(
    state: SyncEnums_GlicExperimentalTriggeringState,
) -> GlicExperimentalTriggeringState {
    match state {
        SyncEnums_GlicExperimentalTriggeringState::UNAVAILABLE => {
            GlicExperimentalTriggeringState::Unavailable
        }
        SyncEnums_GlicExperimentalTriggeringState::NEEDS_OPT_IN => {
            GlicExperimentalTriggeringState::NeedsOptIn
        }
        SyncEnums_GlicExperimentalTriggeringState::READY => GlicExperimentalTriggeringState::Ready,
        _ => GlicExperimentalTriggeringState::Unavailable,
    }
}

/// `ToGlicExperimentalTriggeringStateProto`.
pub fn to_glic_experimental_triggering_state_proto(
    state: GlicExperimentalTriggeringState,
) -> SyncEnums_GlicExperimentalTriggeringState {
    match state {
        GlicExperimentalTriggeringState::Unavailable => {
            SyncEnums_GlicExperimentalTriggeringState::UNAVAILABLE
        }
        GlicExperimentalTriggeringState::NeedsOptIn => {
            SyncEnums_GlicExperimentalTriggeringState::NEEDS_OPT_IN
        }
        GlicExperimentalTriggeringState::Ready => SyncEnums_GlicExperimentalTriggeringState::READY,
    }
}

/// `ToDeviceInfoSharingFeature`. Any other value gives `SharingFeature::Unknown`.
pub fn to_device_info_sharing_feature(
    feature: SharingSpecificFields_EnabledFeatures,
) -> SharingFeature {
    match feature {
        SharingSpecificFields_EnabledFeatures::UNKNOWN => SharingFeature::Unknown,
        SharingSpecificFields_EnabledFeatures::SMS_FETCHER => SharingFeature::SmsFetcher,
        SharingSpecificFields_EnabledFeatures::REMOTE_COPY => SharingFeature::RemoteCopy,
        SharingSpecificFields_EnabledFeatures::OPTIMIZATION_GUIDE_PUSH_NOTIFICATION => {
            SharingFeature::OptimizationGuidePushNotification
        }
        SharingSpecificFields_EnabledFeatures::ONE_TIME_TOKEN_BACKEND_NOTIFICATION => {
            SharingFeature::OneTimeTokenBackendNotification
        }
        SharingSpecificFields_EnabledFeatures::GLIC_EXPERIMENTAL_TRIGGERING => {
            SharingFeature::GlicExperimentalTriggering
        }
        SharingSpecificFields_EnabledFeatures::BROWSER_ACTUATOR => SharingFeature::BrowserActuator,
        _ => SharingFeature::Unknown,
    }
}

/// `ToSharingFeatureProto`.
pub fn to_sharing_feature_proto(feature: SharingFeature) -> SharingSpecificFields_EnabledFeatures {
    match feature {
        SharingFeature::Unknown => SharingSpecificFields_EnabledFeatures::UNKNOWN,
        SharingFeature::SmsFetcher => SharingSpecificFields_EnabledFeatures::SMS_FETCHER,
        SharingFeature::RemoteCopy => SharingSpecificFields_EnabledFeatures::REMOTE_COPY,
        SharingFeature::OptimizationGuidePushNotification => {
            SharingSpecificFields_EnabledFeatures::OPTIMIZATION_GUIDE_PUSH_NOTIFICATION
        }
        SharingFeature::OneTimeTokenBackendNotification => {
            SharingSpecificFields_EnabledFeatures::ONE_TIME_TOKEN_BACKEND_NOTIFICATION
        }
        SharingFeature::GlicExperimentalTriggering => {
            SharingSpecificFields_EnabledFeatures::GLIC_EXPERIMENTAL_TRIGGERING
        }
        SharingFeature::BrowserActuator => SharingSpecificFields_EnabledFeatures::BROWSER_ACTUATOR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_derive_os_from_device_type() {
        assert_eq!(
            OsType::ChromeOsAsh,
            derive_os_from_device_type(SyncEnums_DeviceType::TYPE_CROS, "")
        );
        assert_eq!(
            OsType::Linux,
            derive_os_from_device_type(SyncEnums_DeviceType::TYPE_LINUX, "")
        );
        assert_eq!(
            OsType::Mac,
            derive_os_from_device_type(SyncEnums_DeviceType::TYPE_MAC, "")
        );
        assert_eq!(
            OsType::Windows,
            derive_os_from_device_type(SyncEnums_DeviceType::TYPE_WIN, "")
        );
        assert_eq!(
            OsType::Ios,
            derive_os_from_device_type(SyncEnums_DeviceType::TYPE_PHONE, "Apple Inc.")
        );
        assert_eq!(
            OsType::Android,
            derive_os_from_device_type(SyncEnums_DeviceType::TYPE_PHONE, "Google")
        );
        assert_eq!(
            OsType::Ios,
            derive_os_from_device_type(SyncEnums_DeviceType::TYPE_TABLET, "Apple Inc.")
        );
        assert_eq!(
            OsType::Android,
            derive_os_from_device_type(SyncEnums_DeviceType::TYPE_TABLET, "Samsung")
        );
        assert_eq!(
            OsType::Unknown,
            derive_os_from_device_type(SyncEnums_DeviceType::TYPE_UNSET, "")
        );
        assert_eq!(
            OsType::Unknown,
            derive_os_from_device_type(SyncEnums_DeviceType::TYPE_OTHER, "")
        );
    }

    #[test]
    fn test_derive_form_factor_from_device_type() {
        assert_eq!(
            FormFactor::Desktop,
            derive_form_factor_from_device_type(SyncEnums_DeviceType::TYPE_CROS)
        );
        assert_eq!(
            FormFactor::Desktop,
            derive_form_factor_from_device_type(SyncEnums_DeviceType::TYPE_LINUX)
        );
        assert_eq!(
            FormFactor::Desktop,
            derive_form_factor_from_device_type(SyncEnums_DeviceType::TYPE_MAC)
        );
        assert_eq!(
            FormFactor::Desktop,
            derive_form_factor_from_device_type(SyncEnums_DeviceType::TYPE_WIN)
        );
        assert_eq!(
            FormFactor::Phone,
            derive_form_factor_from_device_type(SyncEnums_DeviceType::TYPE_PHONE)
        );
        assert_eq!(
            FormFactor::Tablet,
            derive_form_factor_from_device_type(SyncEnums_DeviceType::TYPE_TABLET)
        );
        assert_eq!(
            FormFactor::Unknown,
            derive_form_factor_from_device_type(SyncEnums_DeviceType::TYPE_UNSET)
        );
        assert_eq!(
            FormFactor::Unknown,
            derive_form_factor_from_device_type(SyncEnums_DeviceType::TYPE_OTHER)
        );
    }

    #[test]
    fn test_device_form_factor_conversion() {
        let cases = [
            (
                FormFactor::Unknown,
                SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_UNSPECIFIED,
            ),
            (
                FormFactor::Desktop,
                SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_DESKTOP,
            ),
            (
                FormFactor::Phone,
                SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE,
            ),
            (
                FormFactor::Tablet,
                SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TABLET,
            ),
            (
                FormFactor::Automotive,
                SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_AUTOMOTIVE,
            ),
            (
                FormFactor::Wearable,
                SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_WEARABLE,
            ),
            (
                FormFactor::Tv,
                SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TV,
            ),
        ];
        for (form_factor, proto_enum) in cases {
            assert_eq!(form_factor, to_device_info_form_factor(proto_enum));
            assert_eq!(proto_enum, to_device_form_factor_proto(form_factor));
        }
    }

    #[test]
    fn test_os_type_conversion() {
        let cases = [
            (OsType::Unknown, SyncEnums_OsType::OS_TYPE_UNSPECIFIED),
            (OsType::Windows, SyncEnums_OsType::OS_TYPE_WINDOWS),
            (OsType::Mac, SyncEnums_OsType::OS_TYPE_MAC),
            (OsType::Linux, SyncEnums_OsType::OS_TYPE_LINUX),
            (OsType::ChromeOsAsh, SyncEnums_OsType::OS_TYPE_CHROME_OS_ASH),
            (OsType::Android, SyncEnums_OsType::OS_TYPE_ANDROID),
            (OsType::Ios, SyncEnums_OsType::OS_TYPE_IOS),
            (
                OsType::ChromeOsLacros,
                SyncEnums_OsType::OS_TYPE_CHROME_OS_LACROS,
            ),
            (OsType::Fuchsia, SyncEnums_OsType::OS_TYPE_FUCHSIA),
        ];
        for (os_type, proto_enum) in cases {
            assert_eq!(os_type, to_device_info_os_type(proto_enum));
            assert_eq!(proto_enum, to_os_type_proto(os_type));
        }
    }

    #[test]
    fn test_device_type_conversion() {
        let cases = [
            (DeviceType::Unset, SyncEnums_DeviceType::TYPE_UNSET),
            (DeviceType::Windows, SyncEnums_DeviceType::TYPE_WIN),
            (DeviceType::Mac, SyncEnums_DeviceType::TYPE_MAC),
            (DeviceType::Linux, SyncEnums_DeviceType::TYPE_LINUX),
            (DeviceType::ChromeOs, SyncEnums_DeviceType::TYPE_CROS),
            (DeviceType::Other, SyncEnums_DeviceType::TYPE_OTHER),
            (DeviceType::Phone, SyncEnums_DeviceType::TYPE_PHONE),
            (DeviceType::Tablet, SyncEnums_DeviceType::TYPE_TABLET),
        ];
        for (device_type, proto_enum) in cases {
            assert_eq!(device_type, to_device_info_device_type(proto_enum));
            assert_eq!(proto_enum, to_device_type_proto(device_type));
        }
    }

    #[test]
    fn test_send_tab_receiving_type_conversion() {
        let cases = [
            (
                SendTabReceivingType::ChromeOrUnspecified,
                SyncEnums_SendTabReceivingType::SEND_TAB_RECEIVING_TYPE_CHROME_OR_UNSPECIFIED,
            ),
            (
                SendTabReceivingType::ChromeAndPushNotification,
                SyncEnums_SendTabReceivingType::SEND_TAB_RECEIVING_TYPE_CHROME_AND_PUSH_NOTIFICATION,
            ),
        ];
        for (receiving_type, proto_enum) in cases {
            assert_eq!(
                receiving_type,
                to_device_info_send_tab_receiving_type(proto_enum)
            );
            assert_eq!(proto_enum, to_send_tab_receiving_type_proto(receiving_type));
        }
    }

    #[test]
    fn test_glic_experimental_triggering_state_conversion() {
        let cases = [
            (
                GlicExperimentalTriggeringState::Unavailable,
                SyncEnums_GlicExperimentalTriggeringState::UNAVAILABLE,
            ),
            (
                GlicExperimentalTriggeringState::NeedsOptIn,
                SyncEnums_GlicExperimentalTriggeringState::NEEDS_OPT_IN,
            ),
            (
                GlicExperimentalTriggeringState::Ready,
                SyncEnums_GlicExperimentalTriggeringState::READY,
            ),
        ];
        for (state, proto_enum) in cases {
            assert_eq!(
                state,
                to_device_info_glic_experimental_triggering_state(proto_enum)
            );
            assert_eq!(
                proto_enum,
                to_glic_experimental_triggering_state_proto(state)
            );
        }
    }

    #[test]
    fn test_sharing_feature_conversion() {
        let cases = [
            (
                SharingFeature::Unknown,
                SharingSpecificFields_EnabledFeatures::UNKNOWN,
            ),
            (
                SharingFeature::SmsFetcher,
                SharingSpecificFields_EnabledFeatures::SMS_FETCHER,
            ),
            (
                SharingFeature::RemoteCopy,
                SharingSpecificFields_EnabledFeatures::REMOTE_COPY,
            ),
            (
                SharingFeature::OptimizationGuidePushNotification,
                SharingSpecificFields_EnabledFeatures::OPTIMIZATION_GUIDE_PUSH_NOTIFICATION,
            ),
            (
                SharingFeature::OneTimeTokenBackendNotification,
                SharingSpecificFields_EnabledFeatures::ONE_TIME_TOKEN_BACKEND_NOTIFICATION,
            ),
            (
                SharingFeature::GlicExperimentalTriggering,
                SharingSpecificFields_EnabledFeatures::GLIC_EXPERIMENTAL_TRIGGERING,
            ),
            (
                SharingFeature::BrowserActuator,
                SharingSpecificFields_EnabledFeatures::BROWSER_ACTUATOR,
            ),
        ];
        for (feature, proto_enum) in cases {
            assert_eq!(feature, to_device_info_sharing_feature(proto_enum));
            assert_eq!(proto_enum, to_sharing_feature_proto(feature));
        }
    }
}
