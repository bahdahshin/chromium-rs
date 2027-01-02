// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feedback/redaction_tool/pii_types.h`.

use std::collections::BTreeSet;

/// `redaction::PIIType`: the kinds of personally identifiable information.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum PIIType {
    /// Indicates no PII. Mainly for testing.
    None = 0,
    /// Android App Storage paths. The path starts with either
    /// `/home/root/<hash>/data/data/<package_name>/` or
    /// `/home/root/<hash>/data/user_de/<number>/<package_name>/`; the path
    /// components after `<package_name>/` are app specific and count as PII.
    AndroidAppStoragePath = 1,
    /// Email addresses.
    Email = 2,
    /// GAIA (Google Accounts and ID Administration) ID, a 64-bit integer.
    GaiaId = 3,
    /// IPP (Internet Printing Protocol) addresses.
    IppAddress = 4,
    /// IP (Internet Protocol) address, IPv4 or IPv6.
    IpAddress = 5,
    /// Location information of the cell tower that ModemManager uses: the
    /// Location Area Code and the Cell ID.
    CellularLocationInfo = 6,
    /// MAC address of a network interface controller. General values such as the
    /// ARP failure MAC and the broadcast MAC are not PII.
    MacAddress = 7,
    /// Window titles that appear in the UI hierarchy.
    UiHierarchyWindowTitles = 8,
    /// URLs that can appear in logs.
    Url = 9,
    /// Serial numbers, which include PSM identifiers.
    Serial = 10,
    /// SSID of wifi networks, BSSID of wifi services, and custom names of WiFi,
    /// cellular, Ethernet and other networks.
    Ssid = 11,
    /// Stable identifiers: UUIDs, hashes of length 32, 40 and 64, and Eche UIDs.
    StableIdentifier = 12,
    /// Volume labels from `blkid`, and removable media paths in logs.
    VolumeLabel = 13,
    /// Extensible Authentication Protocol (EAP) properties provided by shill.
    Eap = 14,
    /// Credit card numbers.
    CreditCard = 15,
    /// International Bank Account Numbers.
    Iban = 16,
    /// Crash ID, a hex number that identifies an uploaded crash report.
    CrashId = 17,
    /// Raw memory, which may contain anything.
    Memory = 18,
    /// Bluetooth HID device name that is exposed through kernel logging.
    BluetoothHidDevice = 19,
}

impl PIIType {
    /// `kMinValue`.
    pub const MIN_VALUE: PIIType = PIIType::None;
    /// `kMaxValue`.
    pub const MAX_VALUE: PIIType = PIIType::BluetoothHidDevice;
}

/// `redaction::PIITypeSet`: a set of [`PIIType`] values. The C++ is a
/// `base::EnumSet`, which is a bit set. This is an ordered set with the same
/// membership rules.
pub type PIITypeSet = BTreeSet<PIIType>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp() {
        assert_eq!(0, PIIType::None as u8);
        assert_eq!(1, PIIType::AndroidAppStoragePath as u8);
        assert_eq!(2, PIIType::Email as u8);
        assert_eq!(3, PIIType::GaiaId as u8);
        assert_eq!(10, PIIType::Serial as u8);
        assert_eq!(19, PIIType::BluetoothHidDevice as u8);
        assert_eq!(PIIType::None, PIIType::MIN_VALUE);
        assert_eq!(PIIType::BluetoothHidDevice, PIIType::MAX_VALUE);
    }

    #[test]
    fn set_holds_each_type_once() {
        let mut set = PIITypeSet::new();
        assert!(set.insert(PIIType::Email));
        assert!(!set.insert(PIIType::Email));
        assert!(set.contains(&PIIType::Email));
        assert!(!set.contains(&PIIType::Url));
    }
}
