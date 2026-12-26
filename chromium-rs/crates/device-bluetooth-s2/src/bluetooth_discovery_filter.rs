// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/bluetooth_discovery_filter.h` and `.cc`.
//!
//! The C++ `base::flat_set` values are sorted sets here, and `std::optional`
//! values are `Option`s. The C++ `DCHECK`s are left out.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use device_bluetooth_s1::bluetooth_common::BluetoothTransport;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// `BluetoothDiscoveryFilter::DeviceInfoFilter`: a set of service UUIDs and
/// a device name that a device must match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceInfoFilter {
    /// `uuids`.
    pub uuids: BTreeSet<BluetoothUuid>,
    /// `name`.
    pub name: String,
}

impl Ord for DeviceInfoFilter {
    /// `operator<`: compares the names, and then the UUID sets when the names
    /// are equal.
    fn cmp(&self, other: &Self) -> Ordering {
        self.name
            .cmp(&other.name)
            .then_with(|| self.uuids.cmp(&other.uuids))
    }
}

impl PartialOrd for DeviceInfoFilter {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `BluetoothDiscoveryFilter`: the filter that the operating system uses while
/// discovering devices.
#[derive(Debug)]
pub struct BluetoothDiscoveryFilter {
    /// `rssi_`.
    rssi: Option<i16>,
    /// `pathloss_`.
    pathloss: Option<u16>,
    /// `transport_`.
    transport: BluetoothTransport,
    /// `device_filters_`.
    device_filters: BTreeSet<DeviceInfoFilter>,
}

/// Makes a transport from its bits, as `static_cast<BluetoothTransport>` does
/// in C++. Bits that are not a transport give `Invalid`.
fn transport_from_bits(bits: u8) -> BluetoothTransport {
    match bits {
        0x01 => BluetoothTransport::Classic,
        0x02 => BluetoothTransport::Le,
        0x03 => BluetoothTransport::Dual,
        _ => BluetoothTransport::Invalid,
    }
}

impl Default for BluetoothDiscoveryFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl BluetoothDiscoveryFilter {
    /// `BluetoothDiscoveryFilter()`: the transport is `BLUETOOTH_TRANSPORT_DUAL`.
    pub fn new() -> Self {
        Self::with_transport(BluetoothTransport::Dual)
    }

    /// `BluetoothDiscoveryFilter(transport)`.
    pub fn with_transport(transport: BluetoothTransport) -> Self {
        let mut filter = Self {
            rssi: None,
            pathloss: None,
            transport: BluetoothTransport::Dual,
            device_filters: BTreeSet::new(),
        };
        filter.set_transport(transport);
        filter
    }

    /// `GetRSSI`: the RSSI, or None if it is not set.
    pub fn get_rssi(&self) -> Option<i16> {
        self.rssi
    }

    /// `SetRSSI`.
    pub fn set_rssi(&mut self, rssi: i16) {
        self.rssi = Some(rssi);
    }

    /// `GetPathloss`: the path loss, or None if it is not set.
    pub fn get_pathloss(&self) -> Option<u16> {
        self.pathloss
    }

    /// `SetPathloss`.
    pub fn set_pathloss(&mut self, pathloss: u16) {
        self.pathloss = Some(pathloss);
    }

    /// `GetTransport`.
    pub fn get_transport(&self) -> BluetoothTransport {
        self.transport
    }

    /// `SetTransport`. The C++ `DCHECK` that the transport is not invalid is
    /// left out, and the transport is set in any case.
    pub fn set_transport(&mut self, transport: BluetoothTransport) {
        self.transport = transport;
    }

    /// `GetUUIDs`: makes `out_uuids` hold every UUID of the device filters.
    pub fn get_uuids(&self, out_uuids: &mut BTreeSet<BluetoothUuid>) {
        out_uuids.clear();
        for device_filter in &self.device_filters {
            for uuid in &device_filter.uuids {
                out_uuids.insert(uuid.clone());
            }
        }
    }

    /// `AddDeviceFilter`. An equal filter that is already there is not added
    /// again.
    pub fn add_device_filter(&mut self, device_filter: &DeviceInfoFilter) {
        self.device_filters.insert(device_filter.clone());
    }

    /// `GetDeviceFilters`: the device filters, in order.
    pub fn get_device_filters(&self) -> &BTreeSet<DeviceInfoFilter> {
        &self.device_filters
    }

    /// `ClearDeviceFilters`.
    pub fn clear_device_filters(&mut self) {
        self.device_filters.clear();
    }

    /// `CopyFrom`: copies the transport, the device filters, the RSSI and the
    /// path loss of `filter`.
    pub fn copy_from(&mut self, filter: &Self) {
        self.transport = filter.transport;
        self.device_filters.clear();
        for device_filter in &filter.device_filters {
            self.add_device_filter(device_filter);
        }
        self.rssi = filter.rssi;
        self.pathloss = filter.pathloss;
    }

    /// `Merge`: the filter that matches what either filter matches. Returns
    /// None if both are None. If either filter is None or is default, the
    /// result is a default filter.
    pub fn merge(
        filter_a: Option<&BluetoothDiscoveryFilter>,
        filter_b: Option<&BluetoothDiscoveryFilter>,
    ) -> Option<Box<BluetoothDiscoveryFilter>> {
        if filter_a.is_none() && filter_b.is_none() {
            return None;
        }
        let mut result = Box::new(Self::with_transport(BluetoothTransport::Dual));
        let (filter_a, filter_b) = match (filter_a, filter_b) {
            (Some(filter_a), Some(filter_b))
                if !filter_a.is_default() && !filter_b.is_default() =>
            {
                (filter_a, filter_b)
            }
            _ => return Some(result),
        };
        // Both filters are not empty, so they must have transport set.
        result.set_transport(transport_from_bits(
            filter_a.transport as u8 | filter_b.transport as u8,
        ));
        // If both filters have UUIDs, merge them. Otherwise the UUID filter is
        // left empty.
        if !filter_a.device_filters.is_empty() && !filter_b.device_filters.is_empty() {
            for device_filter in &filter_a.device_filters {
                result.add_device_filter(device_filter);
            }
            for device_filter in &filter_b.device_filters {
                result.add_device_filter(device_filter);
            }
        }
        if (filter_a.rssi.is_some() && filter_b.pathloss.is_some())
            || (filter_a.pathloss.is_some() && filter_b.rssi.is_some())
        {
            // If both RSSI and path loss filtering are enabled in two different
            // filters, we cannot tell which filter is more generic, so the
            // merged filter has no proximity filtering.
            return Some(result);
        }
        if let (Some(rssi_a), Some(rssi_b)) = (filter_a.rssi, filter_b.rssi) {
            result.set_rssi(rssi_a.min(rssi_b));
        } else if let (Some(pathloss_a), Some(pathloss_b)) = (filter_a.pathloss, filter_b.pathloss)
        {
            result.set_pathloss(pathloss_a.max(pathloss_b));
        }
        Some(result)
    }

    /// `Equals`: whether the RSSI, the path loss, the transport and the device
    /// filters are all the same.
    pub fn equals(&self, other: &Self) -> bool {
        // Two optional values are equal when both are unset or both are set
        // to the same value, which is what the C++ checks compare.
        self.rssi == other.rssi
            && self.pathloss == other.pathloss
            && self.transport == other.transport
            && self.device_filters == other.device_filters
    }

    /// `IsDefault`: whether no field is set, and the transport is dual.
    pub fn is_default(&self) -> bool {
        !(self.rssi.is_some()
            || self.pathloss.is_some()
            || !self.device_filters.is_empty()
            || self.transport != BluetoothTransport::Dual)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uuid(text: &str) -> BluetoothUuid {
        BluetoothUuid::new(text)
    }

    fn uuid_set(uuids: &[&str]) -> BTreeSet<BluetoothUuid> {
        uuids.iter().map(|text| uuid(text)).collect()
    }

    fn filter_with_uuids(uuids: &[&str]) -> DeviceInfoFilter {
        DeviceInfoFilter {
            uuids: uuid_set(uuids),
            name: String::new(),
        }
    }

    #[test]
    fn equal() {
        let mut df1 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Classic);
        df1.set_rssi(-65);
        df1.add_device_filter(&filter_with_uuids(&["1020", "1027"]));
        df1.add_device_filter(&filter_with_uuids(&["1003"]));

        let mut df2 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Classic);
        df2.set_rssi(-65);
        df2.add_device_filter(&filter_with_uuids(&["1020", "1027"]));
        df2.add_device_filter(&filter_with_uuids(&["1004"]));

        // uuids are not same, so should fail
        assert!(!df1.equals(&df2));

        // make filters equal
        df1.add_device_filter(&filter_with_uuids(&["1004"]));
        df2.add_device_filter(&filter_with_uuids(&["1003"]));
        assert!(df1.equals(&df2));

        // now transport don't match
        df1.set_transport(BluetoothTransport::Le);
        assert!(!df1.equals(&df2));

        // now everything is back matching
        df1.set_transport(BluetoothTransport::Classic);
        assert!(df1.equals(&df2));

        // now rssi don't match
        df1.set_rssi(-30);
        assert!(!df1.equals(&df2));

        // set RSSIs to be the same and confirm that
        // the filters match to prepare for next test
        df2.set_rssi(-30);
        assert!(df1.equals(&df2));

        // add filters with the same uuid but different names
        df1.add_device_filter(&filter_with_uuids(&["1019"]));
        df2.add_device_filter(&DeviceInfoFilter {
            uuids: uuid_set(&["1019"]),
            name: "device 1019".to_string(),
        });

        // with different names the filters should not be the same
        assert!(!df1.equals(&df2));

        let mut df3 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Classic);
        df3.set_pathloss(45);
        df3.add_device_filter(&filter_with_uuids(&["1020", "1027"]));
        df3.add_device_filter(&filter_with_uuids(&["1003"]));
        df3.add_device_filter(&filter_with_uuids(&["1004"]));

        // Having Pathloss and RSSI set in two different filter makes them unequal.
        assert!(!df1.equals(&df3));
    }

    #[test]
    fn copy_from() {
        let mut df1 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Classic);
        df1.set_rssi(-65);
        df1.add_device_filter(&filter_with_uuids(&["1020", "1027"]));
        df1.add_device_filter(&filter_with_uuids(&["1003"]));

        let mut df2 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Classic);
        df2.copy_from(&df1);

        // make sure all properties were copied
        assert_eq!(df2.get_rssi(), Some(-65));
        assert_eq!(df2.get_transport(), BluetoothTransport::Classic);
        let mut out_uuids = BTreeSet::new();
        df2.get_uuids(&mut out_uuids);
        assert!(out_uuids.contains(&uuid("1020")));
        assert!(out_uuids.contains(&uuid("1027")));
        assert!(out_uuids.contains(&uuid("1003")));
    }

    #[test]
    fn merge_uuids() {
        let mut df1 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Le);
        df1.add_device_filter(&filter_with_uuids(&["1020", "1027"]));
        df1.add_device_filter(&filter_with_uuids(&["1003"]));

        let mut df2 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Le);
        df2.add_device_filter(&filter_with_uuids(&["1020", "1027"]));
        df2.add_device_filter(&filter_with_uuids(&["1004"]));

        let df3 = BluetoothDiscoveryFilter::merge(Some(&df1), Some(&df2))
            .expect("two filters merge to a filter");
        // df3 should contain all uuids from df1 and df2
        let mut out_uuids = BTreeSet::new();
        df3.get_uuids(&mut out_uuids);
        assert!(out_uuids.contains(&uuid("1020")));
        assert!(out_uuids.contains(&uuid("1003")));
        assert!(out_uuids.contains(&uuid("1004")));

        // Merging with empty filter would return empty filter
        let df3 = BluetoothDiscoveryFilter::merge(Some(&df1), None)
            .expect("one filter and no filter merge to a filter");
        df3.get_uuids(&mut out_uuids);
        assert_eq!(out_uuids.len(), 0);
        assert!(df3.is_default());
    }

    #[test]
    fn merge_proximity() {
        let mut df1 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Le);
        df1.set_rssi(-50);
        let mut df2 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Le);
        df2.set_rssi(-70);
        let mut df3 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Le);
        df3.set_pathloss(70);
        let mut df4 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Le);
        df4.set_pathloss(20);

        let result = BluetoothDiscoveryFilter::merge(Some(&df1), Some(&df2))
            .expect("two filters merge to a filter");
        // Merging RSSI should return smaller of both values
        assert_eq!(result.get_rssi(), Some(-70));

        // Merging RSSI with Pathloss should clear proximity
        let result = BluetoothDiscoveryFilter::merge(Some(&df1), Some(&df3))
            .expect("two filters merge to a filter");
        assert_eq!(result.get_rssi(), None);
        assert_eq!(result.get_pathloss(), None);

        // Merging Pathloss should return bigger of both values
        let result = BluetoothDiscoveryFilter::merge(Some(&df3), Some(&df4))
            .expect("two filters merge to a filter");
        assert_eq!(result.get_pathloss(), Some(70));
    }

    #[test]
    fn merge_transport() {
        let df1 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Classic);
        let df2 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Le);
        let df3 = BluetoothDiscoveryFilter::with_transport(BluetoothTransport::Dual);

        let result = BluetoothDiscoveryFilter::merge(Some(&df1), Some(&df2))
            .expect("two filters merge to a filter");
        // Merging LE and CLASSIC should result in both being set
        assert_eq!(result.get_transport(), BluetoothTransport::Dual);

        let result = BluetoothDiscoveryFilter::merge(Some(&df1), Some(&df3))
            .expect("two filters merge to a filter");
        assert_eq!(result.get_transport(), BluetoothTransport::Dual);

        // Merging with null should alway result with empty filter.
        let result = BluetoothDiscoveryFilter::merge(Some(&df1), None)
            .expect("one filter and no filter merge to a filter");
        assert!(result.is_default());
    }
}
