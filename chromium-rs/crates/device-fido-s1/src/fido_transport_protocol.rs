// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/public/fido_transport_protocol.h` and `.cc`: the
//! transports over which WebAuthn is supported, and their string forms.

use std::collections::BTreeSet;

use crate::fido_types::AuthenticatorAttachment;

/// `FidoTransportProtocol`. The values are reported in UMA histograms, so they
/// must not be reassigned. `DeprecatedAoa` is kept for the values, but is not
/// a transport that any code path returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum FidoTransportProtocol {
    UsbHumanInterfaceDevice = 0,
    NearFieldCommunication = 1,
    BluetoothLowEnergy = 2,
    Hybrid = 3,
    Internal = 4,
    DeprecatedAoa = 5,
    SmartCard = 6,
}

impl FidoTransportProtocol {
    /// `kMinValue`. Equal to `UsbHumanInterfaceDevice`.
    pub const MIN_VALUE: Self = Self::UsbHumanInterfaceDevice;
    /// `kMaxValue`. Equal to `SmartCard`.
    pub const MAX_VALUE: Self = Self::SmartCard;
}

/// `FidoTransportProtocolSet`: `base::EnumSet<FidoTransportProtocol>`. A
/// `BTreeSet` iterates in the order of the enum, as `EnumSet` does.
pub type FidoTransportProtocolSet = BTreeSet<FidoTransportProtocol>;

/// `kUsbHumanInterfaceDevice`: the string form of `UsbHumanInterfaceDevice`.
pub const USB_HUMAN_INTERFACE_DEVICE: &str = "usb";
/// `kNearFieldCommunication`: the string form of `NearFieldCommunication`.
pub const NEAR_FIELD_COMMUNICATION: &str = "nfc";
/// `kBluetoothLowEnergy`: the string form of `BluetoothLowEnergy`.
pub const BLUETOOTH_LOW_ENERGY: &str = "ble";
/// `kHybrid`: the string form of `Hybrid`.
pub const HYBRID: &str = "hybrid";
/// `kInternal`: the string form of `Internal`.
pub const INTERNAL: &str = "internal";
/// `kSmartCard`: the string form of `SmartCard`.
pub const SMART_CARD: &str = "smart-card";

/// `ConvertToFidoTransportProtocol`. Matches the exact string. `DeprecatedAoa`
/// has no string form here, so it is never returned.
pub fn convert_to_fido_transport_protocol(protocol: &str) -> Option<FidoTransportProtocol> {
    match protocol {
        USB_HUMAN_INTERFACE_DEVICE => Some(FidoTransportProtocol::UsbHumanInterfaceDevice),
        NEAR_FIELD_COMMUNICATION => Some(FidoTransportProtocol::NearFieldCommunication),
        BLUETOOTH_LOW_ENERGY => Some(FidoTransportProtocol::BluetoothLowEnergy),
        HYBRID => Some(FidoTransportProtocol::Hybrid),
        INTERNAL => Some(FidoTransportProtocol::Internal),
        SMART_CARD => Some(FidoTransportProtocol::SmartCard),
        _ => None,
    }
}

/// `ToString(FidoTransportProtocol)`.
///
/// # Panics
///
/// Panics for `DeprecatedAoa`, as the C++ `NOTREACHED()` does.
pub fn to_string(protocol: FidoTransportProtocol) -> &'static str {
    match protocol {
        FidoTransportProtocol::UsbHumanInterfaceDevice => USB_HUMAN_INTERFACE_DEVICE,
        FidoTransportProtocol::NearFieldCommunication => NEAR_FIELD_COMMUNICATION,
        FidoTransportProtocol::BluetoothLowEnergy => BLUETOOTH_LOW_ENERGY,
        FidoTransportProtocol::Hybrid => HYBRID,
        FidoTransportProtocol::Internal => INTERNAL,
        FidoTransportProtocol::SmartCard => SMART_CARD,
        FidoTransportProtocol::DeprecatedAoa => {
            panic!("NOTREACHED: the AOA transport is deprecated")
        }
    }
}

/// `AuthenticatorAttachmentFromTransport`.
///
/// # Panics
///
/// Panics for `DeprecatedAoa`, as the C++ `NOTREACHED()` does.
pub fn authenticator_attachment_from_transport(
    transport: FidoTransportProtocol,
) -> AuthenticatorAttachment {
    match transport {
        FidoTransportProtocol::Internal => AuthenticatorAttachment::Platform,
        FidoTransportProtocol::UsbHumanInterfaceDevice
        | FidoTransportProtocol::NearFieldCommunication
        | FidoTransportProtocol::BluetoothLowEnergy
        | FidoTransportProtocol::Hybrid
        | FidoTransportProtocol::SmartCard => AuthenticatorAttachment::CrossPlatform,
        FidoTransportProtocol::DeprecatedAoa => {
            panic!("NOTREACHED: the AOA transport is deprecated")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_accepts_each_string_form() {
        assert_eq!(
            convert_to_fido_transport_protocol("usb"),
            Some(FidoTransportProtocol::UsbHumanInterfaceDevice)
        );
        assert_eq!(
            convert_to_fido_transport_protocol("nfc"),
            Some(FidoTransportProtocol::NearFieldCommunication)
        );
        assert_eq!(
            convert_to_fido_transport_protocol("ble"),
            Some(FidoTransportProtocol::BluetoothLowEnergy)
        );
        assert_eq!(
            convert_to_fido_transport_protocol("hybrid"),
            Some(FidoTransportProtocol::Hybrid)
        );
        assert_eq!(
            convert_to_fido_transport_protocol("internal"),
            Some(FidoTransportProtocol::Internal)
        );
        assert_eq!(
            convert_to_fido_transport_protocol("smart-card"),
            Some(FidoTransportProtocol::SmartCard)
        );
    }

    #[test]
    fn convert_rejects_other_text() {
        assert_eq!(convert_to_fido_transport_protocol(""), None);
        assert_eq!(convert_to_fido_transport_protocol("USB"), None);
        assert_eq!(convert_to_fido_transport_protocol("smartcard"), None);
        assert_eq!(convert_to_fido_transport_protocol("aoa"), None);
    }

    #[test]
    fn to_string_round_trips_through_convert() {
        for transport in [
            FidoTransportProtocol::UsbHumanInterfaceDevice,
            FidoTransportProtocol::NearFieldCommunication,
            FidoTransportProtocol::BluetoothLowEnergy,
            FidoTransportProtocol::Hybrid,
            FidoTransportProtocol::Internal,
            FidoTransportProtocol::SmartCard,
        ] {
            assert_eq!(
                convert_to_fido_transport_protocol(to_string(transport)),
                Some(transport)
            );
        }
    }

    #[test]
    fn attachment_is_platform_only_for_internal() {
        assert_eq!(
            authenticator_attachment_from_transport(FidoTransportProtocol::Internal),
            AuthenticatorAttachment::Platform
        );
        assert_eq!(
            authenticator_attachment_from_transport(FidoTransportProtocol::Hybrid),
            AuthenticatorAttachment::CrossPlatform
        );
        assert_eq!(
            authenticator_attachment_from_transport(FidoTransportProtocol::SmartCard),
            AuthenticatorAttachment::CrossPlatform
        );
    }

    #[test]
    fn min_and_max_values() {
        assert_eq!(FidoTransportProtocol::MIN_VALUE as u8, 0);
        assert_eq!(FidoTransportProtocol::MAX_VALUE as u8, 6);
    }

    #[test]
    #[should_panic(expected = "AOA")]
    fn deprecated_aoa_has_no_string_form() {
        let _ = to_string(FidoTransportProtocol::DeprecatedAoa);
    }
}
