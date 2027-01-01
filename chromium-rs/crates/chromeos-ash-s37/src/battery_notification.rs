// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/quick_pair/public/cpp/battery_notification.h`
//! and `.cc`.
//!
//! The Fast Pair battery notification of the specification is three bytes, one
//! per bud and the case. The `LOG(WARNING)` lines of the C++ are left out.

/// `kBatteryChargingMask`: the top bit of a battery byte.
const BATTERY_CHARGING_MASK: u8 = 0b1000_0000;
/// `kBatteryPercentageMask`: the other seven bits of a battery byte.
const BATTERY_PERCENTAGE_MASK: u8 = 0b0111_1111;

/// `BatteryInfo`: the state of one bud or of the case.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BatteryInfo {
    pub is_charging: bool,
    /// `None` when the percentage is unknown.
    pub percentage: Option<i8>,
}

impl BatteryInfo {
    /// `BatteryInfo(bool is_charging)`: the percentage is unknown.
    pub fn new_charging(is_charging: bool) -> Self {
        Self {
            is_charging,
            percentage: None,
        }
    }

    /// `BatteryInfo(bool is_charging, int8_t percentage)`.
    pub fn new(is_charging: bool, percentage: i8) -> Self {
        Self {
            is_charging,
            percentage: Some(percentage),
        }
    }

    /// `BatteryInfo::FromByte`. A percentage that is unknown (all seven bits set),
    /// negative, or above 100 leaves the percentage unknown.
    pub fn from_byte(byte: u8) -> Self {
        // Battery value is in the form 0bSVVVVVVV.
        // S = charinging (0b1) or not (0b0).
        // V = value, Ranges from 0-100, or 0bS1111111 if unknown.
        let is_charging = byte & BATTERY_CHARGING_MASK != 0;
        let percentage = byte & BATTERY_PERCENTAGE_MASK;
        let percentage_signed = percentage as i8;

        if percentage == BATTERY_PERCENTAGE_MASK || !(0..=100).contains(&percentage_signed) {
            BatteryInfo::new_charging(is_charging)
        } else {
            BatteryInfo::new(is_charging, percentage_signed)
        }
    }

    /// `BatteryInfo::ToByte`. An unknown percentage is 0b1111111, with the charging
    /// bit on top.
    pub fn to_byte(self) -> u8 {
        // Battery value is in the form 0bSVVVVVVV.
        // S = charinging (0b1) or not (0b0).
        // V = value, Ranges from 0-100, or 1111111 if unknown.
        match self.percentage {
            None => {
                if self.is_charging {
                    0b1111_1111
                } else {
                    0b0111_1111
                }
            }
            Some(percentage) => (percentage as u8) | if self.is_charging { 0b1000_0000 } else { 0 },
        }
    }
}

/// `BatteryNotification`: the state of both buds and the case.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BatteryNotification {
    pub show_ui: bool,
    pub left_bud_info: BatteryInfo,
    pub right_bud_info: BatteryInfo,
    pub case_info: BatteryInfo,
}

impl BatteryNotification {
    /// `BatteryNotification(bool show_ui, BatteryInfo, BatteryInfo, BatteryInfo)`.
    pub fn new(
        show_ui: bool,
        left_bud_info: BatteryInfo,
        right_bud_info: BatteryInfo,
        case_info: BatteryInfo,
    ) -> Self {
        Self {
            show_ui,
            left_bud_info,
            right_bud_info,
            case_info,
        }
    }

    /// `BatteryNotification::FromBytes`. Expects three bytes: left bud, right bud
    /// and case. Any other length gives `None`.
    pub fn from_bytes(bytes: &[u8], show_ui: bool) -> Option<Self> {
        // Expecting 3 bytes - Left bud, Right bud and case.
        let [left, right, case] = bytes else {
            return None;
        };
        Some(Self::new(
            show_ui,
            BatteryInfo::from_byte(*left),
            BatteryInfo::from_byte(*right),
            BatteryInfo::from_byte(*case),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_byte_reads_charging_and_percentage() {
        assert_eq!(
            BatteryInfo::from_byte(0b1000_0000 | 50),
            BatteryInfo::new(true, 50)
        );
        assert_eq!(BatteryInfo::from_byte(0), BatteryInfo::new(false, 0));
        assert_eq!(BatteryInfo::from_byte(100), BatteryInfo::new(false, 100));
    }

    #[test]
    fn from_byte_unknown_percentage() {
        assert_eq!(
            BatteryInfo::from_byte(0b0111_1111),
            BatteryInfo::new_charging(false)
        );
        assert_eq!(
            BatteryInfo::from_byte(0b1111_1111),
            BatteryInfo::new_charging(true)
        );
    }

    #[test]
    fn from_byte_percentage_above_100_is_unknown() {
        assert_eq!(
            BatteryInfo::from_byte(101),
            BatteryInfo::new_charging(false)
        );
        assert_eq!(
            BatteryInfo::from_byte(0b1000_0000 | 126),
            BatteryInfo::new_charging(true)
        );
    }

    #[test]
    fn to_byte_round_trips_known_values() {
        for byte in 0..=u8::MAX {
            let info = BatteryInfo::from_byte(byte);
            let back = BatteryInfo::from_byte(info.to_byte());
            assert_eq!(back, info, "byte {byte:#010b}");
        }
        assert_eq!(BatteryInfo::new(true, 42).to_byte(), 0b1010_1010);
        assert_eq!(BatteryInfo::new(false, 42).to_byte(), 42);
        assert_eq!(BatteryInfo::new_charging(false).to_byte(), 0b0111_1111);
        assert_eq!(BatteryInfo::new_charging(true).to_byte(), 0b1111_1111);
    }

    #[test]
    fn to_byte_of_a_negative_percentage_keeps_the_low_bits() {
        assert_eq!(BatteryInfo::new(false, -1).to_byte(), 0xff);
        assert_eq!(BatteryInfo::new(true, -1).to_byte(), 0xff);
    }

    #[test]
    fn from_bytes_needs_three_bytes() {
        assert_eq!(BatteryNotification::from_bytes(&[1, 2], true), None);
        assert_eq!(BatteryNotification::from_bytes(&[1, 2, 3, 4], true), None);
        assert_eq!(BatteryNotification::from_bytes(&[], true), None);
    }

    #[test]
    fn from_bytes_reads_left_right_and_case() {
        let notification =
            BatteryNotification::from_bytes(&[0b1000_0000 | 10, 20, 0b0111_1111], false)
                .unwrap_or_default();
        assert_eq!(
            notification,
            BatteryNotification::new(
                false,
                BatteryInfo::new(true, 10),
                BatteryInfo::new(false, 20),
                BatteryInfo::new_charging(false),
            )
        );
        assert!(!notification.show_ui);
    }

    #[test]
    fn default_notification_has_no_ui_and_unknown_buds() {
        let notification = BatteryNotification::default();
        assert!(!notification.show_ui);
        assert_eq!(notification.left_bud_info, BatteryInfo::default());
        assert_eq!(notification.left_bud_info.percentage, None);
    }
}
