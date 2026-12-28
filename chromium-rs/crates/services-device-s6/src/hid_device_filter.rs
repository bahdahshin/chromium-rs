// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/hid/hid_device_filter.h` and `.cc`.

use chromium_mojom::services::device::public::mojom::hid::HidDeviceInfo;

/// `device::HidDeviceFilter`. Each field is set only by its `set_*` method;
/// the C++ keeps a separate "set" bit for each field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HidDeviceFilter {
    vendor_id: Option<u16>,
    product_id: Option<u16>,
    usage_page: Option<u16>,
    usage: Option<u16>,
}

impl HidDeviceFilter {
    /// `HidDeviceFilter::HidDeviceFilter()`: matches every device.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_vendor_id(&mut self, vendor_id: u16) {
        self.vendor_id = Some(vendor_id);
    }

    pub fn set_product_id(&mut self, product_id: u16) {
        self.product_id = Some(product_id);
    }

    pub fn set_usage_page(&mut self, usage_page: u16) {
        self.usage_page = Some(usage_page);
    }

    pub fn set_usage(&mut self, usage: u16) {
        self.usage = Some(usage);
    }

    /// `HidDeviceFilter::Matches`.
    pub fn matches(&self, device_info: &HidDeviceInfo) -> bool {
        if let Some(vendor_id) = self.vendor_id {
            if device_info.vendor_id != vendor_id {
                return false;
            }
            if let Some(product_id) = self.product_id {
                if device_info.product_id != product_id {
                    return false;
                }
            }
        }

        if let Some(usage_page) = self.usage_page {
            // At least one top-level collection must match. Every collection is
            // checked, as in the C++, and a match on usage needs the usage too.
            let mut found_matching_collection = false;
            for collection in &device_info.collections {
                if collection.usage.usage_page != usage_page {
                    continue;
                }
                if let Some(usage) = self.usage {
                    if collection.usage.usage != usage {
                        continue;
                    }
                }
                found_matching_collection = true;
            }
            if !found_matching_collection {
                return false;
            }
        }

        true
    }

    /// `HidDeviceFilter::MatchesAny`: true if any filter matches. An empty list
    /// matches nothing.
    pub fn matches_any(device_info: &HidDeviceInfo, filters: &[HidDeviceFilter]) -> bool {
        filters.iter().any(|filter| filter.matches(device_info))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid_blocklist::HidBlocklist;
    use crate::hid_device_info::{BlocklistContext, HidDeviceInfo as ParsedHidDeviceInfo};
    use crate::test_report_descriptors as descriptors;
    use chromium_base::command_line::CommandLine;
    use chromium_base::feature::FeatureList;
    use chromium_base::token::Random;
    use chromium_mojom::services::device::public::mojom::hid::HidBusType;

    /// A random source with a fixed value, for the GUID.
    struct TestRandom;

    impl Random for TestRandom {
        fn next_u64(&self) -> u64 {
            0
        }
    }

    /// `HidDeviceInfo(kTestDeviceId, "1", 0x046d, 0xc31c, "Test Keyboard",
    /// "123ABC", USB, Keyboard())`: one top-level collection with usage page
    /// 0x01 (Generic Desktop) and usage 0x06 (Keyboard).
    fn keyboard() -> HidDeviceInfo {
        let features = FeatureList::default();
        let blocklist = HidBlocklist::new(&features);
        let command_line = CommandLine::default();
        ParsedHidDeviceInfo::from_report_descriptor(
            BlocklistContext {
                blocklist: &blocklist,
                command_line: &command_line,
                features: &features,
            },
            &TestRandom,
            "device1".to_owned(),
            "1",
            0x046d,
            0xc31c,
            "Test Keyboard",
            "123ABC",
            HidBusType::kHIDBusTypeUSB,
            descriptors::keyboard(),
            "",
        )
        .device()
        .clone()
    }

    #[test]
    fn match_any() {
        assert!(HidDeviceFilter::new().matches(&keyboard()));
    }

    #[test]
    fn match_vendor_id() {
        let mut filter = HidDeviceFilter::new();
        filter.set_vendor_id(0x046d);
        assert!(filter.matches(&keyboard()));
    }

    #[test]
    fn match_vendor_id_negative() {
        let mut filter = HidDeviceFilter::new();
        filter.set_vendor_id(0x18d1);
        assert!(!filter.matches(&keyboard()));
    }

    #[test]
    fn match_product_id() {
        let mut filter = HidDeviceFilter::new();
        filter.set_vendor_id(0x046d);
        filter.set_product_id(0xc31c);
        assert!(filter.matches(&keyboard()));
    }

    #[test]
    fn match_product_id_negative() {
        let mut filter = HidDeviceFilter::new();
        filter.set_vendor_id(0x046d);
        filter.set_product_id(0x0801);
        assert!(!filter.matches(&keyboard()));
    }

    #[test]
    fn match_usage_page() {
        let mut filter = HidDeviceFilter::new();
        filter.set_usage_page(0x01);
        assert!(filter.matches(&keyboard()));
    }

    #[test]
    fn match_usage_page_negative() {
        let mut filter = HidDeviceFilter::new();
        filter.set_usage_page(0x08);
        assert!(!filter.matches(&keyboard()));
    }

    #[test]
    fn match_vendor_and_usage_page() {
        let mut filter = HidDeviceFilter::new();
        filter.set_vendor_id(0x046d);
        filter.set_usage_page(0x01);
        assert!(filter.matches(&keyboard()));
    }

    #[test]
    fn match_usage_and_page() {
        let mut filter = HidDeviceFilter::new();
        filter.set_usage_page(0x01);
        filter.set_usage(0x06);
        assert!(filter.matches(&keyboard()));
    }

    #[test]
    fn match_usage_and_page_negative() {
        let mut filter = HidDeviceFilter::new();
        filter.set_usage_page(0x01);
        filter.set_usage(0x02);
        assert!(!filter.matches(&keyboard()));
    }

    #[test]
    fn match_empty_filter_list_negative() {
        assert!(!HidDeviceFilter::matches_any(&keyboard(), &[]));
    }

    #[test]
    fn match_filter_list() {
        let mut filter = HidDeviceFilter::new();
        filter.set_usage_page(0x01);
        assert!(HidDeviceFilter::matches_any(&keyboard(), &[filter]));
    }

    #[test]
    fn match_filter_list_negative() {
        let mut filter = HidDeviceFilter::new();
        filter.set_usage_page(0x08);
        assert!(!HidDeviceFilter::matches_any(&keyboard(), &[filter]));
    }
}
