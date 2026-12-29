// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/hid/hid_blocklist.h` and `.cc`.
//!
//! The C++ `HidBlocklist::Get()` is a process singleton that reads the feature
//! list and the command line when it is used. Here both are passed in
//! explicitly, and the blocklist is built from them with `HidBlocklist::new`.

use chromium_base::strings::trim_ascii_whitespace;
use std::collections::BTreeSet;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_mojom::services::device::public::mojom::hid::{
    kPageFido, HidCollectionInfo, HidReportDescription,
};
use services_device_s2::hid_switches::DISABLE_HID_BLOCKLIST;
use services_webnn_s1::device_features::{
    SECURITY_KEY_HID_INTERFACES_ARE_FIDO, WEB_HID_RECURSIVE_FILTERING,
};

/// `device::kWebHidBlocklist`, enabled by default.
pub static WEB_HID_BLOCKLIST: Feature = Feature {
    name: "WebHIDBlocklist",
    enabled_by_default: true,
};

/// `device::kWebHidBlocklistAdditions`: the "blocklist_additions" parameter of
/// `kWebHidBlocklist`, with an empty default.
pub static WEB_HID_BLOCKLIST_ADDITIONS: FeatureParam<&'static str> = FeatureParam {
    feature: &WEB_HID_BLOCKLIST,
    name: "blocklist_additions",
    default: "",
};

const VENDOR_GOOGLE: u16 = 0x18d1;
const PRODUCT_TITAN: u16 = 0x5026;

/// `HidBlocklist::ReportType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportType {
    Any,
    Input,
    Output,
    Feature,
}

/// `HidBlocklist::Entry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub has_vendor_id: bool,
    pub vendor_id: u16,
    pub has_product_id: bool,
    pub product_id: u16,
    pub has_usage_page: bool,
    pub usage_page: u16,
    pub has_usage: bool,
    pub usage: u16,
    pub has_report_id: bool,
    pub report_id: u8,
    pub report_type: ReportType,
}

impl Entry {
    /// `VENDOR_PRODUCT_RULE(vid, pid)`.
    const fn vendor_product_rule(vendor_id: u16, product_id: u16) -> Self {
        Self {
            has_vendor_id: true,
            vendor_id,
            has_product_id: true,
            product_id,
            has_usage_page: false,
            usage_page: 0,
            has_usage: false,
            usage: 0,
            has_report_id: false,
            report_id: 0,
            report_type: ReportType::Any,
        }
    }
}

/// `HidBlocklist::VendorProduct`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VendorProduct {
    pub vendor_id: u16,
    pub product_id: u16,
}

/// `kStaticEntries`, in the order of the C++.
const STATIC_ENTRIES: &[Entry] = &[
    // Block all top-level collections with the FIDO usage page.
    Entry {
        has_vendor_id: false,
        vendor_id: 0,
        has_product_id: false,
        product_id: 0,
        has_usage_page: true,
        usage_page: kPageFido,
        has_usage: false,
        usage: 0,
        has_report_id: false,
        report_id: 0,
        report_type: ReportType::Any,
    },
    // KEY-ID
    Entry::vendor_product_rule(0x096e, 0x0850),
    // Feitian devices
    Entry::vendor_product_rule(0x096e, 0x0852),
    Entry::vendor_product_rule(0x096e, 0x0853),
    Entry::vendor_product_rule(0x096e, 0x0854),
    Entry::vendor_product_rule(0x096e, 0x0856),
    Entry::vendor_product_rule(0x096e, 0x0858),
    Entry::vendor_product_rule(0x096e, 0x085a),
    Entry::vendor_product_rule(0x096e, 0x085b),
    // HyperFIDO
    Entry::vendor_product_rule(0x096e, 0x0880),
    // HID Global BlueTrust Token
    Entry::vendor_product_rule(0x09c3, 0x0023),
    // Yubikey devices
    Entry::vendor_product_rule(0x1050, 0x0010),
    Entry::vendor_product_rule(0x1050, 0x0018),
    Entry::vendor_product_rule(0x1050, 0x0030),
    Entry::vendor_product_rule(0x1050, 0x0110),
    Entry::vendor_product_rule(0x1050, 0x0111),
    Entry::vendor_product_rule(0x1050, 0x0112),
    Entry::vendor_product_rule(0x1050, 0x0113),
    Entry::vendor_product_rule(0x1050, 0x0114),
    Entry::vendor_product_rule(0x1050, 0x0115),
    Entry::vendor_product_rule(0x1050, 0x0116),
    Entry::vendor_product_rule(0x1050, 0x0120),
    Entry::vendor_product_rule(0x1050, 0x0200),
    Entry::vendor_product_rule(0x1050, 0x0211),
    Entry::vendor_product_rule(0x1050, 0x0401),
    Entry::vendor_product_rule(0x1050, 0x0402),
    Entry::vendor_product_rule(0x1050, 0x0403),
    Entry::vendor_product_rule(0x1050, 0x0404),
    Entry::vendor_product_rule(0x1050, 0x0405),
    Entry::vendor_product_rule(0x1050, 0x0406),
    Entry::vendor_product_rule(0x1050, 0x0407),
    Entry::vendor_product_rule(0x1050, 0x0410),
    // U2F Zero
    Entry::vendor_product_rule(0x10c4, 0x8acf),
    // Mooltipass Mini-BLE
    Entry::vendor_product_rule(0x1209, 0x4321),
    // Mooltipass Arduino sketch
    Entry::vendor_product_rule(0x1209, 0x4322),
    // RS-Key
    Entry::vendor_product_rule(0x1209, 0xf1d2),
    // Titan
    Entry::vendor_product_rule(VENDOR_GOOGLE, PRODUCT_TITAN),
    // VASCO
    Entry::vendor_product_rule(0x1a44, 0x00bb),
    // OnlyKey
    Entry::vendor_product_rule(0x1d50, 0x60fc),
    // Keydo AES
    Entry::vendor_product_rule(0x1e0d, 0xf1ae),
    // Neowave Keydo
    Entry::vendor_product_rule(0x1e0d, 0xf1d0),
    // Thetis
    Entry::vendor_product_rule(0x1ea8, 0xf025),
    // Nitrokey
    Entry::vendor_product_rule(0x20a0, 0x4287),
    // JaCarta
    Entry::vendor_product_rule(0x24dc, 0x0101),
    // Happlink
    Entry::vendor_product_rule(0x2581, 0xf1d0),
    // Bluink
    Entry::vendor_product_rule(0x2abe, 0x1002),
    // Feitian USB, HyperFIDO
    Entry::vendor_product_rule(0x2ccf, 0x0880),
    // Block Jabra access to certain proprietary functionality.
    Entry {
        has_vendor_id: true,
        vendor_id: 0x0b0e,
        has_product_id: false,
        product_id: 0,
        has_usage_page: true,
        usage_page: 0xff00,
        has_usage: false,
        usage: 0,
        has_report_id: true,
        report_id: 0x05,
        report_type: ReportType::Output,
    },
];

/// `kKnownSecurityKeys`.
const KNOWN_SECURITY_KEYS: &[VendorProduct] = &[VendorProduct {
    vendor_id: VENDOR_GOOGLE,
    product_id: PRODUCT_TITAN,
}];

/// `IsValidBlocklistEntry`.
fn is_valid_blocklist_entry(entry: &Entry) -> bool {
    // An entry with a product ID parameter must also specify a vendor ID.
    if !entry.has_vendor_id && entry.has_product_id {
        return false;
    }
    // An entry with a usage ID parameter must also specify a usage page.
    if !entry.has_usage_page && entry.has_usage {
        return false;
    }
    true
}

/// `GetReportsForType`. `ReportType::Any` is `NOTREACHED()` in C++, which ends
/// the process; this panics the same way.
fn reports_for_type(
    report_type: ReportType,
    collection: &HidCollectionInfo,
) -> &[HidReportDescription] {
    match report_type {
        ReportType::Input => &collection.input_reports,
        ReportType::Output => &collection.output_reports,
        ReportType::Feature => &collection.feature_reports,
        ReportType::Any => unreachable!("NOTREACHED: GetReportsForType(kReportTypeAny)"),
    }
}

/// `MatchesUsage`.
fn matches_usage(entry: &Entry, collection: &HidCollectionInfo) -> bool {
    if !entry.has_usage_page {
        return true;
    }
    if entry.usage_page != collection.usage.usage_page {
        return false;
    }
    if !entry.has_usage {
        return true;
    }
    entry.usage == collection.usage.usage
}

/// `CheckBlocklistEntry`: adds the protected report IDs of one entry to
/// `protected_ids`.
fn check_blocklist_entry(
    features: &FeatureList,
    entry: &Entry,
    report_type: ReportType,
    vendor_id: u16,
    product_id: u16,
    collections: &[HidCollectionInfo],
    protected_ids: &mut BTreeSet<u8>,
) {
    debug_assert_ne!(report_type, ReportType::Any);
    if entry.report_type != ReportType::Any && entry.report_type != report_type {
        return;
    }
    if entry.has_vendor_id {
        if entry.vendor_id != vendor_id {
            return;
        }
        if entry.has_product_id && entry.product_id != product_id {
            return;
        }
    }
    for collection in collections {
        if matches_usage(entry, collection) {
            for report in reports_for_type(report_type, collection) {
                if !entry.has_report_id || entry.report_id == report.report_id {
                    protected_ids.insert(report.report_id);
                }
            }
        }
        // A report defined in a child collection is also part of the enclosing
        // top-level collection, so usage rules also apply to the children.
        if features.is_enabled(&WEB_HID_RECURSIVE_FILTERING) {
            check_blocklist_entry(
                features,
                entry,
                report_type,
                vendor_id,
                product_id,
                &collection.children,
                protected_ids,
            );
        }
    }
}

/// `IsHexComponent`: exactly `digits` hexadecimal characters.
fn is_hex_component(text: &str, digits: usize) -> bool {
    text.len() == digits && text.bytes().all(|c| c.is_ascii_hexdigit())
}

/// `IsReportTypeComponent`: empty, or one of `I`, `O` and `F`.
fn is_report_type_component(text: &str) -> bool {
    text.is_empty() || matches!(text, "I" | "O" | "F")
}

/// `device::HidBlocklist`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HidBlocklist {
    dynamic_entries: Vec<Entry>,
}

impl HidBlocklist {
    /// `HidBlocklist::HidBlocklist()`: the static entries are always used, and
    /// the additions come from the feature parameter in `features`.
    pub fn new(features: &FeatureList) -> Self {
        let mut blocklist = Self {
            dynamic_entries: Vec::new(),
        };
        blocklist.populate_with_server_provided_values(features);
        blocklist
    }

    /// `HidBlocklist::IsVendorProductBlocked`. `command_line` is checked for the
    /// `disable-hid-blocklist` switch.
    pub fn is_vendor_product_blocked(
        &self,
        command_line: &CommandLine,
        vendor_id: u16,
        product_id: u16,
    ) -> bool {
        if command_line.has_switch(DISABLE_HID_BLOCKLIST) {
            return false;
        }
        STATIC_ENTRIES
            .iter()
            .chain(self.dynamic_entries.iter())
            .any(|entry| Self::is_vendor_product_blocked_by_entry(entry, vendor_id, product_id))
    }

    /// `HidBlocklist::IsVendorProductBlockedByEntry`.
    pub fn is_vendor_product_blocked_by_entry(
        entry: &Entry,
        vendor_id: u16,
        product_id: u16,
    ) -> bool {
        // The blocklist `entry` must match on device IDs and nothing else.
        if !entry.has_vendor_id
            || entry.has_usage_page
            || entry.has_report_id
            || entry.report_type != ReportType::Any
        {
            return false;
        }
        // If `product_id` is specified, it must match.
        if entry.has_product_id && entry.product_id != product_id {
            return false;
        }
        // `vendor_id` must match.
        entry.vendor_id == vendor_id
    }

    /// `HidBlocklist::GetProtectedReportIds`: the sorted report IDs of
    /// `report_type` that the blocklist protects for this device.
    pub fn get_protected_report_ids(
        &self,
        command_line: &CommandLine,
        features: &FeatureList,
        report_type: ReportType,
        vendor_id: u16,
        product_id: u16,
        collections: &[HidCollectionInfo],
    ) -> Vec<u8> {
        debug_assert_ne!(report_type, ReportType::Any);
        if command_line.has_switch(DISABLE_HID_BLOCKLIST) {
            return Vec::new();
        }
        let mut protected_ids = BTreeSet::new();
        for entry in STATIC_ENTRIES.iter().chain(self.dynamic_entries.iter()) {
            check_blocklist_entry(
                features,
                entry,
                report_type,
                vendor_id,
                product_id,
                collections,
                &mut protected_ids,
            );
        }
        protected_ids.into_iter().collect()
    }

    /// `HidBlocklist::IsKnownSecurityKey`. Needs the FIDO feature to be on.
    pub fn is_known_security_key(features: &FeatureList, vendor_id: u16, product_id: u16) -> bool {
        if !features.is_enabled(&SECURITY_KEY_HID_INTERFACES_ARE_FIDO) {
            return false;
        }
        // Devices in KNOWN_SECURITY_KEYS count as FIDO for the bypass, even if
        // the device has no FIDO collection.
        KNOWN_SECURITY_KEYS.contains(&VendorProduct {
            vendor_id,
            product_id,
        })
    }

    /// `HidBlocklist::GetKnownSecurityKeysForTesting`.
    pub fn known_security_keys_for_testing() -> &'static [VendorProduct] {
        KNOWN_SECURITY_KEYS
    }

    /// `HidBlocklist::GetDynamicEntryCountForTest`.
    pub fn dynamic_entry_count_for_test(&self) -> usize {
        self.dynamic_entries.len()
    }

    /// `HidBlocklist::ResetToDefaultValuesForTest`.
    pub fn reset_to_default_values_for_test(&mut self, features: &FeatureList) {
        self.dynamic_entries.clear();
        self.populate_with_server_provided_values(features);
    }

    /// `HidBlocklist::PopulateWithServerProvidedValues`. Invalid rules are
    /// skipped. A rule has six components separated by `:`.
    fn populate_with_server_provided_values(&mut self, features: &FeatureList) {
        let blocklist_string = WEB_HID_BLOCKLIST_ADDITIONS.get_string(features);
        for blocklist_rule in blocklist_string
            .split(',')
            .map(trim_ascii_whitespace)
            .filter(|rule| !rule.is_empty())
        {
            let components: Vec<&str> = blocklist_rule.split(':').collect();
            if components.len() != 6 {
                continue;
            }
            // The vendor ID, product ID, usage page, and usage must be empty or
            // 4 hexadecimal digits.
            if components[..4]
                .iter()
                .any(|c| !c.is_empty() && !is_hex_component(c, 4))
            {
                continue;
            }
            // The report ID must be empty or 2 hexadecimal digits.
            if !components[4].is_empty() && !is_hex_component(components[4], 2) {
                continue;
            }
            // The report type must be empty or one of I, O and F.
            if !is_report_type_component(components[5]) {
                continue;
            }

            let hex = |text: &str| u32::from_str_radix(text, 16).unwrap_or(0);
            let mut entry = Entry {
                has_vendor_id: false,
                vendor_id: 0,
                has_product_id: false,
                product_id: 0,
                has_usage_page: false,
                usage_page: 0,
                has_usage: false,
                usage: 0,
                has_report_id: false,
                report_id: 0,
                report_type: ReportType::Any,
            };
            if !components[0].is_empty() {
                entry.has_vendor_id = true;
                entry.vendor_id = hex(components[0]) as u16;
            }
            if !components[1].is_empty() {
                entry.has_product_id = true;
                entry.product_id = hex(components[1]) as u16;
            }
            if !components[2].is_empty() {
                entry.has_usage_page = true;
                entry.usage_page = hex(components[2]) as u16;
            }
            if !components[3].is_empty() {
                entry.has_usage = true;
                entry.usage = hex(components[3]) as u16;
            }
            if !components[4].is_empty() {
                entry.has_report_id = true;
                entry.report_id = hex(components[4]) as u8;
            }
            entry.report_type = match components[5] {
                "I" => ReportType::Input,
                "O" => ReportType::Output,
                "F" => ReportType::Feature,
                _ => ReportType::Any,
            };
            if !is_valid_blocklist_entry(&entry) {
                continue;
            }
            self.dynamic_entries.push(entry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_report_descriptors as descriptors;
    use chromium_mojom::services::device::public::mojom::hid::{
        kHIDCollectionTypeApplication, HidCollectionInfo, HidDeviceInfo as MojomHidDeviceInfo,
        HidReportDescription, HidUsageAndPage,
    };
    use services_device_s5::hid_report_descriptor::HidReportDescriptor;

    const TEST_VENDOR_ID: u16 = 0x1234;
    const TEST_PRODUCT_ID: u16 = 0x0001;
    const TEST_USAGE_PAGE: u16 = 0xff00;
    const TEST_USAGE: u16 = 0x0001;
    const NO_REPORT_ID: u8 = 0x00;
    const TEST_REPORT_ID: u8 = 0x01;

    /// The blocklist with the feature list and the command line that the C++
    /// test reads from its singleton and its `ScopedFeatureList`.
    struct TestEnv {
        features: FeatureList,
        command_line: CommandLine,
        blocklist: HidBlocklist,
    }

    impl TestEnv {
        fn new() -> Self {
            let features = FeatureList::default();
            let blocklist = HidBlocklist::new(&features);
            Self {
                features,
                command_line: CommandLine::default(),
                blocklist,
            }
        }

        /// `SetDynamicBlocklist`: sets the additions parameter and reloads the
        /// blocklist with it.
        fn set_dynamic_blocklist(&mut self, list: &str) {
            let mut features = FeatureList::default();
            features.set_enabled(&WEB_HID_BLOCKLIST, true);
            features.set_param(&WEB_HID_BLOCKLIST, WEB_HID_BLOCKLIST_ADDITIONS.name, list);
            self.blocklist.reset_to_default_values_for_test(&features);
            self.features = features;
        }

        fn protected(
            &self,
            report_type: ReportType,
            vendor_id: u16,
            product_id: u16,
            collections: &[HidCollectionInfo],
        ) -> Vec<u8> {
            self.blocklist.get_protected_report_ids(
                &self.command_line,
                &self.features,
                report_type,
                vendor_id,
                product_id,
                collections,
            )
        }

        fn is_blocked(&self, vendor_id: u16, product_id: u16) -> bool {
            self.blocklist
                .is_vendor_product_blocked(&self.command_line, vendor_id, product_id)
        }

        /// A device with `collections`, with the protected report IDs and the
        /// blocklist state set as the C++ test does.
        fn device(
            &self,
            vendor_id: u16,
            product_id: u16,
            has_report_id: bool,
            collections: Vec<HidCollectionInfo>,
        ) -> MojomHidDeviceInfo {
            let protected_input_report_ids =
                self.protected(ReportType::Input, vendor_id, product_id, &collections);
            let protected_output_report_ids =
                self.protected(ReportType::Output, vendor_id, product_id, &collections);
            let protected_feature_report_ids =
                self.protected(ReportType::Feature, vendor_id, product_id, &collections);
            MojomHidDeviceInfo {
                guid: "test-device".to_owned(),
                vendor_id,
                product_id,
                has_report_id,
                collections,
                protected_input_report_ids: Some(protected_input_report_ids),
                protected_output_report_ids: Some(protected_output_report_ids),
                protected_feature_report_ids: Some(protected_feature_report_ids),
                is_excluded_by_blocklist: self.is_blocked(vendor_id, product_id),
                ..Default::default()
            }
        }

        /// `CreateTestDeviceWithOneReport`.
        fn device_with_one_report(
            &self,
            vendor_id: u16,
            product_id: u16,
            usage_page: u16,
            usage: u16,
            report_id: u8,
            report_type: ReportType,
        ) -> MojomHidDeviceInfo {
            let has_report_id = report_id != NO_REPORT_ID;
            let mut collection = HidCollectionInfo {
                usage: HidUsageAndPage { usage, usage_page },
                collection_type: kHIDCollectionTypeApplication,
                ..Default::default()
            };
            if has_report_id {
                collection.report_ids.push(report_id);
            }
            let report = HidReportDescription {
                report_id,
                ..Default::default()
            };
            match report_type {
                ReportType::Input => collection.input_reports.push(report),
                ReportType::Output => collection.output_reports.push(report),
                ReportType::Feature => collection.feature_reports.push(report),
                ReportType::Any => {}
            }
            self.device(vendor_id, product_id, has_report_id, vec![collection])
        }

        /// `CreateTestDeviceWithMultipleCollections`: each collection has one
        /// input, one output and one feature report, with consecutive IDs.
        fn device_with_multiple_collections(
            &self,
            vendor_id: u16,
            product_id: u16,
            num_collections: usize,
        ) -> MojomHidDeviceInfo {
            let mut collections = Vec::new();
            let mut report_id = TEST_REPORT_ID;
            for usage_page in (TEST_USAGE_PAGE..).take(num_collections) {
                let mut collection = HidCollectionInfo {
                    usage: HidUsageAndPage {
                        usage: TEST_USAGE,
                        usage_page,
                    },
                    collection_type: kHIDCollectionTypeApplication,
                    ..Default::default()
                };

                collection.report_ids.push(report_id);
                collection.input_reports.push(HidReportDescription {
                    report_id,
                    ..Default::default()
                });
                report_id += 1;

                collection.report_ids.push(report_id);
                collection.output_reports.push(HidReportDescription {
                    report_id,
                    ..Default::default()
                });
                report_id += 1;

                collection.report_ids.push(report_id);
                collection.feature_reports.push(HidReportDescription {
                    report_id,
                    ..Default::default()
                });
                report_id += 1;

                collections.push(collection);
            }
            self.device(vendor_id, product_id, true, collections)
        }

        /// `CreateDeviceFromReportDescriptor`: the collections of the report
        /// descriptor, with the blocklist applied.
        fn device_from_report_descriptor(
            &self,
            vendor_id: u16,
            product_id: u16,
            report_descriptor: &[u8],
        ) -> MojomHidDeviceInfo {
            let details = HidReportDescriptor::new(report_descriptor).get_details();
            self.device(
                vendor_id,
                product_id,
                details.has_report_id,
                details.top_level_collections,
            )
        }
    }

    fn protected_input(device: &MojomHidDeviceInfo) -> Vec<u8> {
        device
            .protected_input_report_ids
            .clone()
            .expect("the protected input report IDs are set")
    }

    fn protected_output(device: &MojomHidDeviceInfo) -> Vec<u8> {
        device
            .protected_output_report_ids
            .clone()
            .expect("the protected output report IDs are set")
    }

    fn protected_feature(device: &MojomHidDeviceInfo) -> Vec<u8> {
        device
            .protected_feature_report_ids
            .clone()
            .expect("the protected feature report IDs are set")
    }

    /// `HidBlocklistTest.StringsWithNoValidEntries`.
    #[test]
    fn strings_with_no_valid_entries() {
        let mut env = TestEnv::new();
        for list in [
            "",
            "~!@#$%^&*()-_=+[]{}/*-",
            ":",
            ",",
            ",,",
            "1:2:3:4:5:I",
            "18d1:2:ff00:::",
            "0x18d1:0x0000::::",
            "0000:   0::::",
            "000g:0000::::",
            "::::255:I",
            "::::0xff:I",
            ":::::i",
            ":::::o",
            ":::::f",
            ":::::A",
            "☯",
            // Not in the C++ test: only ASCII whitespace is trimmed.
            "\u{a0}18d1:::::",
        ] {
            env.set_dynamic_blocklist(list);
            assert_eq!(env.blocklist.dynamic_entry_count_for_test(), 0, "{list}");
        }
    }

    /// `HidBlocklistTest.UnexcludedDevice`.
    #[test]
    fn unexcluded_device() {
        let env = TestEnv::new();
        let device = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device.is_excluded_by_blocklist);
        assert!(protected_input(&device).is_empty());
        assert!(protected_output(&device).is_empty());
        assert!(protected_feature(&device).is_empty());
    }

    /// `HidBlocklistTest.UnexcludedDeviceWithNoCollections`.
    #[test]
    fn unexcluded_device_with_no_collections() {
        let device = MojomHidDeviceInfo {
            guid: "test-device".to_owned(),
            vendor_id: TEST_VENDOR_ID,
            product_id: TEST_PRODUCT_ID,
            ..Default::default()
        };
        assert!(!device.is_excluded_by_blocklist);
    }

    /// `HidBlocklistTest.VendorRule`.
    #[test]
    fn vendor_rule() {
        let mut env = TestEnv::new();
        // Exclude all devices with matching vendor ID.
        env.set_dynamic_blocklist("1234:::::");

        // A device with matching vendor IDs is excluded.
        let device1 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(device1.is_excluded_by_blocklist);
        assert_eq!(protected_input(&device1), vec![TEST_REPORT_ID]);

        // A device with a different vendor ID is not excluded.
        let device2 = env.device_with_one_report(
            TEST_VENDOR_ID + 1,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device2.is_excluded_by_blocklist);
        assert!(protected_input(&device2).is_empty());
    }

    /// `HidBlocklistTest.VendorProductRule`.
    #[test]
    fn vendor_product_rule() {
        let mut env = TestEnv::new();
        // Exclude devices with matching vendor and product ID.
        env.set_dynamic_blocklist("1234:0001::::");

        // A device with matching vendor/product IDs is excluded.
        let device1 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(device1.is_excluded_by_blocklist);
        assert_eq!(protected_input(&device1), vec![TEST_REPORT_ID]);

        // A device with matching vendor ID but different product ID is not
        // excluded.
        let device2 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID + 1,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device2.is_excluded_by_blocklist);
        assert!(protected_input(&device2).is_empty());
    }

    /// `HidBlocklistTest.ExcludedDeviceAllowedWithFlag`.
    #[test]
    fn excluded_device_allowed_with_flag() {
        let mut env = TestEnv::new();
        env.command_line.append_switch(DISABLE_HID_BLOCKLIST, "");

        // Exclude devices with matching vendor and product ID.
        env.set_dynamic_blocklist("1234:0001::::");

        // A device with matching vendor/product IDs is not excluded because the
        // blocklist is disabled.
        let device = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device.is_excluded_by_blocklist);
        assert!(protected_input(&device).is_empty());
        assert!(protected_output(&device).is_empty());
        assert!(protected_feature(&device).is_empty());
    }

    /// `HidBlocklistTest.ProductRuleWithoutVendorDoesNothing`.
    #[test]
    fn product_rule_without_vendor_does_nothing() {
        let mut env = TestEnv::new();
        // An invalid rule with a product ID but no vendor ID.
        env.set_dynamic_blocklist(":0001::::");

        let device = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device.is_excluded_by_blocklist);
        assert!(protected_input(&device).is_empty());
    }

    /// `HidBlocklistTest.UsagePageRule`.
    #[test]
    fn usage_page_rule() {
        let mut env = TestEnv::new();
        // Protect reports by the usage page of the top-level collection.
        env.set_dynamic_blocklist("::ff00:::");

        let device1 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device1.is_excluded_by_blocklist);
        assert_eq!(protected_input(&device1), vec![TEST_REPORT_ID]);

        // A device with a different usage page is not excluded.
        let device2 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE + 1,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device2.is_excluded_by_blocklist);
        assert!(protected_input(&device2).is_empty());
    }

    /// `HidBlocklistTest.UsagePageAndUsageRule`.
    #[test]
    fn usage_page_and_usage_rule() {
        let mut env = TestEnv::new();
        // Protect reports by the usage page and usage ID of the top-level
        // collection.
        env.set_dynamic_blocklist("::ff00:0001::");

        let device1 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device1.is_excluded_by_blocklist);
        assert_eq!(protected_input(&device1), vec![TEST_REPORT_ID]);

        // A device with a different usage is not excluded.
        let device2 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE + 1,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device2.is_excluded_by_blocklist);
        assert!(protected_input(&device2).is_empty());
    }

    /// `HidBlocklistTest.UsageRuleWithoutUsagePageDoesNothing`.
    #[test]
    fn usage_rule_without_usage_page_does_nothing() {
        let mut env = TestEnv::new();
        // An invalid rule with a usage ID but no usage page.
        env.set_dynamic_blocklist(":::0001::");

        let device = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device.is_excluded_by_blocklist);
        assert!(protected_input(&device).is_empty());
    }

    /// `HidBlocklistTest.NonZeroReportIdRule`.
    #[test]
    fn non_zero_report_id_rule() {
        let mut env = TestEnv::new();
        // Protect reports by report ID.
        env.set_dynamic_blocklist("::::01:");

        let device1 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device1.is_excluded_by_blocklist);
        assert_eq!(protected_input(&device1), vec![TEST_REPORT_ID]);

        // A device with a different report ID is not excluded.
        let device2 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID + 1,
            ReportType::Input,
        );
        assert!(!device2.is_excluded_by_blocklist);
        assert!(protected_input(&device2).is_empty());
    }

    /// `HidBlocklistTest.ZeroReportIdRule`.
    #[test]
    fn zero_report_id_rule() {
        let mut env = TestEnv::new();
        // Protect reports from devices that do not use report IDs.
        env.set_dynamic_blocklist("::::00:");

        // A device that does not use report IDs is not excluded.
        let device1 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            NO_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device1.is_excluded_by_blocklist);
        assert_eq!(protected_input(&device1), vec![NO_REPORT_ID]);

        // A device that uses report IDs is not excluded.
        let device2 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device2.is_excluded_by_blocklist);
        assert!(protected_input(&device2).is_empty());
    }

    /// `HidBlocklistTest.ReportTypeRule`.
    #[test]
    fn report_type_rule() {
        let mut env = TestEnv::new();
        // Protect reports by report type.
        env.set_dynamic_blocklist(":::::I");

        // A device with only an input report is not excluded.
        let device1 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Input,
        );
        assert!(!device1.is_excluded_by_blocklist);
        assert_eq!(protected_input(&device1), vec![TEST_REPORT_ID]);

        // A device with an output report is not excluded.
        let device2 = env.device_with_one_report(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            TEST_USAGE_PAGE,
            TEST_USAGE,
            TEST_REPORT_ID,
            ReportType::Output,
        );
        assert!(!device2.is_excluded_by_blocklist);
        assert!(protected_output(&device2).is_empty());
    }

    /// `HidBlocklistTest.DeviceWithAnyUnprotectedReportsNotExcluded`.
    #[test]
    fn device_with_any_unprotected_reports_not_excluded() {
        let mut env = TestEnv::new();
        // Protect input report 0x01.
        env.set_dynamic_blocklist("::::01:I");

        // Six reports in two collections. One of the reports matches the
        // blocklist entry and is protected. The others are not.
        let device = env.device_with_multiple_collections(TEST_VENDOR_ID, TEST_PRODUCT_ID, 2);
        assert!(!device.is_excluded_by_blocklist);
        assert_eq!(protected_input(&device), vec![0x01]);
        assert!(protected_output(&device).is_empty());
        assert!(protected_feature(&device).is_empty());
    }

    /// `HidBlocklistTest.DeviceWithAllProtectedReportsIsNotExcluded`.
    #[test]
    fn device_with_all_protected_reports_is_not_excluded() {
        let mut env = TestEnv::new();
        // Protect six reports by report ID and report type.
        env.set_dynamic_blocklist("::::01:I, ::::02:O, ::::03:F, ::::04:I, ::::05:O, ::::06:F");

        // Six reports in two collections. All of them match the rules above.
        let device = env.device_with_multiple_collections(TEST_VENDOR_ID, TEST_PRODUCT_ID, 2);
        assert!(!device.is_excluded_by_blocklist);
        assert_eq!(protected_input(&device), vec![0x01, 0x04]);
        assert_eq!(protected_output(&device), vec![0x02, 0x05]);
        assert_eq!(protected_feature(&device), vec![0x03, 0x06]);
    }

    /// `HidBlocklistTest.UsagePageRuleAppliesToNestedCollection`.
    #[test]
    fn usage_page_rule_applies_to_nested_collection() {
        let mut env = TestEnv::new();
        // Protect reports by usage page.
        env.set_dynamic_blocklist("::ff01:::");

        // A vendor-defined top-level collection containing a child collection
        // with the protected usage page. The child defines an input report,
        // which is also part of the parent.
        let child = HidCollectionInfo {
            usage: HidUsageAndPage {
                usage: TEST_USAGE,
                usage_page: 0xff01,
            },
            collection_type: kHIDCollectionTypeApplication,
            report_ids: vec![TEST_REPORT_ID],
            input_reports: vec![HidReportDescription {
                report_id: TEST_REPORT_ID,
                ..Default::default()
            }],
            ..Default::default()
        };
        let collection = HidCollectionInfo {
            usage: HidUsageAndPage {
                usage: TEST_USAGE,
                usage_page: TEST_USAGE_PAGE,
            },
            collection_type: kHIDCollectionTypeApplication,
            report_ids: vec![TEST_REPORT_ID],
            input_reports: vec![HidReportDescription {
                report_id: TEST_REPORT_ID,
                ..Default::default()
            }],
            children: vec![child],
            ..Default::default()
        };

        // The report defined in the child collection is protected by the usage
        // page rule.
        assert_eq!(
            env.protected(
                ReportType::Input,
                TEST_VENDOR_ID,
                TEST_PRODUCT_ID,
                &[collection]
            ),
            vec![TEST_REPORT_ID]
        );
    }

    /// `HidBlocklistTest.FidoReportsInNestedCollectionAreProtected`.
    #[test]
    fn fido_reports_in_nested_collection_are_protected() {
        let env = TestEnv::new();
        // A vendor-defined top-level collection containing a nested FIDO
        // collection with input and output reports.
        let device = env.device_from_report_descriptor(
            TEST_VENDOR_ID,
            TEST_PRODUCT_ID,
            descriptors::vendor_with_nested_fido(),
        );

        // The nested FIDO reports are protected by the static blocklist.
        assert!(!device.is_excluded_by_blocklist);
        assert_eq!(protected_input(&device), vec![0x01]);
        assert_eq!(protected_output(&device), vec![0x01]);
        assert!(protected_feature(&device).is_empty());
    }

    /// `HidBlocklistTest.SpecificOutputReportIsProtected`.
    #[test]
    fn specific_output_report_is_protected() {
        let mut env = TestEnv::new();
        // Block report 0x05 from usage page 0xff00 on devices from vendor
        // 0x0b0e.
        env.set_dynamic_blocklist("0b0e::ff00::05:O");

        // A device with several reports, one of which matches the rule.
        let device =
            env.device_from_report_descriptor(0x0b0e, 0x24c9, descriptors::jabra_link380c());

        // Only the blocked report is protected.
        assert!(!device.is_excluded_by_blocklist);
        assert!(protected_input(&device).is_empty());
        assert_eq!(protected_output(&device), vec![0x05]);
        assert!(protected_feature(&device).is_empty());
    }
}
