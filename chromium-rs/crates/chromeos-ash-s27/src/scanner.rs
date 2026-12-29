// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/scanning/scanner.{h,cc}`.
//!
//! `base::flat_map` and `base::flat_set` are `BTreeMap` and `BTreeSet`. They keep
//! their keys sorted, and a key that is already there is not replaced.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use net_base_s1::ip_address::IPAddress;

/// The type of protocol used to communicate with a scanner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScanProtocol {
    #[default]
    Unknown,
    /// eSCL protocol.
    Escl,
    /// eSCLS protocol.
    Escls,
    /// Non-eSCL(S), legacy network protocol.
    LegacyNetwork,
    /// Non-eSCL(S), legacy USB protocol.
    LegacyUsb,
}

/// The name of a device, which is the name of the SANE backend, and so the
/// protocol, used to interact with the scanner.
///
/// Two names are equal and ordered by `device_name` only, as in the C++.
#[derive(Clone, Debug)]
pub struct ScannerDeviceName {
    /// The device name corresponding to the SANE backend, and therefore the
    /// protocol, used to interact with the scanner.
    pub device_name: String,
    /// Whether the device name can be used to interact with the scanner. Device
    /// names are usable until proven otherwise: a name is marked unusable when a
    /// use of it fails.
    pub usable: bool,
}

impl ScannerDeviceName {
    /// A device name that is usable. `ScannerDeviceName(device_name)` in the C++.
    pub fn new(device_name: impl Into<String>) -> Self {
        Self {
            device_name: device_name.into(),
            usable: true,
        }
    }

    /// `ScannerDeviceName(device_name, usable)`.
    pub fn with_usable(device_name: impl Into<String>, usable: bool) -> Self {
        Self {
            device_name: device_name.into(),
            usable,
        }
    }
}

impl PartialEq for ScannerDeviceName {
    fn eq(&self, other: &Self) -> bool {
        self.device_name == other.device_name
    }
}

impl Eq for ScannerDeviceName {}

impl PartialOrd for ScannerDeviceName {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ScannerDeviceName {
    fn cmp(&self, other: &Self) -> Ordering {
        self.device_name.cmp(&other.device_name)
    }
}

/// A scanner that was found.
#[derive(Clone, Debug, Default)]
pub struct Scanner {
    /// Name to display in a UI.
    pub display_name: String,
    /// Name of the manufacturer.
    pub manufacturer: String,
    /// Name of the model.
    pub model: String,
    /// Uniquely identifies a scanner.
    pub uuid: String,
    /// The PDLs that this scanner supports.
    pub pdl: Vec<String>,
    /// The device names of each protocol, for use with the lorgnette D-Bus
    /// service. Clients choose which device name to use.
    pub device_names: BTreeMap<ScanProtocol, BTreeSet<ScannerDeviceName>>,
    /// Known IP addresses of this scanner. Used to deduplicate network scanners
    /// from several sources.
    pub ip_addresses: BTreeSet<IPAddress>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_names_are_usable_by_default() {
        assert!(ScannerDeviceName::new("escl:http://x").usable);
        assert!(!ScannerDeviceName::with_usable("pixma:usb", false).usable);
    }

    #[test]
    fn device_names_compare_by_name_only() {
        let a = ScannerDeviceName::new("a");
        let b = ScannerDeviceName::with_usable("a", false);
        let c = ScannerDeviceName::new("c");
        assert_eq!(a, b);
        assert!(a < c);
        assert!(!(c < a));
        assert!(!(a < b) && !(b < a));
    }

    #[test]
    fn device_name_set_keeps_the_first_entry_of_a_name() {
        let mut set = BTreeSet::new();
        assert!(set.insert(ScannerDeviceName::with_usable("a", true)));
        assert!(!set.insert(ScannerDeviceName::with_usable("a", false)));
        assert_eq!(set.len(), 1);
        assert!(set.iter().next().is_some_and(|name| name.usable));
    }

    #[test]
    fn scan_protocols_sort_in_declaration_order() {
        assert!(ScanProtocol::Unknown < ScanProtocol::Escl);
        assert!(ScanProtocol::Escl < ScanProtocol::Escls);
        assert!(ScanProtocol::Escls < ScanProtocol::LegacyNetwork);
        assert!(ScanProtocol::LegacyNetwork < ScanProtocol::LegacyUsb);
    }

    #[test]
    fn scanner_defaults_are_empty() {
        let scanner = Scanner::default();
        assert!(scanner.display_name.is_empty());
        assert!(scanner.pdl.is_empty());
        assert!(scanner.device_names.is_empty());
        assert!(scanner.ip_addresses.is_empty());
    }
}
