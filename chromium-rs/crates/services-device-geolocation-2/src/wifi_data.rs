// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The Wi-Fi access points seen in one scan (`wifi_data.h`, `wifi_data.cc`).

use std::collections::BTreeMap;

use crate::types::AccessPointData;

/// All data for Wi-Fi. Access points are kept as a set ordered by MAC
/// address, as `AccessPointDataLess` orders them in C++. Two access points
/// with the same MAC address are the same element, so the first one inserted
/// is kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WifiData {
    access_point_data: BTreeMap<String, AccessPointData>,
}

impl WifiData {
    /// Adds an access point. Returns false, and keeps the old one, if an
    /// access point with the same MAC address is already there. This is the
    /// behaviour of `std::set::insert`.
    pub fn insert(&mut self, access_point: AccessPointData) -> bool {
        if self
            .access_point_data
            .contains_key(&access_point.mac_address)
        {
            return false;
        }
        self.access_point_data
            .insert(access_point.mac_address.clone(), access_point);
        true
    }

    /// The access point with this MAC address, if any.
    pub fn find(&self, mac_address: &str) -> Option<&AccessPointData> {
        self.access_point_data.get(mac_address)
    }

    /// The access points in MAC address order.
    pub fn access_points(&self) -> impl Iterator<Item = &AccessPointData> {
        self.access_point_data.values()
    }

    pub fn len(&self) -> usize {
        self.access_point_data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.access_point_data.is_empty()
    }

    /// Whether a new set of Wi-Fi data differs significantly from this one.
    /// More than 4 access points, or 50% of them, added or removed is
    /// significant.
    pub fn differs_significantly(&self, other: &WifiData) -> bool {
        const MIN_CHANGED_ACCESS_POINTS: usize = 4;
        let min_ap_count = self.len().min(other.len());
        let max_ap_count = self.len().max(other.len());
        let difference_threshold = MIN_CHANGED_ACCESS_POINTS.min(min_ap_count / 2);
        if max_ap_count > min_ap_count.saturating_add(difference_threshold) {
            return true;
        }
        // The size of the intersection of the two sets. Both sets are keyed by
        // MAC address, so a membership test here is the same as C++'s find()
        // with AccessPointDataLess.
        let num_common = self
            .access_point_data
            .keys()
            .filter(|mac| other.access_point_data.contains_key(*mac))
            .count();
        // num_common is never more than min_ap_count, since both sets have
        // unique keys.
        max_ap_count > num_common.saturating_add(difference_threshold)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wifi(macs: &[&str]) -> WifiData {
        let mut data = WifiData::default();
        for mac in macs {
            data.insert(AccessPointData {
                mac_address: (*mac).to_owned(),
                ..AccessPointData::default()
            });
        }
        data
    }

    #[test]
    fn insert_keeps_first_with_same_mac() {
        let mut data = WifiData::default();
        assert!(data.insert(AccessPointData {
            mac_address: "a".into(),
            channel: 1,
            ..AccessPointData::default()
        }));
        assert!(!data.insert(AccessPointData {
            mac_address: "a".into(),
            channel: 2,
            ..AccessPointData::default()
        }));
        assert_eq!(1, data.len());
        assert_eq!(Some(1), data.find("a").map(|ap| ap.channel));
    }

    #[test]
    fn access_points_are_in_mac_order() {
        let data = wifi(&["c", "a", "b"]);
        let macs: Vec<&str> = data
            .access_points()
            .map(|ap| ap.mac_address.as_str())
            .collect();
        assert_eq!(vec!["a", "b", "c"], macs);
    }

    #[test]
    fn small_changes_are_not_significant() {
        let base = wifi(&["a", "b", "c", "d", "e", "f", "g", "h"]);
        // Four access points added: 8 + 4 is not more than the threshold.
        let four_more = wifi(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"]);
        assert!(!base.differs_significantly(&four_more));
        // Five added: significant.
        let five_more = wifi(&[
            "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
        ]);
        assert!(base.differs_significantly(&five_more));
    }

    #[test]
    fn empty_sets() {
        assert!(!WifiData::default().differs_significantly(&WifiData::default()));
        // With no access points on one side, the threshold is zero.
        assert!(wifi(&["a"]).differs_significantly(&WifiData::default()));
    }

    #[test]
    fn replaced_access_points() {
        let base = wifi(&["a", "b", "c", "d", "e", "f", "g", "h"]);
        // Half replaced: 4 removed and 4 added is not more than the threshold.
        let half = wifi(&["q", "r", "s", "t", "e", "f", "g", "h"]);
        assert!(!base.differs_significantly(&half));
        // Five replaced: significant.
        let five = wifi(&["q", "r", "s", "t", "u", "f", "g", "h"]);
        assert!(base.differs_significantly(&five));
    }
}
