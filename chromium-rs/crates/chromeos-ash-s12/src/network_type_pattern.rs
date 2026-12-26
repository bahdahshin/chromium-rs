// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_type_pattern.{h,cc}`.
//!
//! The C++ static functions are the associated functions here, with the same
//! names in snake case, and `WiFi()` is `wifi()`. `Default()` is
//! [`NetworkTypePattern::default_pattern`], because `Default` is a trait name in
//! Rust. `NET_LOG` lines are left out.

use std::ops::BitOr;

use chromeos_ash_s1::tether_constants::TYPE_TETHER;

use crate::shill_constants::{
    TYPE_CELLULAR, TYPE_ETHERNET, TYPE_ETHERNET_EAP, TYPE_VPN, TYPE_WIFI,
};

const PATTERN_DEFAULT: &str = "PatternDefault";
const PATTERN_WIRELESS: &str = "PatternWireless";
const PATTERN_MOBILE: &str = "PatternMobile";
const PATTERN_NON_VIRTUAL: &str = "PatternNonVirtual";
const PATTERN_PHYSICAL: &str = "PatternPhysical";

const NETWORK_TYPE_NONE: i32 = 0;
const NETWORK_TYPE_ETHERNET: i32 = 1 << 0;
const NETWORK_TYPE_WIFI: i32 = 1 << 1;
const NETWORK_TYPE_CELLULAR: i32 = 1 << 2;
const NETWORK_TYPE_VPN: i32 = 1 << 3;
const NETWORK_TYPE_ETHERNET_EAP: i32 = 1 << 4;
const NETWORK_TYPE_TETHER: i32 = 1 << 5;

/// `shill_type_to_flag`, in the C++ order. It includes Tether.
const SHILL_TYPE_TO_FLAG: [(&str, i32); 6] = [
    (TYPE_ETHERNET, NETWORK_TYPE_ETHERNET),
    (TYPE_ETHERNET_EAP, NETWORK_TYPE_ETHERNET_EAP),
    (TYPE_WIFI, NETWORK_TYPE_WIFI),
    (TYPE_CELLULAR, NETWORK_TYPE_CELLULAR),
    (TYPE_VPN, NETWORK_TYPE_VPN),
    (TYPE_TETHER, NETWORK_TYPE_TETHER),
];

/// `ShillNetworkTypeToFlag()`. An unknown type gives no bits.
fn shill_network_type_to_flag(shill_type: &str) -> i32 {
    SHILL_TYPE_TO_FLAG
        .iter()
        .find(|(name, _)| *name == shill_type)
        .map_or(NETWORK_TYPE_NONE, |(_, flag)| *flag)
}

/// `ash::NetworkTypePattern`: a set of network types, as bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetworkTypePattern {
    /// The bit array of the matching network types.
    pattern: i32,
}

impl NetworkTypePattern {
    fn from_bits(pattern: i32) -> Self {
        Self { pattern }
    }

    /// `Default()`: matches any network.
    pub fn default_pattern() -> Self {
        Self::from_bits(!0)
    }

    /// `Wireless()`: WiFi, Cellular and Tether.
    pub fn wireless() -> Self {
        Self::from_bits(NETWORK_TYPE_WIFI | NETWORK_TYPE_CELLULAR | NETWORK_TYPE_TETHER)
    }

    /// `Mobile()`: Cellular and Tether.
    pub fn mobile() -> Self {
        Self::from_bits(NETWORK_TYPE_CELLULAR | NETWORK_TYPE_TETHER)
    }

    /// `Physical()`: WiFi, Cellular and Ethernet. Excludes Tether and VPN.
    pub fn physical() -> Self {
        Self::from_bits(NETWORK_TYPE_WIFI | NETWORK_TYPE_CELLULAR | NETWORK_TYPE_ETHERNET)
    }

    /// `NonVirtual()`: everything except VPN and EthernetEAP.
    pub fn non_virtual() -> Self {
        Self::from_bits(!(NETWORK_TYPE_VPN | NETWORK_TYPE_ETHERNET_EAP))
    }

    /// `Ethernet()`.
    pub fn ethernet() -> Self {
        Self::from_bits(NETWORK_TYPE_ETHERNET)
    }

    /// `EthernetOrEthernetEAP()`.
    pub fn ethernet_or_ethernet_eap() -> Self {
        Self::from_bits(NETWORK_TYPE_ETHERNET | NETWORK_TYPE_ETHERNET_EAP)
    }

    /// `WiFi()`.
    pub fn wifi() -> Self {
        Self::from_bits(NETWORK_TYPE_WIFI)
    }

    /// `Cellular()`.
    pub fn cellular() -> Self {
        Self::from_bits(NETWORK_TYPE_CELLULAR)
    }

    /// `VPN()`.
    pub fn vpn() -> Self {
        Self::from_bits(NETWORK_TYPE_VPN)
    }

    /// `Tether()`.
    pub fn tether() -> Self {
        Self::from_bits(NETWORK_TYPE_TETHER)
    }

    /// `Primitive()`: only the networks of exactly `shill_network_type`. Unknown
    /// types match nothing.
    pub fn primitive(shill_network_type: &str) -> Self {
        Self::from_bits(shill_network_type_to_flag(shill_network_type))
    }

    /// `Equals()`.
    pub fn equals(&self, other: &Self) -> bool {
        self.pattern == other.pattern
    }

    /// `MatchesType()`. An empty type matches nothing.
    pub fn matches_type(&self, shill_network_type: &str) -> bool {
        if shill_network_type.is_empty() {
            return false;
        }
        self.matches_pattern(&Self::primitive(shill_network_type))
    }

    /// `MatchesPattern()`: true when the two patterns share at least one type.
    /// It is symmetric and reflexive, but not transitive.
    pub fn matches_pattern(&self, other_pattern: &Self) -> bool {
        if self.equals(other_pattern) {
            return true;
        }
        (self.pattern & other_pattern.pattern) != 0
    }

    /// `ToDebugString()`. The named patterns come first. Otherwise it joins the
    /// shill type names of the bits with `|`.
    pub fn to_debug_string(&self) -> String {
        if self.equals(&Self::default_pattern()) {
            return PATTERN_DEFAULT.to_owned();
        }
        if self.equals(&Self::wireless()) {
            return PATTERN_WIRELESS.to_owned();
        }
        if self.equals(&Self::mobile()) {
            return PATTERN_MOBILE.to_owned();
        }
        if self.equals(&Self::physical()) {
            return PATTERN_PHYSICAL.to_owned();
        }
        if self.equals(&Self::non_virtual()) {
            return PATTERN_NON_VIRTUAL.to_owned();
        }
        let mut result = String::new();
        for (name, flag) in SHILL_TYPE_TO_FLAG {
            if (self.pattern & flag) == 0 {
                continue;
            }
            if !result.is_empty() {
                result.push('|');
            }
            result.push_str(name);
        }
        result
    }
}

/// `operator|`: the union of the two patterns.
impl BitOr for NetworkTypePattern {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self::from_bits(self.pattern | other.pattern)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Patterns {
        cellular: NetworkTypePattern,
        default: NetworkTypePattern,
        ethernet: NetworkTypePattern,
        mobile: NetworkTypePattern,
        physical: NetworkTypePattern,
        non_virtual: NetworkTypePattern,
        wireless: NetworkTypePattern,
        tether: NetworkTypePattern,
        vpn: NetworkTypePattern,
        wifi: NetworkTypePattern,
    }

    fn patterns() -> Patterns {
        Patterns {
            cellular: NetworkTypePattern::cellular(),
            default: NetworkTypePattern::default_pattern(),
            ethernet: NetworkTypePattern::ethernet(),
            mobile: NetworkTypePattern::mobile(),
            physical: NetworkTypePattern::physical(),
            non_virtual: NetworkTypePattern::non_virtual(),
            wireless: NetworkTypePattern::wireless(),
            tether: NetworkTypePattern::tether(),
            vpn: NetworkTypePattern::vpn(),
            wifi: NetworkTypePattern::wifi(),
        }
    }

    /// Checks that `matches_pattern` is symmetric, as the C++ test does.
    fn matches(a: &NetworkTypePattern, b: &NetworkTypePattern) -> bool {
        assert_eq!(a.matches_pattern(b), b.matches_pattern(a));
        a.matches_pattern(b)
    }

    #[test]
    fn matches_type() {
        let p = patterns();
        // Mobile contains Cellular and Tether.
        assert!(p.mobile.matches_type(TYPE_CELLULAR));
        assert!(p.mobile.matches_type(TYPE_TETHER));
        assert!(!p.mobile.matches_type(TYPE_WIFI));
        assert!(!p.mobile.matches_type(TYPE_ETHERNET));
        assert!(!p.mobile.matches_type(TYPE_VPN));
        // Wireless contains Wifi, Cellular and Tether.
        assert!(p.wireless.matches_type(TYPE_WIFI));
        assert!(p.wireless.matches_type(TYPE_CELLULAR));
        assert!(p.wireless.matches_type(TYPE_TETHER));
        assert!(!p.wireless.matches_type(TYPE_ETHERNET));
        assert!(!p.wireless.matches_type(TYPE_VPN));
        // Physical excludes Tether and VPN.
        assert!(p.physical.matches_type(TYPE_CELLULAR));
        assert!(p.physical.matches_type(TYPE_WIFI));
        assert!(p.physical.matches_type(TYPE_ETHERNET));
        assert!(!p.physical.matches_type(TYPE_TETHER));
        assert!(!p.physical.matches_type(TYPE_VPN));
        // Non-virtual contains everything except VPN.
        assert!(p.non_virtual.matches_type(TYPE_CELLULAR));
        assert!(p.non_virtual.matches_type(TYPE_WIFI));
        assert!(p.non_virtual.matches_type(TYPE_ETHERNET));
        assert!(p.non_virtual.matches_type(TYPE_TETHER));
        assert!(!p.non_virtual.matches_type(TYPE_VPN));
    }

    #[test]
    fn empty_type_matches_nothing() {
        assert!(!NetworkTypePattern::default_pattern().matches_type(""));
    }

    #[test]
    fn matches_pattern() {
        let p = patterns();
        // Each pair of {Mobile, Wireless, Cellular} is matching.
        assert!(matches(&p.mobile, &p.mobile));
        assert!(matches(&p.wireless, &p.wireless));
        assert!(matches(&p.cellular, &p.cellular));
        assert!(matches(&p.mobile, &p.wireless));
        assert!(matches(&p.mobile, &p.cellular));
        assert!(matches(&p.wireless, &p.cellular));
        // Cellular matches NonVirtual. NonVirtual matches Ethernet. But Cellular
        // does not match Ethernet.
        assert!(matches(&p.cellular, &p.non_virtual));
        assert!(matches(&p.non_virtual, &p.ethernet));
        assert!(!matches(&p.cellular, &p.ethernet));
        assert!(matches(&p.tether, &p.wireless));
        assert!(matches(&p.tether, &p.non_virtual));
        // Default matches anything.
        assert!(matches(&p.default, &p.default));
        assert!(matches(&p.default, &p.non_virtual));
        assert!(matches(&p.default, &p.cellular));
    }

    #[test]
    fn equals() {
        let p = patterns();
        assert!(p.mobile.equals(&p.mobile));
        assert!(!p.mobile.equals(&p.cellular));
        assert!(!p.cellular.equals(&p.mobile));
    }

    #[test]
    fn primitive() {
        let primitive_cellular = NetworkTypePattern::primitive(TYPE_CELLULAR);
        let p = patterns();
        assert!(p.cellular.equals(&primitive_cellular));
        assert!(primitive_cellular.equals(&p.cellular));
        let primitive_wifi = NetworkTypePattern::primitive(TYPE_WIFI);
        assert!(p.wifi.equals(&primitive_wifi));
        assert!(primitive_wifi.equals(&p.wifi));
    }

    #[test]
    fn or() {
        let p = patterns();
        let compound = p.wifi | p.cellular;
        assert!(p.cellular.matches_pattern(&compound));
        assert!(p.wifi.matches_pattern(&compound));
        assert!(!p.ethernet.matches_pattern(&compound));
    }

    #[test]
    fn to_debug_string() {
        let p = patterns();
        assert_eq!(p.default.to_debug_string(), "PatternDefault");
        assert_eq!(p.wireless.to_debug_string(), "PatternWireless");
        assert_eq!(p.mobile.to_debug_string(), "PatternMobile");
        assert_eq!(p.non_virtual.to_debug_string(), "PatternNonVirtual");
        assert_eq!(p.ethernet.to_debug_string(), TYPE_ETHERNET);
        assert_eq!(p.cellular.to_debug_string(), TYPE_CELLULAR);
        assert_eq!(p.tether.to_debug_string(), TYPE_TETHER);
        assert_eq!(p.wifi.to_debug_string(), TYPE_WIFI);
        assert_eq!(p.vpn.to_debug_string(), TYPE_VPN);
    }
}
