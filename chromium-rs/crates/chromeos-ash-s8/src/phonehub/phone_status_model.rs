// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/phone_status_model.h` and `.cc`.

use std::fmt;

/// Whether the phone has a SIM and reception.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MobileStatus {
    /// No physical SIM and no eSIM profile.
    NoSim = 0,
    /// A SIM, but no connection to a mobile network.
    SimButNoReception = 1,
    /// A SIM, connected to a mobile network with that SIM.
    SimWithReception = 2,
}

/// Number of bars of the connection strength. It only applies when the phone has
/// reception.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignalStrength {
    ZeroBars = 0,
    OneBar = 1,
    TwoBars = 2,
    ThreeBars = 3,
    FourBars = 4,
}

/// The mobile connection of the phone.
#[derive(Clone, Debug, PartialEq)]
pub struct MobileConnectionMetadata {
    pub signal_strength: SignalStrength,
    /// The name of the service provider, such as "Google Fi".
    pub mobile_provider: String,
}

/// Whether the phone is charging, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChargingState {
    /// On battery power.
    NotCharging = 0,
    /// Charging with an AC adapter.
    ChargingAc = 1,
    /// Charging over USB.
    ChargingUsb = 2,
}

/// Android's battery saver mode, which lengthens the charge by reducing features.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BatterySaverState {
    Off = 0,
    On = 1,
}

/// The status of a phone: mobile connection, battery and charging.
#[derive(Clone, Debug, PartialEq)]
pub struct PhoneStatusModel {
    mobile_status: MobileStatus,
    /// `None` unless `mobile_status` is [`MobileStatus::SimWithReception`].
    mobile_connection_metadata: Option<MobileConnectionMetadata>,
    charging_state: ChargingState,
    battery_saver_state: BatterySaverState,
    battery_percentage: u32,
}

impl PhoneStatusModel {
    /// The constructor. The fields are fixed up as in C++:
    ///
    /// - A battery percentage above 100 becomes 100.
    /// - A status without reception that has a provider becomes one-bar
    ///   reception. Without a provider, the metadata is dropped.
    /// - A status with reception and no metadata becomes a SIM without reception.
    pub fn new(
        mut mobile_status: MobileStatus,
        mut mobile_connection_metadata: Option<MobileConnectionMetadata>,
        charging_state: ChargingState,
        battery_saver_state: BatterySaverState,
        mut battery_percentage: u32,
    ) -> Self {
        if battery_percentage > 100 {
            chromeos_ash_s1::pa_log!(
                Warning,
                "Provided battery percentage ({battery_percentage}%) is >100%; setting to 100%."
            );
            battery_percentage = 100;
        }
        if mobile_status != MobileStatus::SimWithReception {
            if let Some(metadata) = mobile_connection_metadata.as_mut() {
                if !metadata.mobile_provider.is_empty() {
                    // If the phone reports 0/4 bars but still reports a provider,
                    // it may under-report the signal shown on the phone.
                    // See https://crbug.com/1163266.
                    chromeos_ash_s1::pa_log!(
                        Verbose,
                        "Provided MobileStatus {mobile_status} indicates no reception, but it is connected to a mobile provider. Updating to one-bar reception."
                    );
                    mobile_status = MobileStatus::SimWithReception;
                    metadata.signal_strength = SignalStrength::OneBar;
                } else {
                    chromeos_ash_s1::pa_log!(
                        Warning,
                        "Provided MobileStatus {mobile_status} indicates no reception, but MobileConnectionMetadata {metadata} was provided. Clearing metadata."
                    );
                    mobile_connection_metadata = None;
                }
            }
        } else if mobile_connection_metadata.is_none() {
            chromeos_ash_s1::pa_log!(
                Warning,
                "MobileStatus is {mobile_status}, but no connection metadata was provided. Changing status to {}.",
                MobileStatus::SimButNoReception
            );
            mobile_status = MobileStatus::SimButNoReception;
        }
        Self {
            mobile_status,
            mobile_connection_metadata,
            charging_state,
            battery_saver_state,
            battery_percentage,
        }
    }

    pub fn mobile_status(&self) -> MobileStatus {
        self.mobile_status
    }

    /// `None` when `mobile_status()` is not [`MobileStatus::SimWithReception`].
    pub fn mobile_connection_metadata(&self) -> Option<&MobileConnectionMetadata> {
        self.mobile_connection_metadata.as_ref()
    }

    pub fn charging_state(&self) -> ChargingState {
        self.charging_state
    }

    pub fn battery_saver_state(&self) -> BatterySaverState {
        self.battery_saver_state
    }

    pub fn battery_percentage(&self) -> u32 {
        self.battery_percentage
    }
}

/// `operator<<` for [`MobileStatus`].
impl fmt::Display for MobileStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSim => "[No SIM]",
            Self::SimButNoReception => "[SIM present; no reception]",
            Self::SimWithReception => "[SIM present with reception]",
        })
    }
}

/// `operator<<` for [`SignalStrength`].
impl fmt::Display for SignalStrength {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroBars => "[0 bars / 4]",
            Self::OneBar => "[1 bar / 4]",
            Self::TwoBars => "[2 bars / 4]",
            Self::ThreeBars => "[3 bars / 4]",
            Self::FourBars => "[4 bars / 4]",
        })
    }
}

/// `operator<<` for [`MobileConnectionMetadata`].
impl fmt::Display for MobileConnectionMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{SignalStrength: {}, MobileProvider: \"{}\"}}",
            self.signal_strength, self.mobile_provider
        )
    }
}

/// `operator<<` for [`ChargingState`].
impl fmt::Display for ChargingState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotCharging => "[Not charging]",
            Self::ChargingAc => "[Charging via an AC adapter]",
            Self::ChargingUsb => "[Charging via USB]",
        })
    }
}

/// `operator<<` for [`BatterySaverState`].
impl fmt::Display for BatterySaverState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Off => "[Battery Saver off]",
            Self::On => "[Battery Saver on]",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phonehub::phone_model_test_util::{
        create_fake_mobile_connection_metadata, FAKE_MOBILE_PROVIDER_NAME,
    };

    #[test]
    fn normal_case() {
        let success = PhoneStatusModel::new(
            MobileStatus::SimWithReception,
            Some(create_fake_mobile_connection_metadata()),
            ChargingState::NotCharging,
            BatterySaverState::Off,
            100,
        );
        assert_eq!(MobileStatus::SimWithReception, success.mobile_status());
        assert_eq!(
            Some(&create_fake_mobile_connection_metadata()),
            success.mobile_connection_metadata()
        );
        assert_eq!(ChargingState::NotCharging, success.charging_state());
        assert_eq!(BatterySaverState::Off, success.battery_saver_state());
        assert_eq!(100, success.battery_percentage());
    }

    #[test]
    fn invalid_battery() {
        // A battery above 100 is set to 100.
        let high_battery = PhoneStatusModel::new(
            MobileStatus::SimWithReception,
            Some(create_fake_mobile_connection_metadata()),
            ChargingState::NotCharging,
            BatterySaverState::Off,
            1000,
        );
        assert_eq!(100, high_battery.battery_percentage());
    }

    #[test]
    fn no_reception_with_metadata_mobile_carrier_provided() {
        // A status without reception, with a provider, becomes one-bar reception.
        let no_sim = PhoneStatusModel::new(
            MobileStatus::NoSim,
            Some(create_fake_mobile_connection_metadata()),
            ChargingState::NotCharging,
            BatterySaverState::Off,
            100,
        );
        assert_eq!(MobileStatus::SimWithReception, no_sim.mobile_status());
        let metadata = no_sim.mobile_connection_metadata();
        assert!(metadata.is_some());
        assert_eq!(
            FAKE_MOBILE_PROVIDER_NAME,
            metadata
                .map(|m| m.mobile_provider.as_str())
                .unwrap_or_default()
        );
        assert_eq!(
            Some(SignalStrength::OneBar),
            metadata.map(|m| m.signal_strength)
        );
    }

    #[test]
    fn no_reception_with_metadata_no_carrier() {
        let metadata = MobileConnectionMetadata {
            signal_strength: SignalStrength::ZeroBars,
            mobile_provider: String::new(),
        };
        // Without a provider, the metadata is cleared.
        let no_sim = PhoneStatusModel::new(
            MobileStatus::NoSim,
            Some(metadata),
            ChargingState::NotCharging,
            BatterySaverState::Off,
            100,
        );
        assert_eq!(MobileStatus::NoSim, no_sim.mobile_status());
        assert!(no_sim.mobile_connection_metadata().is_none());
    }

    #[test]
    fn reception_with_no_metadata() {
        // With reception but no metadata, the status goes back to no reception.
        let no_connection_metadata = PhoneStatusModel::new(
            MobileStatus::SimWithReception,
            None,
            ChargingState::NotCharging,
            BatterySaverState::Off,
            100,
        );
        assert_eq!(
            MobileStatus::SimButNoReception,
            no_connection_metadata.mobile_status()
        );
    }
}
