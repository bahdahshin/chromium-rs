// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::{with_singleton, Entry, UsbBlocklist};
use chromium_base::feature::FeatureList;
use services_webnn_s1::device_features::WEB_USB_BLOCKLIST;

/// `UsbBlocklistTest`: the fixture owns the feature list that the blocklist
/// reads, and resets the singleton when it is torn down.
struct UsbBlocklistTest {
    feature_list: FeatureList,
}

impl UsbBlocklistTest {
    fn new() -> Self {
        let mut test = Self {
            feature_list: FeatureList::default(),
        };
        test.reset_singleton();
        test
    }

    /// `SetDynamicBlocklist()`: enables the feature with `list` as its
    /// parameter, then reloads the blocklist.
    fn set_dynamic_blocklist(&mut self, list: &str) {
        self.feature_list = FeatureList::default();
        self.feature_list.set_enabled(&WEB_USB_BLOCKLIST, true);
        self.feature_list
            .set_param(&WEB_USB_BLOCKLIST, "blocklist_additions", list);
        let features = self.feature_list.clone();
        with_singleton(&features, |blocklist| {
            blocklist.reset_to_default_values_for_test(&features);
        });
    }

    fn reset_singleton(&mut self) {
        let features = FeatureList::default();
        with_singleton(&features, |blocklist| {
            blocklist.reset_to_default_values_for_test(&features);
        });
    }

    /// `list()`: runs `f` on the blocklist.
    fn with_list<R>(&self, f: impl FnOnce(&UsbBlocklist) -> R) -> R {
        with_singleton(&self.feature_list, |blocklist| f(blocklist))
    }

    fn is_excluded(&self, vendor_id: u16, product_id: u16, max_version: u16) -> bool {
        self.with_list(|list| {
            list.is_excluded(&Entry {
                vendor_id,
                product_id,
                max_version,
            })
        })
    }

    fn dynamic_count(&self) -> usize {
        self.with_list(UsbBlocklist::get_dynamic_entry_count_for_test)
    }
}

impl Drop for UsbBlocklistTest {
    /// `TearDown()`: the singleton is cleared after each test.
    fn drop(&mut self) {
        self.feature_list = FeatureList::default();
        self.reset_singleton();
    }
}

#[test]
fn basic_exclusions() {
    let mut test = UsbBlocklistTest::new();
    test.set_dynamic_blocklist("18D1:58F0:0100");
    assert!(test.is_excluded(0x18D1, 0x58F0, 0x0100));
    // An older device version is also blocked.
    assert!(test.is_excluded(0x18D1, 0x58F0, 0x0090));
    // A newer device version is not blocked.
    assert!(!test.is_excluded(0x18D1, 0x58F0, 0x0200));
    // Other devices with nearby vendor and product IDs are not blocked.
    assert!(!test.is_excluded(0x18D1, 0x58F1, 0x0100));
    assert!(!test.is_excluded(0x18D1, 0x58EF, 0x0100));
    assert!(!test.is_excluded(0x18D0, 0x58F0, 0x0100));
    assert!(!test.is_excluded(0x18D2, 0x58F0, 0x0100));
}

#[test]
fn strings_with_no_valid_entries() {
    let mut test = UsbBlocklistTest::new();
    for list in [
        "",
        "~!@#$%^&*()-_=+[]{}/*-",
        ":",
        "::",
        ",",
        ",,",
        ",::,",
        "1:2:3",
        "18D1:2:3000",
        "0000:0x00:0000",
        "0000:   0:0000",
        "000g:0000:0000",
        "\u{262f}",
    ] {
        test.set_dynamic_blocklist(list);
        assert_eq!(0, test.dynamic_count(), "list {list:?}");
    }
}

#[test]
fn strings_with_one_valid_entry() {
    let mut test = UsbBlocklistTest::new();
    test.set_dynamic_blocklist("18D1:58F0:0101");
    assert_eq!(1, test.dynamic_count());
    assert!(test.is_excluded(0x18D1, 0x58F0, 0x0101));

    test.set_dynamic_blocklist(" 18D1:58F0:0200  ");
    assert_eq!(1, test.dynamic_count());
    assert!(test.is_excluded(0x18D1, 0x58F0, 0x0200));

    test.set_dynamic_blocklist(", 18D1:58F0:0201,  ");
    assert_eq!(1, test.dynamic_count());
    assert!(test.is_excluded(0x18D1, 0x58F0, 0x0201));

    test.set_dynamic_blocklist("18D1:58F0:0202, 0000:1:0000");
    assert_eq!(1, test.dynamic_count());
    assert!(test.is_excluded(0x18D1, 0x58F0, 0x0202));
}

#[test]
fn rs_key_is_excluded() {
    let test = UsbBlocklistTest::new();
    assert!(test.is_excluded(0x1209, 0xf1d2, 0x0000));
    assert!(test.is_excluded(0x1209, 0xf1d2, 0xffff));
    assert!(!test.is_excluded(0x1209, 0x0001, 0x0100));
    // The RP2350 BOOTSEL downloader uses a separate USB identity.
    assert!(!test.is_excluded(0x2e8a, 0x000f, 0x0100));
}

#[test]
fn static_entries() {
    let test = UsbBlocklistTest::new();
    // Yubikey devices. https://crbug.com/40090685
    //
    // The specific versions of these devices that we want to block are unknown.
    // The device versions listed here are abitrary chosen to test that any device
    // will be matched.
    for product_id in [
        0x0010, 0x0018, 0x0030, 0x0110, 0x0111, 0x0112, 0x0113, 0x0114, 0x0115, 0x0116, 0x0120,
        0x0200, 0x0211, 0x0401, 0x0402, 0x0403, 0x0404, 0x0405, 0x0406, 0x0407, 0x0410,
    ] {
        assert!(
            test.is_excluded(0x1050, product_id, 0x0100),
            "{product_id:#06x}"
        );
    }
    // Check that various devices around the Yubikey range are not blocked.
    assert!(!test.is_excluded(0x104F, 0x0200, 0x0100));
    assert!(!test.is_excluded(0x1051, 0x0200, 0x0100));
}
