// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/hid/hid_device_info.h` and `.cc`.
//!
//! `HidDeviceInfo` is reference counted in C++. Here the callers hold it in an
//! `Rc` or `Arc`. The C++ calls `base::Uuid::GenerateRandomV4()` for the GUID,
//! which takes the random source as a parameter here. The C++ global blocklist
//! and feature list are passed in as parameters too.

use std::collections::BTreeSet;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::token::Random;
use chromium_mojom::services::device::public::mojom::hid::{
    HidBusType, HidCollectionInfo, HidDeviceInfo as MojomHidDeviceInfo,
};
use services_device_s5::hid_report_descriptor::HidReportDescriptor;

use crate::hid_blocklist::{HidBlocklist, ReportType};

/// `HidPlatformDeviceId`. On Linux this is `std::string`.
pub type HidPlatformDeviceId = String;

/// `HidDeviceInfo::PlatformDeviceIdEntry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformDeviceIdEntry {
    /// Sorted and without duplicates, as the C++ `base::flat_set`.
    pub report_ids: BTreeSet<u8>,
    pub platform_device_id: HidPlatformDeviceId,
}

impl PlatformDeviceIdEntry {
    /// `PlatformDeviceIdEntry(base::flat_set<uint8_t>, HidPlatformDeviceId)`.
    pub fn new(
        report_ids: impl IntoIterator<Item = u8>,
        platform_device_id: HidPlatformDeviceId,
    ) -> Self {
        Self {
            report_ids: report_ids.into_iter().collect(),
            platform_device_id,
        }
    }
}

/// `HidDeviceInfo::PlatformDeviceIdMap`.
pub type PlatformDeviceIdMap = Vec<PlatformDeviceIdEntry>;

/// The arguments that the C++ `HidDeviceInfo` constructors read from the global
/// blocklist, the feature list and the command line.
#[derive(Clone, Copy)]
pub struct BlocklistContext<'a> {
    pub blocklist: &'a HidBlocklist,
    pub command_line: &'a CommandLine,
    pub features: &'a FeatureList,
}

/// A random version 4 UUID in lower case, as `base::Uuid::GenerateRandomV4()
/// .AsLowercaseString()`.
fn generate_random_v4_uuid(random: &dyn Random) -> String {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&random.next_u64().to_le_bytes());
    bytes[8..].copy_from_slice(&random.next_u64().to_le_bytes());
    // Version 4, and the RFC 4122 variant.
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// `device::HidDeviceInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HidDeviceInfo {
    platform_device_id_map: PlatformDeviceIdMap,
    /// On platforms where the system splits top-level collections into separate
    /// logical devices, this identifies the HID interface. `None` if the system
    /// does not split them.
    interface_id: Option<String>,
    device: MojomHidDeviceInfo,
}

impl HidDeviceInfo {
    /// `HidDeviceInfo(platform_device_id, physical_device_id, vendor_id,
    /// product_id, product_name, serial_number, bus_type, report_descriptor,
    /// device_node)`. The report descriptor is parsed here.
    #[allow(clippy::too_many_arguments)]
    pub fn from_report_descriptor(
        ctx: BlocklistContext<'_>,
        random: &dyn Random,
        platform_device_id: HidPlatformDeviceId,
        physical_device_id: &str,
        vendor_id: u16,
        product_id: u16,
        product_name: &str,
        serial_number: &str,
        bus_type: HidBusType,
        report_descriptor: &[u8],
        device_node: &str,
    ) -> Self {
        let descriptor_parser = HidReportDescriptor::new(report_descriptor);
        let details = descriptor_parser.get_details();
        let collections = details.top_level_collections;
        let has_report_id = details.has_report_id;

        let protected = |report_type| {
            ctx.blocklist.get_protected_report_ids(
                ctx.command_line,
                ctx.features,
                report_type,
                vendor_id,
                product_id,
                &collections,
            )
        };
        let protected_input_report_ids = protected(ReportType::Input);
        let protected_output_report_ids = protected(ReportType::Output);
        let protected_feature_report_ids = protected(ReportType::Feature);
        let is_excluded_by_blocklist =
            ctx.blocklist
                .is_vendor_product_blocked(ctx.command_line, vendor_id, product_id);

        let report_ids: Vec<u8> = if has_report_id {
            collections
                .iter()
                .flat_map(|collection| collection.report_ids.iter().copied())
                .collect()
        } else {
            vec![0]
        };

        let platform_device_id_map =
            vec![PlatformDeviceIdEntry::new(report_ids, platform_device_id)];
        let device = MojomHidDeviceInfo {
            guid: generate_random_v4_uuid(random),
            physical_device_id: physical_device_id.to_owned(),
            vendor_id,
            product_id,
            product_name: product_name.to_owned(),
            serial_number: serial_number.to_owned(),
            bus_type,
            report_descriptor: report_descriptor.to_vec(),
            collections,
            has_report_id,
            max_input_report_size: details.max_input_report_bytes as u64,
            max_output_report_size: details.max_output_report_bytes as u64,
            max_feature_report_size: details.max_feature_report_bytes as u64,
            device_node: device_node.to_owned(),
            protected_input_report_ids: Some(protected_input_report_ids),
            protected_output_report_ids: Some(protected_output_report_ids),
            protected_feature_report_ids: Some(protected_feature_report_ids),
            is_excluded_by_blocklist,
        };
        Self {
            platform_device_id_map,
            interface_id: None,
            device,
        }
    }

    /// `HidDeviceInfo(platform_device_id, physical_device_id, interface_id,
    /// vendor_id, product_id, product_name, serial_number, bus_type, collection,
    /// max_input_report_size, max_output_report_size, max_feature_report_size)`.
    #[allow(clippy::too_many_arguments)]
    pub fn from_collection(
        ctx: BlocklistContext<'_>,
        random: &dyn Random,
        platform_device_id: HidPlatformDeviceId,
        physical_device_id: &str,
        interface_id: &str,
        vendor_id: u16,
        product_id: u16,
        product_name: &str,
        serial_number: &str,
        bus_type: HidBusType,
        collection: HidCollectionInfo,
        max_input_report_size: usize,
        max_output_report_size: usize,
        max_feature_report_size: usize,
    ) -> Self {
        let has_report_id = !collection.report_ids.is_empty();
        let platform_device_id_map = if has_report_id {
            vec![PlatformDeviceIdEntry::new(
                collection.report_ids.iter().copied(),
                platform_device_id,
            )]
        } else {
            vec![PlatformDeviceIdEntry::new([0u8], platform_device_id)]
        };

        let collections = vec![collection];
        let protected = |report_type| {
            ctx.blocklist.get_protected_report_ids(
                ctx.command_line,
                ctx.features,
                report_type,
                vendor_id,
                product_id,
                &collections,
            )
        };
        let protected_input_report_ids = protected(ReportType::Input);
        let protected_output_report_ids = protected(ReportType::Output);
        let protected_feature_report_ids = protected(ReportType::Feature);
        let is_excluded_by_blocklist =
            ctx.blocklist
                .is_vendor_product_blocked(ctx.command_line, vendor_id, product_id);

        let device = MojomHidDeviceInfo {
            guid: generate_random_v4_uuid(random),
            physical_device_id: physical_device_id.to_owned(),
            vendor_id,
            product_id,
            product_name: product_name.to_owned(),
            serial_number: serial_number.to_owned(),
            bus_type,
            report_descriptor: Vec::new(),
            collections,
            has_report_id,
            max_input_report_size: max_input_report_size as u64,
            max_output_report_size: max_output_report_size as u64,
            max_feature_report_size: max_feature_report_size as u64,
            device_node: String::new(),
            protected_input_report_ids: Some(protected_input_report_ids),
            protected_output_report_ids: Some(protected_output_report_ids),
            protected_feature_report_ids: Some(protected_feature_report_ids),
            is_excluded_by_blocklist,
        };
        Self {
            platform_device_id_map,
            interface_id: Some(interface_id.to_owned()),
            device,
        }
    }

    /// `HidDeviceInfo::device()`: the mojom form.
    pub fn device(&self) -> &MojomHidDeviceInfo {
        &self.device
    }

    /// `HidDeviceInfo::device_guid()`.
    pub fn device_guid(&self) -> &str {
        &self.device.guid
    }

    pub fn platform_device_id_map(&self) -> &PlatformDeviceIdMap {
        &self.platform_device_id_map
    }

    pub fn interface_id(&self) -> Option<&str> {
        self.interface_id.as_deref()
    }

    pub fn physical_device_id(&self) -> &str {
        &self.device.physical_device_id
    }

    pub fn vendor_id(&self) -> u16 {
        self.device.vendor_id
    }

    pub fn product_id(&self) -> u16 {
        self.device.product_id
    }

    pub fn product_name(&self) -> &str {
        &self.device.product_name
    }

    pub fn serial_number(&self) -> &str {
        &self.device.serial_number
    }

    pub fn bus_type(&self) -> HidBusType {
        self.device.bus_type
    }

    /// Top-level collections.
    pub fn collections(&self) -> &[HidCollectionInfo] {
        &self.device.collections
    }

    pub fn has_report_id(&self) -> bool {
        self.device.has_report_id
    }

    pub fn max_input_report_size(&self) -> u64 {
        self.device.max_input_report_size
    }

    pub fn max_output_report_size(&self) -> u64 {
        self.device.max_output_report_size
    }

    pub fn max_feature_report_size(&self) -> u64 {
        self.device.max_feature_report_size
    }

    /// The raw report descriptor. Empty when the device was made from one
    /// collection.
    pub fn report_descriptor(&self) -> &[u8] {
        &self.device.report_descriptor
    }

    pub fn device_node(&self) -> &str {
        &self.device.device_node
    }

    /// `HidDeviceInfo::AppendDeviceInfo`: merges `other` into this device. Both
    /// must be on the same HID interface. The C++ `DCHECK`s become
    /// `debug_assert`s, and the release build merges as the C++ does.
    pub fn append_device_info(&mut self, ctx: BlocklistContext<'_>, other: &HidDeviceInfo) {
        // Check that `other` has an interface ID and it matches ours.
        debug_assert!(self.interface_id.is_some());
        debug_assert!(other.interface_id.is_some());
        debug_assert_eq!(self.interface_id, other.interface_id);

        // Check that the device-level properties are identical.
        debug_assert_eq!(self.device.physical_device_id, other.physical_device_id());
        debug_assert_eq!(self.device.vendor_id, other.vendor_id());
        debug_assert_eq!(self.device.product_id, other.product_id());
        debug_assert_eq!(self.device.product_name, other.product_name());
        debug_assert_eq!(self.device.serial_number, other.serial_number());
        debug_assert_eq!(self.device.bus_type, other.bus_type());

        // Append the collections of `other`.
        self.device
            .collections
            .extend(other.collections().iter().cloned());

        // Append the platform device IDs of `other`.
        self.platform_device_id_map
            .extend(other.platform_device_id_map().iter().cloned());

        // Update the maximum report sizes.
        self.device.max_input_report_size = self
            .device
            .max_input_report_size
            .max(other.max_input_report_size());
        self.device.max_output_report_size = self
            .device
            .max_output_report_size
            .max(other.max_output_report_size());
        self.device.max_feature_report_size = self
            .device
            .max_feature_report_size
            .max(other.max_feature_report_size());

        // Update the protected report IDs and the blocklist state.
        let (vendor_id, product_id) = (self.device.vendor_id, self.device.product_id);
        let protected = |report_type| {
            ctx.blocklist.get_protected_report_ids(
                ctx.command_line,
                ctx.features,
                report_type,
                vendor_id,
                product_id,
                &self.device.collections,
            )
        };
        self.device.protected_input_report_ids = Some(protected(ReportType::Input));
        self.device.protected_output_report_ids = Some(protected(ReportType::Output));
        self.device.protected_feature_report_ids = Some(protected(ReportType::Feature));
        self.device.is_excluded_by_blocklist =
            ctx.blocklist
                .is_vendor_product_blocked(ctx.command_line, vendor_id, product_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_report_descriptors as descriptors;
    use chromium_mojom::services::device::public::mojom::hid::{
        kPageFido, kPageGenericDesktop, kPageKeyboard, kPageVendor, HidCollectionInfo,
    };
    use services_device_s2::hid_report_type::HidReportType;
    use services_device_s5::hid_report_utils::{
        find_collection_with_report, has_report_in_always_protected_collection,
        has_report_in_collection_with_usage_page,
    };

    /// A random source with a fixed value, for the GUID.
    struct TestRandom;

    impl Random for TestRandom {
        fn next_u64(&self) -> u64 {
            0x0123_4567_89ab_cdef
        }
    }

    /// `CreateHidDeviceInfo` of the C++ test: vendor 0x1234, product 0xabcd, no
    /// blocklist entries, the descriptor parsed.
    fn create_hid_device_info(report_descriptor: &[u8]) -> HidDeviceInfo {
        let features = FeatureList::default();
        let blocklist = HidBlocklist::new(&features);
        let command_line = CommandLine::default();
        HidDeviceInfo::from_report_descriptor(
            BlocklistContext {
                blocklist: &blocklist,
                command_line: &command_line,
                features: &features,
            },
            &TestRandom,
            "0".to_owned(),
            "physical-device-id",
            0x1234,
            0xabcd,
            "product-name",
            "serial-number",
            HidBusType::kHIDBusTypeUSB,
            report_descriptor,
            "",
        )
    }

    /// The top-level collection with `usage` in `device`.
    fn collection_with_usage(device: &HidDeviceInfo, usage: u16) -> &HidCollectionInfo {
        device
            .collections()
            .iter()
            .find(|collection| collection.usage.usage == usage)
            .expect("the device has a collection with this usage")
    }

    /// Whether `find_collection_with_report` returns `expected` itself.
    fn finds_collection(
        device: &HidDeviceInfo,
        report_id: u8,
        report_type: HidReportType,
        expected: &HidCollectionInfo,
    ) -> bool {
        find_collection_with_report(device.device(), report_id, report_type)
            .is_some_and(|found| std::ptr::eq(found, expected))
    }

    fn sorted(mut ids: Vec<u8>) -> Vec<u8> {
        ids.sort_unstable();
        ids
    }

    /// `HidDeviceInfoTest.FindCollectionWithReport_MultipleCollections`.
    #[test]
    fn find_collection_with_report_multiple_collections() {
        // The device has 8 reports (4 input, 4 output) spread over 3 top-level
        // collections.
        let device = create_hid_device_info(descriptors::logitech_unifying_receiver());
        assert!(device.has_report_id());
        assert_eq!(device.collections().len(), 3);
        for collection in device.collections() {
            assert_eq!(collection.usage.usage_page, kPageVendor);
        }
        let collection1 = collection_with_usage(&device, 1);
        let collection2 = collection_with_usage(&device, 2);
        let collection4 = collection_with_usage(&device, 4);

        assert_eq!(collection1.report_ids, vec![0x10]);
        assert_eq!(collection1.input_reports.len(), 1);
        assert_eq!(collection1.input_reports[0].report_id, 0x10);
        assert_eq!(collection1.output_reports.len(), 1);
        assert_eq!(collection1.output_reports[0].report_id, 0x10);
        assert!(collection1.feature_reports.is_empty());

        assert_eq!(collection2.report_ids, vec![0x11]);
        assert_eq!(collection2.input_reports.len(), 1);
        assert_eq!(collection2.input_reports[0].report_id, 0x11);
        assert_eq!(collection2.output_reports.len(), 1);
        assert_eq!(collection2.output_reports[0].report_id, 0x11);
        assert!(collection2.feature_reports.is_empty());

        assert_eq!(sorted(collection4.report_ids.clone()), vec![0x20, 0x21]);
        let input_ids: Vec<u8> = collection4
            .input_reports
            .iter()
            .map(|report| report.report_id)
            .collect();
        assert_eq!(sorted(input_ids), vec![0x20, 0x21]);
        let output_ids: Vec<u8> = collection4
            .output_reports
            .iter()
            .map(|report| report.report_id)
            .collect();
        assert_eq!(sorted(output_ids), vec![0x20, 0x21]);
        assert!(collection4.feature_reports.is_empty());

        // Ensure the correct collection is returned for each report.
        assert!(finds_collection(
            &device,
            0x10,
            HidReportType::Input,
            collection1
        ));
        assert!(finds_collection(
            &device,
            0x10,
            HidReportType::Output,
            collection1
        ));
        assert!(finds_collection(
            &device,
            0x11,
            HidReportType::Input,
            collection2
        ));
        assert!(finds_collection(
            &device,
            0x11,
            HidReportType::Output,
            collection2
        ));
        for report_id in [0x20, 0x21] {
            assert!(finds_collection(
                &device,
                report_id,
                HidReportType::Input,
                collection4
            ));
            assert!(finds_collection(
                &device,
                report_id,
                HidReportType::Output,
                collection4
            ));
        }

        // Zero is not a valid report ID. Ensure no collection info is returned.
        for report_type in [
            HidReportType::Input,
            HidReportType::Output,
            HidReportType::Feature,
        ] {
            assert!(find_collection_with_report(device.device(), 0, report_type).is_none());
        }

        // Ensure no collection is returned for reports not supported by the device.
        for (report_id, report_type) in [
            (0x10, HidReportType::Feature),
            (0x11, HidReportType::Feature),
            (0x20, HidReportType::Feature),
            (0x21, HidReportType::Feature),
            (0x30, HidReportType::Input),
            (0x30, HidReportType::Output),
            (0x30, HidReportType::Feature),
        ] {
            assert!(find_collection_with_report(device.device(), report_id, report_type).is_none());
        }
    }

    /// `HidDeviceInfoTest.FindCollectionWithReport_SameReportId`.
    #[test]
    fn find_collection_with_report_same_report_id() {
        // The device has 6 reports (1 input, 1 output, 4 feature). The input
        // report, output report, and first feature report share the same ID.
        let device = create_hid_device_info(descriptors::sony_dualshock3_usb());
        assert!(device.has_report_id());
        assert_eq!(device.collections().len(), 1);
        let collection = &device.collections()[0];
        assert!(!collection.report_ids.is_empty());
        assert_eq!(collection.input_reports.len(), 1);
        assert_eq!(collection.input_reports[0].report_id, 0x01);
        assert_eq!(collection.output_reports.len(), 1);
        assert_eq!(collection.output_reports[0].report_id, 0x01);
        assert_eq!(collection.feature_reports.len(), 4);
        let feature_ids: Vec<u8> = collection
            .feature_reports
            .iter()
            .map(|report| report.report_id)
            .collect();
        assert_eq!(sorted(feature_ids), vec![0x01, 0x02, 0xee, 0xef]);

        // Ensure the correct collection is returned for each report.
        assert!(finds_collection(
            &device,
            0x01,
            HidReportType::Input,
            collection
        ));
        assert!(finds_collection(
            &device,
            0x01,
            HidReportType::Output,
            collection
        ));
        assert!(finds_collection(
            &device,
            0x01,
            HidReportType::Feature,
            collection
        ));
        assert!(finds_collection(
            &device,
            0x02,
            HidReportType::Feature,
            collection
        ));
        assert!(finds_collection(
            &device,
            0xee,
            HidReportType::Feature,
            collection
        ));
        assert!(finds_collection(
            &device,
            0xef,
            HidReportType::Feature,
            collection
        ));

        // Zero is not a valid report ID. Ensure no collection info is returned.
        for report_type in [
            HidReportType::Input,
            HidReportType::Output,
            HidReportType::Feature,
        ] {
            assert!(find_collection_with_report(device.device(), 0, report_type).is_none());
        }

        // Ensure no collection is returned for reports not supported by the device.
        for (report_id, report_type) in [
            (0x02, HidReportType::Input),
            (0x02, HidReportType::Output),
            (0x03, HidReportType::Feature),
        ] {
            assert!(find_collection_with_report(device.device(), report_id, report_type).is_none());
        }
    }

    /// `HidDeviceInfoTest.FindCollectionWithReport_NoReportIds`.
    #[test]
    fn find_collection_with_report_no_report_ids() {
        // The device has 2 reports (1 input, 1 output) and does not use report
        // IDs.
        let device = create_hid_device_info(descriptors::fido_u2f_hid());
        assert!(!device.has_report_id());
        assert_eq!(device.collections().len(), 1);
        let collection = &device.collections()[0];
        assert!(collection.report_ids.is_empty());
        assert_eq!(collection.input_reports.len(), 1);
        assert_eq!(collection.input_reports[0].report_id, 0);
        assert_eq!(collection.output_reports.len(), 1);
        assert_eq!(collection.output_reports[0].report_id, 0);
        assert!(collection.feature_reports.is_empty());

        // Ensure the correct collection is returned for each report.
        assert!(finds_collection(
            &device,
            0,
            HidReportType::Input,
            collection
        ));
        assert!(finds_collection(
            &device,
            0,
            HidReportType::Output,
            collection
        ));

        // Ensure no collection is found containing a feature report.
        assert!(find_collection_with_report(device.device(), 0, HidReportType::Feature).is_none());

        // No collections should be found for any non-zero report ID.
        for report_id in 0x01..=0xff {
            for report_type in [
                HidReportType::Input,
                HidReportType::Output,
                HidReportType::Feature,
            ] {
                assert!(
                    find_collection_with_report(device.device(), report_id, report_type).is_none()
                );
            }
        }
    }

    /// `HidDeviceInfoTest.ReportInNestedKeyboardCollectionIsAlwaysProtected`.
    #[test]
    fn report_in_nested_keyboard_collection_is_always_protected() {
        // A vendor-defined top-level collection containing a nested keyboard
        // collection that defines an input report.
        let device = create_hid_device_info(descriptors::vendor_with_nested_keyboard());
        assert!(device.has_report_id());
        assert_eq!(device.collections().len(), 1);
        let collection = &device.collections()[0];
        assert_eq!(collection.usage.usage_page, kPageVendor);
        assert_eq!(collection.children.len(), 1);
        assert_eq!(collection.children[0].usage.usage_page, kPageGenericDesktop);

        // The input report is in the nested keyboard collection and is always
        // protected even though the top-level collection has a vendor-defined
        // usage.
        assert!(has_report_in_always_protected_collection(
            collection,
            0x01,
            HidReportType::Input
        ));
        assert!(!has_report_in_always_protected_collection(
            collection,
            0x01,
            HidReportType::Output
        ));
    }

    /// `HidDeviceInfoTest.ReportInNestedFidoCollectionHasUsagePage`.
    #[test]
    fn report_in_nested_fido_collection_has_usage_page() {
        // A vendor-defined top-level collection containing a nested FIDO
        // collection that defines input and output reports.
        let device = create_hid_device_info(descriptors::vendor_with_nested_fido());
        assert!(device.has_report_id());
        assert_eq!(device.collections().len(), 1);
        let collection = &device.collections()[0];
        assert_eq!(collection.usage.usage_page, kPageVendor);
        assert_eq!(collection.children.len(), 1);
        assert_eq!(collection.children[0].usage.usage_page, kPageFido);

        // The reports are in the nested FIDO collection.
        assert!(has_report_in_collection_with_usage_page(
            collection,
            0x01,
            HidReportType::Input,
            kPageFido
        ));
        assert!(has_report_in_collection_with_usage_page(
            collection,
            0x01,
            HidReportType::Output,
            kPageFido
        ));

        // The reports are not in a keyboard collection.
        assert!(!has_report_in_collection_with_usage_page(
            collection,
            0x01,
            HidReportType::Input,
            kPageKeyboard
        ));

        // The reports are not always protected.
        assert!(!has_report_in_always_protected_collection(
            collection,
            0x01,
            HidReportType::Input
        ));
    }

    /// `HidDeviceInfoTest.ReportInNestedPhysicalPointerCollectionNotProtected`.
    #[test]
    fn report_in_nested_physical_pointer_collection_not_protected() {
        // A top-level joystick collection containing nested logical and
        // physical collections with the Generic Desktop Pointer usage.
        let device = create_hid_device_info(descriptors::sony_dualshock3_usb());
        assert_eq!(device.collections().len(), 1);
        let collection = &device.collections()[0];

        // The nested pointer collections are not application collections, so
        // the reports are not always protected.
        for report_type in [
            HidReportType::Input,
            HidReportType::Output,
            HidReportType::Feature,
        ] {
            assert!(!has_report_in_always_protected_collection(
                collection,
                0x01,
                report_type
            ));
        }
    }

    /// `HidDeviceInfoTest.ReportInTopLevelFidoCollection`.
    #[test]
    fn report_in_top_level_fido_collection() {
        // A single top-level FIDO collection without report IDs.
        let device = create_hid_device_info(descriptors::fido_u2f_hid());
        assert_eq!(device.collections().len(), 1);
        let collection = &device.collections()[0];

        assert!(has_report_in_collection_with_usage_page(
            collection,
            0,
            HidReportType::Input,
            kPageFido
        ));
        assert!(has_report_in_collection_with_usage_page(
            collection,
            0,
            HidReportType::Output,
            kPageFido
        ));
        assert!(!has_report_in_collection_with_usage_page(
            collection,
            0,
            HidReportType::Feature,
            kPageFido
        ));
        assert!(!has_report_in_always_protected_collection(
            collection,
            0,
            HidReportType::Input
        ));
    }
}
