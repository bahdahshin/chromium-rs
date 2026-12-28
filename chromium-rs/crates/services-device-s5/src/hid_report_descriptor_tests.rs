// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/hid/hid_report_descriptor_unittest.cc`. The
//! fixture builds the expected collections with the same calls as the C++
//! fixture, and compares them with the collections that `HidReportDescriptor`
//! parses. The data of the device descriptors is in `test_report_descriptors`.

// The C++ tests set fields of default-constructed structs one at a time. The
// same style is kept here so that each assignment reads like the C++.
#![allow(clippy::field_reassign_with_default)]

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_mojom::services::device::public::mojom::hid as mojom;
use chromium_mojom::services::device::public::mojom::hid::{HidCollectionInfo, HidUsageAndPage};
use services_device_s2::hid_report_type::HidReportType;

use crate::hid_collection::{HidCollection, HidReport};
use crate::hid_item_state_table::{HidGlobalItemState, HidItemStateTable};
use crate::hid_report_descriptor::HidReportDescriptor;
use crate::hid_report_descriptor_item::Tag;
use crate::hid_report_item::HidReportItem;
use crate::hid_report_utils::is_always_protected;
use crate::test_report_descriptors;

// The C++ fixture takes the usage ID size from the 16-bit usage field.
const kUsageIdSizeBits: usize = 16;
const kUsageIdMask: u32 = u16::MAX as u32;

const kInput: Tag = Tag::kTagInput;
const kOutput: Tag = Tag::kTagOutput;
const kFeature: Tag = Tag::kTagFeature;

const kCollectionTypeApplication: u32 = mojom::kHIDCollectionTypeApplication;
const kCollectionTypeLogical: u32 = mojom::kHIDCollectionTypeLogical;
const kCollectionTypePhysical: u32 = mojom::kHIDCollectionTypePhysical;

/// Adds the report item to `collection` and to all its ancestors.
fn add_report_item_with_state(
    collection: &Rc<HidCollection>,
    tag: Tag,
    report_info: u32,
    state: &HidItemStateTable,
) {
    let mut current = Some(collection.clone());
    while let Some(c) = current {
        c.add_report_item(tag, report_info, state);
        current = c.get_parent();
    }
}

#[derive(Default)]
struct Fixture {
    expected_collection_infos: Vec<HidCollectionInfo>,
    expected_collections: Vec<Rc<HidCollection>>,
    report_id: u8,
    globals: HidGlobalItemState,
}

impl Fixture {
    fn state(&self) -> HidItemStateTable {
        let mut state = HidItemStateTable::new();
        state.global_stack.push(self.globals.clone());
        state.report_id = u32::from(self.report_id);
        state
    }

    // Add a top-level collection to `expected_collection_infos`.
    fn add_top_collection_info(&mut self, collection_info: HidCollectionInfo) {
        self.expected_collection_infos.push(collection_info);
    }

    // Create a new collection and append it to `expected_collections`.
    fn add_top_collection(&mut self, usage: u32, collection_type: u32) -> Rc<HidCollection> {
        let usage_page = (usage >> kUsageIdSizeBits) & kUsageIdMask;
        let usage = usage & kUsageIdMask;
        let collection = Rc::new(HidCollection::new(None, usage_page, usage, collection_type));
        self.expected_collections.push(collection.clone());
        collection
    }

    // Create a new collection as a child of `parent`.
    fn add_child(
        &mut self,
        parent: &Rc<HidCollection>,
        usage: u32,
        collection_type: u32,
    ) -> Rc<HidCollection> {
        let usage_page = (usage >> kUsageIdSizeBits) & kUsageIdMask;
        let usage = usage & kUsageIdMask;
        let child = Rc::new(HidCollection::new(
            Some(parent),
            usage_page,
            usage,
            collection_type,
        ));
        parent.add_child_for_testing(child.clone());
        child
    }

    // Set the `report_id`. Subsequent report items will be appended to the report
    // with this ID.
    fn set_report_id(&mut self, report_id: u8) {
        self.report_id = report_id;
    }

    // Set the `unit` and `unit_exponent`. Subsequent report items will inherit
    // these values.
    fn set_unit_and_unit_exponent(&mut self, unit: u32, unit_exponent: u32) {
        self.globals.unit = unit;
        self.globals.unit_exponent = unit_exponent;
    }

    // Set the logical and physical minimums and maximums.
    fn set_logical_and_physical_bounds(
        &mut self,
        logical_minimum: i32,
        logical_maximum: i32,
        physical_minimum: i32,
        physical_maximum: i32,
    ) {
        self.globals.logical_minimum = logical_minimum;
        self.globals.logical_maximum = logical_maximum;
        self.globals.physical_minimum = physical_minimum;
        self.globals.physical_maximum = physical_maximum;
    }

    // Set the `report_size` in bits, and the `report_count`.
    fn set_report_size_and_count(&mut self, report_size: u32, report_count: u32) {
        self.globals.report_size = report_size;
        self.globals.report_count = report_count;
    }

    // Add a report item with a size and count but no usage value.
    fn add_report_constant(&self, collection: &Rc<HidCollection>, tag: Tag, report_info: u32) {
        add_report_item_with_state(collection, tag, report_info, &self.state());
    }

    // Add a report item for one or more usages with the same size.
    fn add_report_item(
        &self,
        collection: &Rc<HidCollection>,
        tag: Tag,
        report_info: u32,
        usage_ids: &[u32],
    ) {
        let mut state = self.state();
        state.local.usages = usage_ids.to_vec();
        add_report_item_with_state(collection, tag, report_info, &state);
    }

    // Add a report item for a range of usages.
    fn add_report_item_range(
        &self,
        collection: &Rc<HidCollection>,
        tag: Tag,
        report_info: u32,
        usage_minimum: u32,
        usage_maximum: u32,
    ) {
        let mut state = self.state();
        state.local.usage_minimum = usage_minimum;
        state.local.usage_maximum = usage_maximum;
        add_report_item_with_state(collection, tag, report_info, &state);
    }

    fn validate_details(
        &mut self,
        expected_has_report_id: bool,
        expected_max_input_report_size: usize,
        expected_max_output_report_size: usize,
        expected_max_feature_report_size: usize,
        report_descriptor_data: &[u8],
    ) {
        let descriptor = HidReportDescriptor::new(report_descriptor_data);
        let details = descriptor.get_details();

        assert_eq!(
            self.expected_collection_infos.len(),
            details.top_level_collections.len()
        );
        for (expected_info, actual_info) in self
            .expected_collection_infos
            .iter()
            .zip(&details.top_level_collections)
        {
            assert_eq!(expected_info.usage.usage_page, actual_info.usage.usage_page);
            assert_eq!(expected_info.usage.usage, actual_info.usage.usage);
            assert_eq!(actual_info.report_ids, expected_info.report_ids);
        }

        assert_eq!(expected_has_report_id, details.has_report_id);
        assert_eq!(
            expected_max_input_report_size,
            details.max_input_report_bytes
        );
        assert_eq!(
            expected_max_output_report_size,
            details.max_output_report_bytes
        );
        assert_eq!(
            expected_max_feature_report_size,
            details.max_feature_report_bytes
        );
    }

    fn validate_report_item(expected: &HidReportItem, actual: &HidReportItem) {
        assert_eq!(expected.get_tag(), actual.get_tag());
        assert_eq!(
            expected.get_report_info().to_bits(),
            actual.get_report_info().to_bits()
        );
        assert_eq!(expected.get_report_id(), actual.get_report_id());
        assert_eq!(actual.get_usages(), expected.get_usages());
        assert_eq!(expected.get_usage_minimum(), actual.get_usage_minimum());
        assert_eq!(expected.get_usage_maximum(), actual.get_usage_maximum());
        assert_eq!(
            expected.get_designator_minimum(),
            actual.get_designator_minimum()
        );
        assert_eq!(
            expected.get_designator_maximum(),
            actual.get_designator_maximum()
        );
        assert_eq!(expected.get_string_minimum(), actual.get_string_minimum());
        assert_eq!(expected.get_string_maximum(), actual.get_string_maximum());
        assert_eq!(expected.get_logical_minimum(), actual.get_logical_minimum());
        assert_eq!(expected.get_logical_maximum(), actual.get_logical_maximum());
        assert_eq!(
            expected.get_physical_minimum(),
            actual.get_physical_minimum()
        );
        assert_eq!(
            expected.get_physical_maximum(),
            actual.get_physical_maximum()
        );
        assert_eq!(expected.get_unit_exponent(), actual.get_unit_exponent());
        assert_eq!(expected.get_unit(), actual.get_unit());
        assert_eq!(expected.get_report_size(), actual.get_report_size());
        assert_eq!(expected.get_report_count(), actual.get_report_count());
    }

    fn validate_report_map(
        expected_reports: &BTreeMap<u8, HidReport>,
        actual_reports: &BTreeMap<u8, HidReport>,
    ) {
        for (report_id, expected_report) in expected_reports {
            let actual_report = actual_reports.get(report_id);
            assert!(actual_report.is_some());
            let Some(actual_report) = actual_report else {
                return;
            };
            assert_eq!(expected_report.len(), actual_report.len());
            for (expected_item, actual_item) in expected_report.iter().zip(actual_report) {
                Self::validate_report_item(expected_item, actual_item);
            }
        }
        assert_eq!(expected_reports.len(), actual_reports.len());
    }

    fn validate_link_collection(
        expected_collection: &HidCollection,
        actual_collection: &HidCollection,
    ) {
        assert_eq!(
            expected_collection.get_usage_page(),
            actual_collection.get_usage_page()
        );
        assert_eq!(
            expected_collection.get_usage(),
            actual_collection.get_usage()
        );
        assert_eq!(
            expected_collection.get_collection_type(),
            actual_collection.get_collection_type()
        );
        Self::validate_report_map(
            &expected_collection.get_input_reports(),
            &actual_collection.get_input_reports(),
        );
        Self::validate_report_map(
            &expected_collection.get_output_reports(),
            &actual_collection.get_output_reports(),
        );
        Self::validate_report_map(
            &expected_collection.get_feature_reports(),
            &actual_collection.get_feature_reports(),
        );

        let expected_children = expected_collection.get_children();
        let actual_children = actual_collection.get_children();
        for (expected_child, actual_child) in expected_children.iter().zip(actual_children.iter()) {
            assert!(actual_child
                .get_parent()
                .is_some_and(|parent| std::ptr::eq(Rc::as_ptr(&parent), actual_collection)));
            Self::validate_link_collection(expected_child, actual_child);
        }
        assert_eq!(expected_children.len(), actual_children.len());
    }

    fn validate_collections(&mut self, report_descriptor_data: &[u8]) {
        let descriptor = HidReportDescriptor::new(report_descriptor_data);
        let actual_collections = descriptor.collections();
        for (expected_collection, actual_collection) in
            self.expected_collections.iter().zip(actual_collections)
        {
            Self::validate_link_collection(expected_collection, actual_collection);
        }
        assert_eq!(self.expected_collections.len(), actual_collections.len());
    }
}

const kUnitCandela: u32 = 0x010000e1;
const kUnitDegrees: u32 = 0x14;
const kUnitInch: u32 = 0x13;
const kUnitNewton: u32 = 0xe111;
const kUnitSecond: u32 = 0x1001;
const kNonNullableArray: u32 = 0x0000;
const kConstantArray: u32 = 0x0001;
const kAbsoluteVariable: u32 = 0x0002;
const kConstant: u32 = 0x0003;
const kRelativeVariable: u32 = 0x0006;
const kConstantRelativeVariable: u32 = 0x0007;
const kNonLinearVariable: u32 = 0x0012;
const kAbsoluteVariablePreferredState: u32 = 0x0022;
const kConstantAbsoluteVariablePreferredState: u32 = 0x0023;
const kNullableArray: u32 = 0x0040;
const kNullableAbsoluteVariable: u32 = 0x0042;
const kVolatileConstant: u32 = 0x0083;
const kBufferedBytes: u32 = 0x0102;
const kUsageButton: u32 = (mojom::kPageButton as u32) << kUsageIdSizeBits;
const kUsageConsumer: u32 = (mojom::kPageConsumer as u32) << kUsageIdSizeBits;
const kUsageConsumerControl: u32 = kUsageConsumer | 0x01;
const kUsageConsumerModeStep: u32 = kUsageConsumer | 0x82;
const kUsageConsumerFastForward: u32 = kUsageConsumer | 0xb3;
const kUsageConsumerRewind: u32 = kUsageConsumer | 0xb4;
const kUsageConsumerScanNextTrack: u32 = kUsageConsumer | 0xb5;
const kUsageConsumerScanPreviousTrack: u32 = kUsageConsumer | 0xb6;
const kUsageConsumerStop: u32 = kUsageConsumer | 0xb7;
const kUsageConsumerPlayPause: u32 = kUsageConsumer | 0xcd;
const kUsageConsumerMute: u32 = kUsageConsumer | 0xe2;
const kUsageConsumerVolumeIncrement: u32 = kUsageConsumer | 0xe9;
const kUsageConsumerVolumeDecrement: u32 = kUsageConsumer | 0xea;
const kUsageConsumerACHome: u32 = kUsageConsumer | 0x0223;
const kUsageConsumerACBack: u32 = kUsageConsumer | 0x0224;
const kUsageDigitizer: u32 = (mojom::kPageDigitizer as u32) << kUsageIdSizeBits;
const kUsageDigitizerDigitizer: u32 = kUsageDigitizer | 0x01;
const kUsageDigitizerBarrelSwitch: u32 = kUsageDigitizer | 0x44;
const kUsageDigitizerInRange: u32 = kUsageDigitizer | 0x32;
const kUsageDigitizerPuck: u32 = kUsageDigitizer | 0x21;
const kUsageDigitizerStylus: u32 = kUsageDigitizer | 0x20;
const kUsageDigitizerTipPressure: u32 = kUsageDigitizer | 0x30;
const kUsageDigitizerTipSwitch: u32 = kUsageDigitizer | 0x42;
const kUsageGenericDesktop: u32 = (mojom::kPageGenericDesktop as u32) << kUsageIdSizeBits;
const kUsageGenericDesktopDial: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopDial as u32);
const kUsageGenericDesktopGamePad: u32 =
    kUsageGenericDesktop | (mojom::kGenericDesktopGamePad as u32);
const kUsageGenericDesktopHatSwitch: u32 =
    kUsageGenericDesktop | (mojom::kGenericDesktopHatSwitch as u32);
const kUsageGenericDesktopJoystick: u32 =
    kUsageGenericDesktop | (mojom::kGenericDesktopJoystick as u32);
const kUsageGenericDesktopKeyboard: u32 =
    kUsageGenericDesktop | (mojom::kGenericDesktopKeyboard as u32);
const kUsageGenericDesktopMouse: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopMouse as u32);
const kUsageGenericDesktopPointer: u32 =
    kUsageGenericDesktop | (mojom::kGenericDesktopPointer as u32);
const kUsageGenericDesktopRx: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopRx as u32);
const kUsageGenericDesktopRy: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopRy as u32);
const kUsageGenericDesktopRz: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopRz as u32);
const kUsageGenericDesktopSystemControl: u32 =
    kUsageGenericDesktop | (mojom::kGenericDesktopSystemControl as u32);
const kUsageGenericDesktopSystemMainMenu: u32 =
    kUsageGenericDesktop | (mojom::kGenericDesktopSystemMainMenu as u32);
const kUsageGenericDesktopVbrx: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopVbrx as u32);
const kUsageGenericDesktopVbry: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopVbry as u32);
const kUsageGenericDesktopVbrz: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopVbrz as u32);
const kUsageGenericDesktopVx: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopVx as u32);
const kUsageGenericDesktopVy: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopVy as u32);
const kUsageGenericDesktopVz: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopVz as u32);
const kUsageGenericDesktopWheel: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopWheel as u32);
const kUsageGenericDesktopX: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopX as u32);
const kUsageGenericDesktopY: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopY as u32);
const kUsageGenericDesktopZ: u32 = kUsageGenericDesktop | (mojom::kGenericDesktopZ as u32);
const kUsageGenericDeviceBatteryStrength: u32 =
    ((mojom::kPageGenericDevice as u32) << kUsageIdSizeBits) | 0x20;
const kUsageKeyboard: u32 = (mojom::kPageKeyboard as u32) << kUsageIdSizeBits;
const kUsageKeyboardApplication: u32 = kUsageKeyboard | 0x65;
const kUsageKeyboardLeftControl: u32 = kUsageKeyboard | 0xe0;
const kUsageKeyboardRightGui: u32 = kUsageKeyboard | 0xe7;
const kUsageLed: u32 = (mojom::kPageLed as u32) << kUsageIdSizeBits;
const kUsageLedNumLock: u32 = kUsageLed | 0x01;
const kUsageLedCapsLock: u32 = kUsageLed | 0x02;
const kUsageLedScrollLock: u32 = kUsageLed | 0x03;
const kUsageLedCompose: u32 = kUsageLed | 0x04;
const kUsageLedKana: u32 = kUsageLed | 0x05;
const kUsageLedMute: u32 = kUsageLed | 0x09;
const kUsageLedOffHook: u32 = kUsageLed | 0x17;
const kUsageLedRing: u32 = kUsageLed | 0x18;
const kUsageLedSpeaker: u32 = kUsageLed | 0x1e;
const kUsageLedHold: u32 = kUsageLed | 0x20;
const kUsageLedMicrophone: u32 = kUsageLed | 0x21;
const kUsageLedOnLine: u32 = kUsageLed | 0x2a;
const kUsageMonitor0: u32 = (mojom::kPageMonitor0 as u32) << kUsageIdSizeBits;
const kUsageMonitorControl: u32 = kUsageMonitor0 | 0x01;
const kUsageMonitorEdidInfo: u32 = kUsageMonitor0 | 0x02;
const kUsageMonitorVdifInfo: u32 = kUsageMonitor0 | 0x03;
const kUsageMonitor2: u32 = (mojom::kPageMonitor2 as u32) << kUsageIdSizeBits;
const kUsageMonitorBrightness: u32 = kUsageMonitor2 | 0x10;
const kUsageMonitorContrast: u32 = kUsageMonitor2 | 0x12;
const kUsageMonitorRedVideoGain: u32 = kUsageMonitor2 | 0x16;
const kUsageMonitorGreenVideoGain: u32 = kUsageMonitor2 | 0x18;
const kUsageMonitorBlueVideoGain: u32 = kUsageMonitor2 | 0x1a;
const kUsageMonitorHorizontalPosition: u32 = kUsageMonitor2 | 0x20;
const kUsageMonitorHorizontalSize: u32 = kUsageMonitor2 | 0x22;
const kUsageMonitorVerticalPosition: u32 = kUsageMonitor2 | 0x30;
const kUsageMonitorVerticalSize: u32 = kUsageMonitor2 | 0x32;
const kUsageMonitorTrapezoidalDistortion: u32 = kUsageMonitor2 | 0x42;
const kUsageMonitorTilt: u32 = kUsageMonitor2 | 0x44;
const kUsageMonitorRedVideoBlackLevel: u32 = kUsageMonitor2 | 0x6c;
const kUsageMonitorGreenVideoBlackLevel: u32 = kUsageMonitor2 | 0x6e;
const kUsageMonitorBlueVideoBlackLevel: u32 = kUsageMonitor2 | 0x70;
const kUsagePid: u32 = (mojom::kPagePidPage as u32) << kUsageIdSizeBits;
const kUsagePidSetEffectReport: u32 = kUsagePid | 0x21;
const kUsagePidDuration: u32 = kUsagePid | 0x50;
const kUsagePidMagnitude: u32 = kUsagePid | 0x70;
const kUsagePidLoopCount: u32 = kUsagePid | 0x7c;
const kUsagePidDCEnableActuators: u32 = kUsagePid | 0x97;
const kUsagePidStartDelay: u32 = kUsagePid | 0xa7;
const kUsageSimulation: u32 = (mojom::kPageSimulation as u32) << kUsageIdSizeBits;
const kUsageSimulationAccelerator: u32 = kUsageSimulation | 0xc4;
const kUsageSimulationBrake: u32 = kUsageSimulation | 0xc5;
const kUsageTelephony: u32 = (mojom::kPageTelephony as u32) << kUsageIdSizeBits;
const kUsageTelephonyHeadset: u32 = kUsageTelephony | 0x05;
const kUsageTelephonyKeyPad: u32 = kUsageTelephony | 0x06;
const kUsageTelephonyProgrammableButton: u32 = kUsageTelephony | 0x07;
const kUsageTelephonyHookSwitch: u32 = kUsageTelephony | 0x20;
const kUsageTelephonyFlash: u32 = kUsageTelephony | 0x21;
const kUsageTelephonyRedial: u32 = kUsageTelephony | 0x24;
const kUsageTelephonyLine: u32 = kUsageTelephony | 0x2a;
const kUsageTelephonyPhoneMute: u32 = kUsageTelephony | 0x2f;
const kUsageTelephonySpeedDial: u32 = kUsageTelephony | 0x50;
const kUsageTelephonyLineBusyTone: u32 = kUsageTelephony | 0x97;
const kUsageTelephonyRinger: u32 = kUsageTelephony | 0x9e;
const kUsageTelephonyPhoneKey0: u32 = kUsageTelephony | 0xb0;
const kUsageTelephonyPhoneKeyPound: u32 = kUsageTelephony | 0xbb;
const kUsageVendor: u32 = (mojom::kPageVendor as u32) << kUsageIdSizeBits;
const kUsageVendor02: u32 = ((mojom::kPageVendor as u32) + 0x02) << kUsageIdSizeBits;
const kUsageVendor05: u32 = ((mojom::kPageVendor as u32) + 0x05) << kUsageIdSizeBits;
const kUsageVendor30: u32 = ((mojom::kPageVendor as u32) + 0x30) << kUsageIdSizeBits;
const kUsageVendor40: u32 = ((mojom::kPageVendor as u32) + 0x40) << kUsageIdSizeBits;
const kUsageVendor80: u32 = ((mojom::kPageVendor as u32) + 0x80) << kUsageIdSizeBits;

#[test]
fn validate_details_digitizer() {
    let mut f = Fixture::default();
    let mut digitizer = HidCollectionInfo::default();
    digitizer.usage = HidUsageAndPage {
        usage: 0x01,
        usage_page: mojom::kPageDigitizer,
    };
    assert!(!is_always_protected(&digitizer.usage, HidReportType::Input));
    assert!(!is_always_protected(
        &digitizer.usage,
        HidReportType::Output
    ));
    assert!(!is_always_protected(
        &digitizer.usage,
        HidReportType::Feature
    ));
    digitizer.report_ids = vec![0x01, 0x02, 0x03];
    f.add_top_collection_info(digitizer);
    f.validate_details(true, 6, 0, 0, test_report_descriptors::digitizer());
}

#[test]
fn validate_collections_digitizer() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageDigitizerDigitizer, kCollectionTypeApplication);
    let puck = f.add_child(&top, kUsageDigitizerPuck, kCollectionTypePhysical);
    f.set_report_id(0x01);
    f.set_logical_and_physical_bounds(0, 12000, 0, 12);
    f.set_unit_and_unit_exponent(kUnitInch, 0);
    f.set_report_size_and_count(16, 2);
    f.add_report_item(
        &puck,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopX, kUsageGenericDesktopY],
    );
    f.set_logical_and_physical_bounds(0, 1, 0, 1);
    f.set_unit_and_unit_exponent(0, 0);
    f.set_report_size_and_count(1, 3);
    f.add_report_item(
        &puck,
        kInput,
        kAbsoluteVariable,
        &[
            kUsageDigitizerInRange,
            kUsageDigitizerBarrelSwitch,
            kUsageDigitizerTipSwitch,
        ],
    );
    f.set_report_size_and_count(5, 1);
    f.add_report_constant(&puck, kInput, kConstant);
    f.set_report_id(0x02);
    let stylus_up = f.add_child(&top, kUsageDigitizerStylus, kCollectionTypePhysical);
    f.set_logical_and_physical_bounds(0, 12000, 0, 12);
    f.set_unit_and_unit_exponent(kUnitInch, 0);
    f.set_report_size_and_count(16, 2);
    f.add_report_item(
        &stylus_up,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopX, kUsageGenericDesktopY],
    );
    f.set_logical_and_physical_bounds(0, 1, 0, 1);
    f.set_unit_and_unit_exponent(0, 0);
    f.set_report_size_and_count(1, 2);
    f.add_report_item(
        &stylus_up,
        kInput,
        kAbsoluteVariable,
        &[kUsageDigitizerInRange],
    );
    f.set_logical_and_physical_bounds(0, 16, 0, 1);
    f.set_report_size_and_count(5, 2);
    f.add_report_item_range(
        &stylus_up,
        kInput,
        kNullableArray,
        kUsageButton,
        kUsageButton + 16,
    );
    f.set_report_size_and_count(2, 2);
    f.add_report_constant(&stylus_up, kInput, kConstantArray);
    f.set_report_id(0x03);
    let stylus_down = f.add_child(&top, kUsageDigitizerStylus, kCollectionTypePhysical);
    f.set_logical_and_physical_bounds(0, 12000, 0, 12);
    f.set_unit_and_unit_exponent(kUnitInch, 0);
    f.set_report_size_and_count(16, 2);
    f.add_report_item(
        &stylus_down,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopX, kUsageGenericDesktopY],
    );
    f.set_logical_and_physical_bounds(0, 1, 0, 1);
    f.set_unit_and_unit_exponent(0, 0);
    f.set_report_size_and_count(1, 2);
    f.add_report_item(
        &stylus_down,
        kInput,
        kAbsoluteVariable,
        &[kUsageDigitizerInRange, kUsageDigitizerBarrelSwitch],
    );
    f.set_report_size_and_count(1, 6);
    f.add_report_constant(&stylus_down, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 127, 0, 45);
    f.set_unit_and_unit_exponent(kUnitNewton, 4);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(
        &stylus_down,
        kInput,
        kNonLinearVariable,
        &[kUsageDigitizerTipPressure],
    );
    f.validate_collections(test_report_descriptors::digitizer());
}

#[test]
fn validate_details_keyboard() {
    let mut f = Fixture::default();
    let mut keyboard = HidCollectionInfo::default();
    keyboard.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopKeyboard,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(is_always_protected(&keyboard.usage, HidReportType::Input));
    assert!(is_always_protected(&keyboard.usage, HidReportType::Output));
    assert!(!is_always_protected(
        &keyboard.usage,
        HidReportType::Feature
    ));
    f.add_top_collection_info(keyboard);
    f.validate_details(false, 8, 1, 0, test_report_descriptors::keyboard());
}

#[test]
fn validate_collections_keyboard() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageGenericDesktopKeyboard, kCollectionTypeApplication);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 8);
    f.add_report_item_range(
        &top,
        kInput,
        kAbsoluteVariable,
        kUsageKeyboardLeftControl,
        kUsageKeyboardRightGui,
    );
    f.set_report_size_and_count(8, 1);
    f.add_report_constant(&top, kInput, kConstant);
    f.set_report_size_and_count(1, 5);
    f.add_report_item_range(
        &top,
        kOutput,
        kAbsoluteVariable,
        kUsageLedNumLock,
        kUsageLedKana,
    );
    f.set_report_size_and_count(3, 1);
    f.add_report_constant(&top, kOutput, kConstant);
    f.set_logical_and_physical_bounds(0, 101, 0, 0);
    f.set_report_size_and_count(8, 6);
    f.add_report_item_range(
        &top,
        kInput,
        kNonNullableArray,
        kUsageKeyboard,
        kUsageKeyboardApplication,
    );
    f.validate_collections(test_report_descriptors::keyboard());
}

#[test]
fn validate_details_monitor() {
    let mut f = Fixture::default();
    let mut monitor = HidCollectionInfo::default();
    monitor.usage = HidUsageAndPage {
        usage: 0x01,
        usage_page: mojom::kPageMonitor0,
    };
    assert!(!is_always_protected(&monitor.usage, HidReportType::Input));
    assert!(!is_always_protected(&monitor.usage, HidReportType::Output));
    assert!(!is_always_protected(&monitor.usage, HidReportType::Feature));
    monitor.report_ids = vec![0x01, 0x02, 0x03, 0x04, 0x05];
    f.add_top_collection_info(monitor);
    f.validate_details(true, 0, 0, 243, test_report_descriptors::monitor());
}

#[test]
fn validate_collections_monitor() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageMonitorControl, kCollectionTypeApplication);
    f.set_report_id(0x01);
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_report_size_and_count(8, 128);
    f.add_report_item(&top, kFeature, kBufferedBytes, &[kUsageMonitorEdidInfo]);
    f.set_report_id(0x02);
    f.set_report_size_and_count(8, 243);
    f.add_report_item(&top, kFeature, kBufferedBytes, &[kUsageMonitorVdifInfo]);
    f.set_report_id(0x03);
    f.set_unit_and_unit_exponent(kUnitCandela, 0x0e);
    f.set_report_size_and_count(16, 1);
    f.set_logical_and_physical_bounds(0, 200, 0, 0);
    f.add_report_item(
        &top,
        kFeature,
        kAbsoluteVariable,
        &[kUsageMonitorBrightness],
    );
    f.set_report_id(0x04);
    f.set_logical_and_physical_bounds(0, 100, 0, 0);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageMonitorContrast]);
    f.set_report_size_and_count(16, 6);
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.add_report_item(
        &top,
        kFeature,
        kAbsoluteVariable,
        &[
            kUsageMonitorRedVideoGain,
            kUsageMonitorGreenVideoGain,
            kUsageMonitorBlueVideoGain,
            kUsageMonitorRedVideoBlackLevel,
            kUsageMonitorGreenVideoBlackLevel,
            kUsageMonitorBlueVideoBlackLevel,
        ],
    );
    f.set_report_id(0x05);
    f.set_logical_and_physical_bounds(0, 127, 0, 0);
    f.add_report_item(
        &top,
        kFeature,
        kAbsoluteVariable,
        &[
            kUsageMonitorHorizontalPosition,
            kUsageMonitorHorizontalSize,
            kUsageMonitorVerticalPosition,
            kUsageMonitorVerticalSize,
            kUsageMonitorTrapezoidalDistortion,
            kUsageMonitorTilt,
        ],
    );
    f.validate_collections(test_report_descriptors::monitor());
}

#[test]
fn validate_details_mouse() {
    let mut f = Fixture::default();
    let mut mouse = HidCollectionInfo::default();
    mouse.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopMouse,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(is_always_protected(&mouse.usage, HidReportType::Input));
    assert!(is_always_protected(&mouse.usage, HidReportType::Output));
    assert!(!is_always_protected(&mouse.usage, HidReportType::Feature));
    f.add_top_collection_info(mouse);
    f.validate_details(false, 3, 0, 0, test_report_descriptors::mouse());
}

#[test]
fn validate_collections_mouse() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageGenericDesktopMouse, kCollectionTypeApplication);
    let physical = f.add_child(&top, kUsageGenericDesktopPointer, kCollectionTypePhysical);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 3);
    f.add_report_item_range(
        &physical,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 1,
        kUsageButton + 3,
    );
    f.set_report_size_and_count(5, 1);
    f.add_report_constant(&physical, kInput, kConstant);
    f.set_logical_and_physical_bounds(-127, 127, 0, 0);
    f.set_report_size_and_count(8, 2);
    f.add_report_item(
        &physical,
        kInput,
        kRelativeVariable,
        &[kUsageGenericDesktopX, kUsageGenericDesktopY],
    );
    f.validate_collections(test_report_descriptors::mouse());
}

#[test]
fn validate_details_logitech_unifying_receiver() {
    let mut f = Fixture::default();
    let mut hidpp_short = HidCollectionInfo::default();
    hidpp_short.usage = HidUsageAndPage {
        usage: 0x01,
        usage_page: mojom::kPageVendor,
    };
    assert!(!is_always_protected(
        &hidpp_short.usage,
        HidReportType::Input
    ));
    assert!(!is_always_protected(
        &hidpp_short.usage,
        HidReportType::Output
    ));
    assert!(!is_always_protected(
        &hidpp_short.usage,
        HidReportType::Feature
    ));
    hidpp_short.report_ids = vec![0x10];
    let mut hidpp_long = HidCollectionInfo::default();
    hidpp_long.usage = HidUsageAndPage {
        usage: 0x02,
        usage_page: mojom::kPageVendor,
    };
    assert!(!is_always_protected(
        &hidpp_long.usage,
        HidReportType::Input
    ));
    assert!(!is_always_protected(
        &hidpp_long.usage,
        HidReportType::Output
    ));
    assert!(!is_always_protected(
        &hidpp_long.usage,
        HidReportType::Feature
    ));
    hidpp_long.report_ids = vec![0x11];
    let mut hidpp_dj = HidCollectionInfo::default();
    hidpp_dj.usage = HidUsageAndPage {
        usage: 0x04,
        usage_page: mojom::kPageVendor,
    };
    assert!(!is_always_protected(&hidpp_dj.usage, HidReportType::Input));
    assert!(!is_always_protected(&hidpp_dj.usage, HidReportType::Output));
    assert!(!is_always_protected(
        &hidpp_dj.usage,
        HidReportType::Feature
    ));
    hidpp_dj.report_ids = vec![0x20, 0x21];
    f.add_top_collection_info(hidpp_short);
    f.add_top_collection_info(hidpp_long);
    f.add_top_collection_info(hidpp_dj);
    f.validate_details(
        true,
        31,
        31,
        0,
        test_report_descriptors::logitech_unifying_receiver(),
    );
}

#[test]
fn validate_collections_logitech_unifying_receiver() {
    let mut f = Fixture::default();
    let short_collection = f.add_top_collection(kUsageVendor + 0x01, kCollectionTypeApplication);
    f.set_report_id(0x10);
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_report_size_and_count(8, 6);
    f.add_report_item(
        &short_collection,
        kInput,
        kNonNullableArray,
        &[kUsageVendor + 0x01],
    );
    f.add_report_item(
        &short_collection,
        kOutput,
        kNonNullableArray,
        &[kUsageVendor + 0x01],
    );
    let long_collection = f.add_top_collection(kUsageVendor + 0x02, kCollectionTypeApplication);
    f.set_report_id(0x11);
    f.set_report_size_and_count(8, 19);
    f.add_report_item(
        &long_collection,
        kInput,
        kNonNullableArray,
        &[kUsageVendor + 0x02],
    );
    f.add_report_item(
        &long_collection,
        kOutput,
        kNonNullableArray,
        &[kUsageVendor + 0x02],
    );
    let dj_collection = f.add_top_collection(kUsageVendor + 0x04, kCollectionTypeApplication);
    f.set_report_id(0x20);
    f.set_report_size_and_count(8, 14);
    f.add_report_item(
        &dj_collection,
        kInput,
        kNonNullableArray,
        &[kUsageVendor + 0x41],
    );
    f.add_report_item(
        &dj_collection,
        kOutput,
        kNonNullableArray,
        &[kUsageVendor + 0x41],
    );
    f.set_report_id(0x21);
    f.set_report_size_and_count(8, 31);
    f.add_report_item(
        &dj_collection,
        kInput,
        kNonNullableArray,
        &[kUsageVendor + 0x42],
    );
    f.add_report_item(
        &dj_collection,
        kOutput,
        kNonNullableArray,
        &[kUsageVendor + 0x42],
    );
    f.validate_collections(test_report_descriptors::logitech_unifying_receiver());
}

#[test]
fn validate_details_sony_dualshock3() {
    let mut f = Fixture::default();
    let mut top_info = HidCollectionInfo::default();
    top_info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopJoystick,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(!is_always_protected(&top_info.usage, HidReportType::Input));
    assert!(!is_always_protected(&top_info.usage, HidReportType::Output));
    assert!(!is_always_protected(
        &top_info.usage,
        HidReportType::Feature
    ));
    top_info.report_ids = vec![0x01, 0x02, 0xee, 0xef];
    f.add_top_collection_info(top_info);
    f.validate_details(
        true,
        48,
        48,
        48,
        test_report_descriptors::sony_dualshock3_usb(),
    );
}

#[test]
fn validate_collections_sony_dualshock3() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageGenericDesktopJoystick, kCollectionTypeApplication);
    let joystick = f.add_child(&top, kUsageGenericDesktop, kCollectionTypeLogical);
    f.set_report_id(0x01);
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_report_size_and_count(8, 1);
    f.add_report_constant(&joystick, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 1, 0, 1);
    f.set_report_size_and_count(1, 19);
    f.add_report_item_range(
        &joystick,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 1,
        kUsageButton + 19,
    );
    f.set_report_size_and_count(1, 13);
    f.add_report_constant(&joystick, kInput, kConstant);
    let stick_axes = f.add_child(
        &joystick,
        kUsageGenericDesktopPointer,
        kCollectionTypePhysical,
    );
    f.set_logical_and_physical_bounds(0, 255, 0, 255);
    f.set_report_size_and_count(8, 4);
    f.add_report_item(
        &stick_axes,
        kInput,
        kAbsoluteVariable,
        &[
            kUsageGenericDesktopX,
            kUsageGenericDesktopY,
            kUsageGenericDesktopZ,
            kUsageGenericDesktopRz,
        ],
    );
    f.set_report_size_and_count(8, 39);
    f.add_report_item(
        &joystick,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopPointer],
    );
    f.set_report_size_and_count(8, 48);
    f.add_report_item(
        &joystick,
        kOutput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopPointer],
    );
    f.add_report_item(
        &joystick,
        kFeature,
        kAbsoluteVariable,
        &[kUsageGenericDesktopPointer],
    );
    let report_02_collection = f.add_child(&top, kUsageGenericDesktop, kCollectionTypeLogical);
    f.set_report_id(0x02);
    f.add_report_item(
        &report_02_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageGenericDesktopPointer],
    );
    let report_ee_collection = f.add_child(&top, kUsageGenericDesktop, kCollectionTypeLogical);
    f.set_report_id(0xee);
    f.add_report_item(
        &report_ee_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageGenericDesktopPointer],
    );
    let report_ef_collection = f.add_child(&top, kUsageGenericDesktop, kCollectionTypeLogical);
    f.set_report_id(0xef);
    f.add_report_item(
        &report_ef_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageGenericDesktopPointer],
    );
    f.validate_collections(test_report_descriptors::sony_dualshock3_usb());
}

#[test]
fn validate_details_sony_dualshock4() {
    let mut f = Fixture::default();
    let mut top_info = HidCollectionInfo::default();
    top_info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopGamePad,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(!is_always_protected(&top_info.usage, HidReportType::Input));
    assert!(!is_always_protected(&top_info.usage, HidReportType::Output));
    assert!(!is_always_protected(
        &top_info.usage,
        HidReportType::Feature
    ));
    top_info.report_ids = vec![
        0x01, 0x05, 0x04, 0x02, 0x08, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x80, 0x81, 0x82, 0x83,
        0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x90, 0x91, 0x92, 0x93, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4,
        0xa5, 0xa6, 0xf0, 0xf1, 0xf2, 0xa7, 0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf, 0xb0,
    ];
    f.add_top_collection_info(top_info);
    f.validate_details(
        true,
        63,
        31,
        63,
        test_report_descriptors::sony_dualshock4_usb(),
    );
}

#[test]
fn validate_collections_sony_dualshock4() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageGenericDesktopGamePad, kCollectionTypeApplication);
    f.set_report_id(0x01);
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_report_size_and_count(8, 4);
    f.add_report_item(
        &top,
        kInput,
        kAbsoluteVariable,
        &[
            kUsageGenericDesktopX,
            kUsageGenericDesktopY,
            kUsageGenericDesktopZ,
            kUsageGenericDesktopRz,
        ],
    );
    f.set_logical_and_physical_bounds(0, 7, 0, 315);
    f.set_unit_and_unit_exponent(kUnitDegrees, 0);
    f.set_report_size_and_count(4, 1);
    f.add_report_item(
        &top,
        kInput,
        kNullableAbsoluteVariable,
        &[kUsageGenericDesktopHatSwitch],
    );
    f.set_logical_and_physical_bounds(0, 1, 0, 315);
    f.set_unit_and_unit_exponent(0, 0);
    f.set_report_size_and_count(1, 14);
    f.add_report_item_range(
        &top,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 1,
        kUsageButton + 14,
    );
    f.set_logical_and_physical_bounds(0, 127, 0, 315);
    f.set_report_size_and_count(6, 1);
    f.add_report_item(&top, kInput, kAbsoluteVariable, &[kUsageVendor + 0x20]);
    f.set_logical_and_physical_bounds(0, 255, 0, 315);
    f.set_report_size_and_count(8, 2);
    f.add_report_item(
        &top,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopRx, kUsageGenericDesktopRy],
    );
    f.set_report_size_and_count(8, 54);
    f.add_report_item(&top, kInput, kAbsoluteVariable, &[kUsageVendor + 0x21]);
    f.set_report_id(0x05);
    f.set_report_size_and_count(8, 31);
    f.add_report_item(&top, kOutput, kAbsoluteVariable, &[kUsageVendor + 0x22]);
    f.set_report_id(0x04);
    f.set_report_size_and_count(8, 36);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor + 0x23]);
    f.set_report_id(0x02);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor + 0x24]);
    f.set_report_id(0x08);
    f.set_report_size_and_count(8, 3);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor + 0x25]);
    f.set_report_id(0x10);
    f.set_report_size_and_count(8, 4);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor + 0x26]);
    f.set_report_id(0x11);
    f.set_report_size_and_count(8, 2);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor + 0x27]);
    f.set_report_id(0x12);
    f.set_report_size_and_count(8, 15);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor02 + 0x21]);
    f.set_report_id(0x13);
    f.set_report_size_and_count(8, 22);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor02 + 0x22]);
    f.set_report_id(0x14);
    f.set_report_size_and_count(8, 16);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor05 + 0x20]);
    f.set_report_id(0x15);
    f.set_report_size_and_count(8, 44);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor05 + 0x21]);
    f.set_report_id(0x80);
    f.set_report_size_and_count(8, 6);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x20]);
    f.set_report_id(0x81);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x21]);
    f.set_report_id(0x82);
    f.set_report_size_and_count(8, 5);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x22]);
    f.set_report_id(0x83);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x23]);
    f.set_report_id(0x84);
    f.set_report_size_and_count(8, 4);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x24]);
    f.set_report_id(0x85);
    f.set_report_size_and_count(8, 6);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x25]);
    f.set_report_id(0x86);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x26]);
    f.set_report_id(0x87);
    f.set_report_size_and_count(8, 35);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x27]);
    f.set_report_id(0x88);
    f.set_report_size_and_count(8, 34);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x28]);
    f.set_report_id(0x89);
    f.set_report_size_and_count(8, 2);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x29]);
    f.set_report_id(0x90);
    f.set_report_size_and_count(8, 5);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x30]);
    f.set_report_id(0x91);
    f.set_report_size_and_count(8, 3);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x31]);
    f.set_report_id(0x92);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x32]);
    f.set_report_id(0x93);
    f.set_report_size_and_count(8, 12);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x33]);
    f.set_report_id(0xa0);
    f.set_report_size_and_count(8, 6);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x40]);
    f.set_report_id(0xa1);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x41]);
    f.set_report_id(0xa2);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x42]);
    f.set_report_id(0xa3);
    f.set_report_size_and_count(8, 48);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x43]);
    f.set_report_id(0xa4);
    f.set_report_size_and_count(8, 13);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x44]);
    f.set_report_id(0xa5);
    f.set_report_size_and_count(8, 21);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x45]);
    f.set_report_id(0xa6);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x46]);
    f.set_report_id(0xf0);
    f.set_report_size_and_count(8, 63);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x47]);
    f.set_report_id(0xf1);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x48]);
    f.set_report_id(0xf2);
    f.set_report_size_and_count(8, 15);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x49]);
    f.set_report_id(0xa7);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x4a]);
    f.set_report_id(0xa8);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x4b]);
    f.set_report_id(0xa9);
    f.set_report_size_and_count(8, 8);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x4c]);
    f.set_report_id(0xaa);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x4e]);
    f.set_report_id(0xab);
    f.set_report_size_and_count(8, 57);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x4f]);
    f.set_report_id(0xac);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x50]);
    f.set_report_id(0xad);
    f.set_report_size_and_count(8, 11);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x51]);
    f.set_report_id(0xae);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x52]);
    f.set_report_id(0xaf);
    f.set_report_size_and_count(8, 2);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x53]);
    f.set_report_id(0xb0);
    f.set_report_size_and_count(8, 63);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor80 + 0x54]);
    f.validate_collections(test_report_descriptors::sony_dualshock4_usb());
}

#[test]
fn validate_details_xbox_wireless_controller() {
    let mut f = Fixture::default();
    let mut top_info = HidCollectionInfo::default();
    top_info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopGamePad,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(!is_always_protected(&top_info.usage, HidReportType::Input));
    assert!(!is_always_protected(&top_info.usage, HidReportType::Output));
    assert!(!is_always_protected(
        &top_info.usage,
        HidReportType::Feature
    ));
    top_info.report_ids = vec![0x01, 0x02, 0x03, 0x04];
    f.add_top_collection_info(top_info);
    f.validate_details(
        true,
        15,
        8,
        0,
        test_report_descriptors::microsoft_xbox_wireless_controller_bluetooth(),
    );
}

#[test]
fn validate_collections_xbox_wireless_controller() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageGenericDesktopGamePad, kCollectionTypeApplication);
    f.set_report_id(0x01);
    let left_stick = f.add_child(&top, kUsageGenericDesktopPointer, kCollectionTypePhysical);
    f.set_logical_and_physical_bounds(0, 0xffff, 0, 0);
    f.set_report_size_and_count(16, 2);
    f.add_report_item(
        &left_stick,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopX, kUsageGenericDesktopY],
    );
    let right_stick = f.add_child(&top, kUsageGenericDesktopPointer, kCollectionTypePhysical);
    f.set_logical_and_physical_bounds(0, 0xffff, 0, 0);
    f.add_report_item(
        &right_stick,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopRx, kUsageGenericDesktopRy],
    );
    f.set_logical_and_physical_bounds(0, 1023, 0, 0);
    f.set_report_size_and_count(10, 1);
    f.add_report_item(&top, kInput, kAbsoluteVariable, &[kUsageGenericDesktopZ]);
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(6, 1);
    f.add_report_constant(&top, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 1023, 0, 0);
    f.set_report_size_and_count(10, 1);
    f.add_report_item(&top, kInput, kAbsoluteVariable, &[kUsageGenericDesktopRz]);
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(6, 1);
    f.add_report_constant(&top, kInput, kConstant);
    f.set_logical_and_physical_bounds(1, 8, 0, 315);
    f.set_unit_and_unit_exponent(kUnitDegrees, 0);
    f.set_report_size_and_count(4, 1);
    f.add_report_item(
        &top,
        kInput,
        kNullableAbsoluteVariable,
        &[kUsageGenericDesktopHatSwitch],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_unit_and_unit_exponent(0, 0);
    f.add_report_constant(&top, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 10);
    f.add_report_item_range(
        &top,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 1,
        kUsageButton + 10,
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(6, 1);
    f.add_report_constant(&top, kInput, kConstant);
    f.set_report_id(0x02);
    let mode_collection = f.add_child(
        &top,
        kUsageGenericDesktopSystemControl,
        kCollectionTypePhysical,
    );
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 1);
    f.add_report_item(
        &mode_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopSystemMainMenu],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(7, 1);
    f.add_report_constant(&mode_collection, kInput, kConstant);
    f.set_report_id(0x03);
    let pid_collection = f.add_child(&top, kUsagePidSetEffectReport, kCollectionTypeLogical);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(4, 1);
    f.add_report_item(
        &pid_collection,
        kOutput,
        kAbsoluteVariable,
        &[kUsagePidDCEnableActuators],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.add_report_constant(&pid_collection, kOutput, kConstant);
    f.set_logical_and_physical_bounds(0, 100, 0, 0);
    f.set_report_size_and_count(8, 4);
    f.add_report_item(
        &pid_collection,
        kOutput,
        kAbsoluteVariable,
        &[kUsagePidMagnitude],
    );
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_unit_and_unit_exponent(kUnitSecond, 0x0e);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(
        &pid_collection,
        kOutput,
        kAbsoluteVariable,
        &[kUsagePidDuration],
    );
    f.add_report_item(
        &pid_collection,
        kOutput,
        kAbsoluteVariable,
        &[kUsagePidStartDelay],
    );
    f.set_unit_and_unit_exponent(0, 0);
    f.add_report_item(
        &pid_collection,
        kOutput,
        kAbsoluteVariable,
        &[kUsagePidLoopCount],
    );
    f.set_report_id(0x04);
    f.add_report_item(
        &top,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDeviceBatteryStrength],
    );
    f.validate_collections(test_report_descriptors::microsoft_xbox_wireless_controller_bluetooth());
}

#[test]
fn validate_details_nintendo_switch_pro_controller() {
    let mut f = Fixture::default();
    let mut top_info = HidCollectionInfo::default();
    top_info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopJoystick,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(!is_always_protected(&top_info.usage, HidReportType::Input));
    assert!(!is_always_protected(&top_info.usage, HidReportType::Output));
    assert!(!is_always_protected(
        &top_info.usage,
        HidReportType::Feature
    ));
    top_info.report_ids = vec![0x30, 0x21, 0x81, 0x01, 0x10, 0x80, 0x82];
    f.add_top_collection_info(top_info);
    f.validate_details(
        true,
        63,
        63,
        0,
        test_report_descriptors::nintendo_switch_pro_controller_usb(),
    );
}

#[test]
fn validate_collections_nintendo_switch_pro_controller() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageGenericDesktopJoystick, kCollectionTypeApplication);
    f.set_report_id(0x30);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_unit_and_unit_exponent(0, 0);
    f.set_report_size_and_count(1, 10);
    f.add_report_item_range(
        &top,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 1,
        kUsageButton + 10,
    );
    f.set_report_size_and_count(1, 4);
    f.add_report_item_range(
        &top,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 11,
        kUsageButton + 14,
    );
    f.set_report_size_and_count(1, 2);
    f.add_report_constant(&top, kInput, kConstant);
    let stick_axes = f.add_child(&top, kUsageGenericDesktopPointer, kCollectionTypePhysical);
    f.set_logical_and_physical_bounds(0, 0xffff, 0, 0);
    f.set_report_size_and_count(16, 4);
    f.add_report_item(
        &stick_axes,
        kInput,
        kAbsoluteVariable,
        &[
            kUsageGenericDesktopX,
            kUsageGenericDesktopY,
            kUsageGenericDesktopZ,
            kUsageGenericDesktopRz,
        ],
    );
    f.set_logical_and_physical_bounds(0, 7, 0, 315);
    f.set_unit_and_unit_exponent(kUnitDegrees, 0);
    f.set_report_size_and_count(4, 1);
    f.add_report_item(
        &top,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopHatSwitch],
    );
    f.set_logical_and_physical_bounds(0, 1, 0, 315);
    f.set_report_size_and_count(1, 4);
    f.add_report_item_range(
        &top,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 15,
        kUsageButton + 18,
    );
    f.set_report_size_and_count(8, 52);
    f.add_report_constant(&top, kInput, kConstant);
    f.set_report_id(0x21);
    f.set_report_size_and_count(8, 63);
    f.add_report_item(&top, kInput, kConstant, &[kUsageVendor + 0x01]);
    f.set_report_id(0x81);
    f.add_report_item(&top, kInput, kConstant, &[kUsageVendor + 0x02]);
    f.set_report_id(0x01);
    f.add_report_item(&top, kOutput, kVolatileConstant, &[kUsageVendor + 0x03]);
    f.set_report_id(0x10);
    f.add_report_item(&top, kOutput, kVolatileConstant, &[kUsageVendor + 0x04]);
    f.set_report_id(0x80);
    f.add_report_item(&top, kOutput, kVolatileConstant, &[kUsageVendor + 0x05]);
    f.set_report_id(0x82);
    f.add_report_item(&top, kOutput, kVolatileConstant, &[kUsageVendor + 0x06]);
    f.validate_collections(test_report_descriptors::nintendo_switch_pro_controller_usb());
}

#[test]
fn validate_details_xbox_adaptive_controller() {
    let mut f = Fixture::default();
    let mut gamepad_info = HidCollectionInfo::default();
    gamepad_info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopGamePad,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(!is_always_protected(
        &gamepad_info.usage,
        HidReportType::Input
    ));
    assert!(!is_always_protected(
        &gamepad_info.usage,
        HidReportType::Output
    ));
    assert!(!is_always_protected(
        &gamepad_info.usage,
        HidReportType::Feature
    ));
    gamepad_info.report_ids = vec![0x01, 0x02, 0x03, 0x04, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b];
    let mut keyboard_info = HidCollectionInfo::default();
    keyboard_info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopKeyboard,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(is_always_protected(
        &keyboard_info.usage,
        HidReportType::Input
    ));
    assert!(is_always_protected(
        &keyboard_info.usage,
        HidReportType::Output
    ));
    assert!(!is_always_protected(
        &keyboard_info.usage,
        HidReportType::Feature
    ));
    keyboard_info.report_ids = vec![0x05];
    f.add_top_collection_info(gamepad_info);
    f.add_top_collection_info(keyboard_info);
    f.validate_details(
        true,
        54,
        8,
        64,
        test_report_descriptors::microsoft_xbox_adaptive_controller_bluetooth(),
    );
}

#[test]
fn validate_collections_xbox_adaptive_controller() {
    let mut f = Fixture::default();
    let gamepad = f.add_top_collection(kUsageGenericDesktopGamePad, kCollectionTypeApplication);
    f.set_report_id(0x01);
    let left_stick = f.add_child(
        &gamepad,
        kUsageGenericDesktopPointer,
        kCollectionTypePhysical,
    );
    f.set_logical_and_physical_bounds(0, 0xffff, 0, 0);
    f.set_report_size_and_count(16, 2);
    f.add_report_item(
        &left_stick,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopX, kUsageGenericDesktopY],
    );
    let right_stick = f.add_child(
        &gamepad,
        kUsageGenericDesktopPointer,
        kCollectionTypePhysical,
    );
    f.add_report_item(
        &right_stick,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopZ, kUsageGenericDesktopRz],
    );
    f.set_logical_and_physical_bounds(0, 1023, 0, 0);
    f.set_report_size_and_count(10, 1);
    f.add_report_item(
        &gamepad,
        kInput,
        kAbsoluteVariable,
        &[kUsageSimulationBrake],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(6, 1);
    f.add_report_constant(&gamepad, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 1023, 0, 0);
    f.set_report_size_and_count(10, 1);
    f.add_report_item(
        &gamepad,
        kInput,
        kAbsoluteVariable,
        &[kUsageSimulationAccelerator],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(6, 1);
    f.add_report_constant(&gamepad, kInput, kConstant);
    f.set_logical_and_physical_bounds(1, 8, 0, 315);
    f.set_unit_and_unit_exponent(kUnitDegrees, 0);
    f.set_report_size_and_count(4, 1);
    f.add_report_item(
        &gamepad,
        kInput,
        kNullableAbsoluteVariable,
        &[kUsageGenericDesktopHatSwitch],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_unit_and_unit_exponent(0, 0);
    f.add_report_constant(&gamepad, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 15);
    f.add_report_item_range(
        &gamepad,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 1,
        kUsageButton + 15,
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(1, 1);
    f.add_report_constant(&gamepad, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.add_report_item(&gamepad, kInput, kAbsoluteVariable, &[kUsageConsumerACBack]);
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(7, 1);
    f.add_report_constant(&gamepad, kInput, kConstant);
    let left_stick2 = f.add_child(
        &gamepad,
        kUsageGenericDesktopPointer,
        kCollectionTypePhysical,
    );
    f.set_logical_and_physical_bounds(0, 0xffff, 0, 0);
    f.set_report_size_and_count(16, 2);
    f.add_report_item(
        &left_stick2,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopVx, kUsageGenericDesktopVy],
    );
    let right_stick2 = f.add_child(
        &gamepad,
        kUsageGenericDesktopPointer,
        kCollectionTypePhysical,
    );
    f.set_logical_and_physical_bounds(0, 0xffff, 0, 0);
    f.add_report_item(
        &right_stick2,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopVbrx, kUsageGenericDesktopVbry],
    );
    f.set_logical_and_physical_bounds(0, 1023, 0, 0);
    f.set_report_size_and_count(10, 1);
    f.add_report_item(
        &gamepad,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopVz],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(6, 1);
    f.add_report_constant(&gamepad, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 1023, 0, 0);
    f.set_report_size_and_count(10, 1);
    f.add_report_item(
        &gamepad,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopVbrz],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(6, 1);
    f.add_report_constant(&gamepad, kInput, kConstant);
    f.set_logical_and_physical_bounds(1, 8, 0, 315);
    f.set_unit_and_unit_exponent(kUnitDegrees, 0);
    f.set_report_size_and_count(4, 1);
    f.add_report_item(
        &gamepad,
        kInput,
        kNullableAbsoluteVariable,
        &[kUsageGenericDesktopDial],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_unit_and_unit_exponent(0, 0);
    f.add_report_constant(&gamepad, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 15);
    f.add_report_item_range(
        &gamepad,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 16,
        kUsageButton + 30,
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(1, 1);
    f.add_report_constant(&gamepad, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.add_report_item(
        &gamepad,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumerModeStep],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(7, 1);
    f.add_report_constant(&gamepad, kInput, kConstant);
    let consumer_collection =
        f.add_child(&gamepad, kUsageConsumerControl, kCollectionTypeApplication);
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_report_size_and_count(4, 1);
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0x81],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.add_report_constant(&consumer_collection, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0x84],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.add_report_constant(&consumer_collection, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0x85],
    );
    f.set_report_size_and_count(4, 1);
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0x99],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.add_report_constant(&consumer_collection, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0x9e],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xa1],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xa2],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xa3],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xa4],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xb9],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xba],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xbb],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xbe],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xc0],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xc1],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xc2],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xc3],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xc4],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xc5],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xc6],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xc7],
    );
    f.add_report_item(
        &consumer_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumer + 0xc8],
    );
    f.set_report_id(0x02);
    let mode_collection = f.add_child(&gamepad, kUsageConsumerControl, kCollectionTypeApplication);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 1);
    f.add_report_item(
        &mode_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageConsumerACHome],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.set_report_size_and_count(7, 1);
    f.add_report_constant(&mode_collection, kInput, kConstant);
    f.set_report_id(0x03);
    let pid_collection = f.add_child(&gamepad, kUsagePidSetEffectReport, kCollectionTypeLogical);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(4, 1);
    f.add_report_item(
        &pid_collection,
        kOutput,
        kAbsoluteVariable,
        &[kUsagePidDCEnableActuators],
    );
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.add_report_constant(&pid_collection, kOutput, kConstant);
    f.set_logical_and_physical_bounds(0, 100, 0, 0);
    f.set_report_size_and_count(8, 4);
    f.add_report_item(
        &pid_collection,
        kOutput,
        kAbsoluteVariable,
        &[kUsagePidMagnitude],
    );
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_unit_and_unit_exponent(kUnitSecond, 0x0e);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(
        &pid_collection,
        kOutput,
        kAbsoluteVariable,
        &[kUsagePidDuration],
    );
    f.add_report_item(
        &pid_collection,
        kOutput,
        kAbsoluteVariable,
        &[kUsagePidStartDelay],
    );
    f.set_unit_and_unit_exponent(0, 0);
    f.add_report_item(
        &pid_collection,
        kOutput,
        kAbsoluteVariable,
        &[kUsagePidLoopCount],
    );
    f.set_report_id(0x04);
    f.add_report_item(
        &gamepad,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDeviceBatteryStrength],
    );
    f.set_report_id(0x06);
    let report_06_collection = f.add_child(&gamepad, kUsageVendor + 0x01, kCollectionTypeLogical);
    f.set_logical_and_physical_bounds(0, 100, 0, 0);
    f.add_report_item(
        &report_06_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x01],
    );
    f.add_report_item(
        &report_06_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x02],
    );
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.add_report_item(
        &report_06_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x03],
    );
    f.set_report_size_and_count(8, 60);
    f.add_report_item(
        &report_06_collection,
        kFeature,
        kBufferedBytes,
        &[kUsageVendor + 0x04],
    );
    f.set_report_id(0x07);
    let report_07_collection = f.add_child(&gamepad, kUsageVendor + 0x02, kCollectionTypeLogical);
    f.set_logical_and_physical_bounds(0, 100, 0, 0);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(
        &report_07_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x05],
    );
    f.add_report_item(
        &report_07_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x06],
    );
    f.add_report_item(
        &report_07_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x07],
    );
    f.set_report_id(0x08);
    let report_08_collection = f.add_child(&gamepad, kUsageVendor + 0x03, kCollectionTypeLogical);
    f.add_report_item(
        &report_08_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x08],
    );
    f.add_report_item(
        &report_08_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x09],
    );
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.add_report_item(
        &report_08_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x0a],
    );
    f.set_report_id(0x09);
    let report_09_collection =
        f.add_child(&gamepad, kUsageVendor + 0x04, kCollectionTypeApplication);
    f.set_logical_and_physical_bounds(0, 100, 0, 0);
    f.add_report_item(
        &report_09_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x0b],
    );
    f.add_report_item(
        &report_09_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x0c],
    );
    f.add_report_item(
        &report_09_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x0d],
    );
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.add_report_item(
        &report_09_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x0e],
    );
    f.set_report_size_and_count(8, 60);
    f.add_report_item(
        &report_09_collection,
        kFeature,
        kBufferedBytes,
        &[kUsageVendor + 0x0f],
    );
    f.set_report_id(0x0a);
    let report_0a_collection =
        f.add_child(&gamepad, kUsageVendor + 0x05, kCollectionTypeApplication);
    f.set_logical_and_physical_bounds(0, 0x7fffffff, 0, 0);
    f.set_report_size_and_count(32, 1);
    f.add_report_item(
        &report_0a_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageVendor + 0x10],
    );
    f.add_report_item(
        &report_0a_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageVendor + 0x11],
    );
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_report_size_and_count(8, 2);
    f.add_report_item(
        &report_0a_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageVendor + 0x12],
    );
    f.set_report_size_and_count(8, 1);
    f.add_report_item(
        &report_0a_collection,
        kInput,
        kAbsoluteVariable,
        &[kUsageVendor + 0x13],
    );
    f.set_report_id(0x0b);
    let report_0b_collection = f.add_child(&gamepad, kUsageVendor + 0x06, kCollectionTypeLogical);
    f.set_logical_and_physical_bounds(0, 100, 0, 0);

    f.add_report_item(
        &report_0b_collection,
        kFeature,
        kAbsoluteVariable,
        &[kUsageVendor + 0x14],
    );
    f.set_report_id(0x05);
    let keyboard = f.add_top_collection(kUsageGenericDesktopKeyboard, kCollectionTypeApplication);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 8);
    f.add_report_item_range(
        &keyboard,
        kInput,
        kAbsoluteVariable,
        kUsageKeyboardLeftControl,
        kUsageKeyboardRightGui,
    );
    f.set_report_size_and_count(8, 1);
    f.add_report_constant(&keyboard, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 101, 0, 0);
    f.set_report_size_and_count(8, 6);
    f.add_report_item_range(
        &keyboard,
        kInput,
        kNonNullableArray,
        kUsageKeyboard,
        kUsageKeyboardApplication,
    );
    f.validate_collections(test_report_descriptors::microsoft_xbox_adaptive_controller_bluetooth());
}

#[test]
fn validate_details_nexus_player_controller() {
    let mut f = Fixture::default();
    let mut gamepad_info = HidCollectionInfo::default();
    gamepad_info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopGamePad,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(!is_always_protected(
        &gamepad_info.usage,
        HidReportType::Input
    ));
    assert!(!is_always_protected(
        &gamepad_info.usage,
        HidReportType::Output
    ));
    assert!(!is_always_protected(
        &gamepad_info.usage,
        HidReportType::Feature
    ));
    gamepad_info.report_ids = vec![0x01, 0x02];
    let mut status_info = HidCollectionInfo::default();
    status_info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopGamePad,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(!is_always_protected(
        &status_info.usage,
        HidReportType::Input
    ));
    assert!(!is_always_protected(
        &status_info.usage,
        HidReportType::Output
    ));
    assert!(!is_always_protected(
        &status_info.usage,
        HidReportType::Feature
    ));
    status_info.report_ids = vec![0x03];
    f.add_top_collection_info(gamepad_info);
    f.add_top_collection_info(status_info);
    f.validate_details(
        true,
        8,
        1,
        0,
        test_report_descriptors::nexus_player_controller(),
    );
}

#[test]
fn validate_collections_nexus_player_controller() {
    let mut f = Fixture::default();
    let gamepad = f.add_top_collection(kUsageGenericDesktopGamePad, kCollectionTypeApplication);
    f.set_report_id(0x01);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 11);
    f.add_report_item(
        &gamepad,
        kInput,
        kAbsoluteVariable,
        &[
            kUsageButton + 1,
            kUsageButton + 2,
            kUsageButton + 4,
            kUsageButton + 5,
            kUsageButton + 7,
            kUsageButton + 8,
            kUsageButton + 14,
            kUsageButton + 15,
            kUsageButton + 13,
            kUsageConsumerACBack,
            kUsageConsumerACHome,
        ],
    );
    f.set_report_size_and_count(1, 1);
    f.add_report_constant(&gamepad, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 7, 0, 315);
    f.set_unit_and_unit_exponent(kUnitDegrees, 0);
    f.set_report_size_and_count(4, 1);
    f.add_report_item(
        &gamepad,
        kInput,
        kNullableAbsoluteVariable,
        &[kUsageGenericDesktopHatSwitch],
    );
    f.set_unit_and_unit_exponent(0, 0);
    let axes_collection = f.add_child(&gamepad, kUsageGenericDesktop, kCollectionTypePhysical);
    f.set_logical_and_physical_bounds(0, 255, 0, 255);
    f.set_report_size_and_count(8, 6);
    f.add_report_item(
        &axes_collection,
        kInput,
        kAbsoluteVariable,
        &[
            kUsageGenericDesktopX,
            kUsageGenericDesktopY,
            kUsageGenericDesktopZ,
            kUsageGenericDesktopRz,
            kUsageSimulationBrake,
            kUsageSimulationAccelerator,
        ],
    );
    f.set_report_id(0x02);
    f.set_logical_and_physical_bounds(0, 1, 0, 255);
    f.set_report_size_and_count(1, 4);
    f.add_report_item(
        &gamepad,
        kOutput,
        kAbsoluteVariable,
        &[
            kUsageLedNumLock,
            kUsageLedCapsLock,
            kUsageLedScrollLock,
            kUsageLedCompose,
        ],
    );
    f.set_report_size_and_count(4, 1);
    f.add_report_constant(&gamepad, kOutput, kConstant);
    f.set_report_id(0x03);
    let status = f.add_top_collection(kUsageGenericDesktopGamePad, kCollectionTypeApplication);
    f.set_logical_and_physical_bounds(0, 255, 0, 255);
    f.set_report_size_and_count(8, 1);
    f.add_report_item(
        &status,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDeviceBatteryStrength],
    );
    f.set_report_size_and_count(8, 6);
    f.add_report_item(&status, kInput, kAbsoluteVariable, &[0xffbcbdad]);
    f.validate_collections(test_report_descriptors::nexus_player_controller());
}

#[test]
fn validate_details_steam_controller_keyboard() {
    let mut f = Fixture::default();
    let mut info = HidCollectionInfo::default();
    info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopKeyboard,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(is_always_protected(&info.usage, HidReportType::Input));
    assert!(is_always_protected(&info.usage, HidReportType::Output));
    assert!(!is_always_protected(&info.usage, HidReportType::Feature));
    f.add_top_collection_info(info);
    f.validate_details(
        false,
        8,
        1,
        0,
        test_report_descriptors::steam_controller_keyboard(),
    );
}

#[test]
fn validate_collections_steam_controller_keyboard() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageGenericDesktopKeyboard, kCollectionTypeApplication);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 8);
    f.add_report_item_range(
        &top,
        kInput,
        kAbsoluteVariable,
        kUsageKeyboardLeftControl,
        kUsageKeyboardRightGui,
    );
    f.set_report_size_and_count(8, 1);
    f.add_report_constant(&top, kInput, kConstantArray);
    f.set_report_size_and_count(1, 5);
    f.add_report_item_range(
        &top,
        kOutput,
        kAbsoluteVariable,
        kUsageLedNumLock,
        kUsageLedKana,
    );
    f.set_report_size_and_count(3, 1);
    f.add_report_constant(&top, kOutput, kConstantArray);
    f.set_report_size_and_count(8, 6);
    f.set_logical_and_physical_bounds(0, 101, 0, 0);
    f.add_report_item_range(
        &top,
        kInput,
        kNonNullableArray,
        kUsageKeyboard,
        kUsageKeyboardApplication,
    );
    f.validate_collections(test_report_descriptors::steam_controller_keyboard());
}

#[test]
fn validate_details_steam_controller_mouse() {
    let mut f = Fixture::default();
    let mut info = HidCollectionInfo::default();
    info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopMouse,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(is_always_protected(&info.usage, HidReportType::Input));
    assert!(is_always_protected(&info.usage, HidReportType::Output));
    assert!(!is_always_protected(&info.usage, HidReportType::Feature));
    f.add_top_collection_info(info);
    f.validate_details(
        false,
        4,
        0,
        0,
        test_report_descriptors::steam_controller_mouse(),
    );
}

#[test]
fn validate_collections_steam_controller_mouse() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageGenericDesktopMouse, kCollectionTypeApplication);
    let pointer = f.add_child(&top, kUsageGenericDesktopPointer, kCollectionTypePhysical);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 5);
    f.add_report_item_range(
        &pointer,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 1,
        kUsageButton + 5,
    );
    f.set_report_size_and_count(3, 1);
    f.add_report_constant(&pointer, kInput, kConstantArray);
    f.set_logical_and_physical_bounds(-127, 127, 0, 0);
    f.set_report_size_and_count(8, 3);
    f.add_report_item(
        &pointer,
        kInput,
        kRelativeVariable,
        &[
            kUsageGenericDesktopX,
            kUsageGenericDesktopY,
            kUsageGenericDesktopWheel,
        ],
    );
    f.validate_collections(test_report_descriptors::steam_controller_mouse());
}

#[test]
fn validate_details_steam_controller_vendor() {
    let mut f = Fixture::default();
    let mut info = HidCollectionInfo::default();
    info.usage = HidUsageAndPage {
        usage: 0x01,
        usage_page: mojom::kPageVendor,
    };
    assert!(!is_always_protected(&info.usage, HidReportType::Input));
    assert!(!is_always_protected(&info.usage, HidReportType::Output));
    assert!(!is_always_protected(&info.usage, HidReportType::Feature));
    f.add_top_collection_info(info);
    f.validate_details(
        false,
        64,
        64,
        64,
        test_report_descriptors::steam_controller_vendor(),
    );
}

#[test]
fn validate_collections_steam_controller_vendor() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageVendor + 0x01, kCollectionTypeApplication);
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_report_size_and_count(8, 64);
    f.add_report_item(&top, kInput, kAbsoluteVariable, &[kUsageVendor + 0x01]);
    f.add_report_item(&top, kOutput, kAbsoluteVariable, &[kUsageVendor + 0x01]);
    f.add_report_item(&top, kFeature, kAbsoluteVariable, &[kUsageVendor + 0x01]);
    f.validate_collections(test_report_descriptors::steam_controller_vendor());
}

#[test]
fn validate_details_x_skills_usb_adapter() {
    let mut f = Fixture::default();
    let mut info = HidCollectionInfo::default();
    info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopJoystick,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(!is_always_protected(&info.usage, HidReportType::Input));
    assert!(!is_always_protected(&info.usage, HidReportType::Output));
    assert!(!is_always_protected(&info.usage, HidReportType::Feature));
    f.add_top_collection_info(info);
    f.validate_details(
        false,
        7,
        4,
        0,
        test_report_descriptors::x_skills_usb_adapter(),
    );
}

#[test]
fn validate_collections_x_skills_usb_adapter() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageGenericDesktopJoystick, kCollectionTypeApplication);
    f.set_logical_and_physical_bounds(0, 1, 0, 1);
    f.set_report_size_and_count(1, 12);
    f.add_report_item_range(
        &top,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 1,
        kUsageButton + 12,
    );
    f.set_report_size_and_count(1, 4);
    f.add_report_constant(&top, kInput, kConstant);
    f.set_logical_and_physical_bounds(0, 255, 0, 255);
    f.set_report_size_and_count(8, 4);
    f.add_report_item(
        &top,
        kInput,
        kAbsoluteVariable,
        &[
            kUsageGenericDesktopX,
            kUsageGenericDesktopY,
            kUsageGenericDesktopRz,
            kUsageGenericDesktopZ,
        ],
    );
    f.set_logical_and_physical_bounds(0, 15, 0, 15);
    f.set_report_size_and_count(4, 2);
    f.add_report_item(
        &top,
        kInput,
        kAbsoluteVariable,
        &[kUsageGenericDesktopRx, kUsageGenericDesktopRy],
    );
    f.set_report_size_and_count(8, 4);
    f.add_report_item_range(
        &top,
        kOutput,
        kAbsoluteVariable,
        kUsageVendor + 0x01,
        kUsageVendor + 0x04,
    );
    f.validate_collections(test_report_descriptors::x_skills_usb_adapter());
}

#[test]
fn validate_details_belkin_nostromo_keyboard() {
    let mut f = Fixture::default();
    let mut info = HidCollectionInfo::default();
    info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopKeyboard,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(is_always_protected(&info.usage, HidReportType::Input));
    assert!(is_always_protected(&info.usage, HidReportType::Output));
    assert!(!is_always_protected(&info.usage, HidReportType::Feature));
    f.add_top_collection_info(info);
    f.validate_details(
        false,
        8,
        0,
        0,
        test_report_descriptors::belkin_nostromo_keyboard(),
    );
}

#[test]
fn validate_collections_belkin_nostromo_keyboard() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageGenericDesktopKeyboard, kCollectionTypeApplication);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 8);
    f.add_report_item_range(
        &top,
        kInput,
        kAbsoluteVariable,
        kUsageKeyboardLeftControl,
        kUsageKeyboardRightGui,
    );
    f.set_report_size_and_count(8, 1);
    f.add_report_constant(&top, kInput, kConstantArray);
    f.set_logical_and_physical_bounds(0, 101, 0, 0);
    f.set_report_size_and_count(8, 6);
    f.add_report_item_range(
        &top,
        kInput,
        kNonNullableArray,
        kUsageKeyboard,
        kUsageKeyboardApplication,
    );
    f.validate_collections(test_report_descriptors::belkin_nostromo_keyboard());
}

#[test]
fn validate_details_belkin_nostromo_mouse_and_extra() {
    let mut f = Fixture::default();
    let mut info = HidCollectionInfo::default();
    info.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopMouse,
        usage_page: mojom::kPageGenericDesktop,
    };
    assert!(is_always_protected(&info.usage, HidReportType::Input));
    assert!(is_always_protected(&info.usage, HidReportType::Output));
    assert!(!is_always_protected(&info.usage, HidReportType::Feature));
    f.add_top_collection_info(info);
    f.validate_details(
        false,
        4,
        1,
        0,
        test_report_descriptors::belkin_nostromo_mouse_and_extra(),
    );
}

#[test]
fn validate_collections_belkin_nostromo_mouse_and_extra() {
    let mut f = Fixture::default();
    let top = f.add_top_collection(kUsageGenericDesktopMouse, kCollectionTypeApplication);
    let pointer = f.add_child(&top, kUsageGenericDesktopPointer, kCollectionTypePhysical);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 3);
    f.add_report_item_range(
        &pointer,
        kInput,
        kAbsoluteVariable,
        kUsageButton + 1,
        kUsageButton + 3,
    );
    f.set_report_size_and_count(5, 1);
    f.add_report_constant(&pointer, kInput, kConstantArray);
    f.set_logical_and_physical_bounds(-127, 127, 0, 0);
    f.set_report_size_and_count(8, 3);
    f.add_report_item(
        &pointer,
        kInput,
        kRelativeVariable,
        &[
            kUsageGenericDesktopX,
            kUsageGenericDesktopY,
            kUsageGenericDesktopWheel,
        ],
    );
    f.set_logical_and_physical_bounds(0, 1, 0, 1);
    f.set_report_size_and_count(1, 3);
    f.add_report_item_range(
        &pointer,
        kOutput,
        kAbsoluteVariable,
        kUsageLedNumLock,
        kUsageLedScrollLock,
    );
    f.set_report_size_and_count(5, 1);
    f.add_report_constant(&pointer, kOutput, kConstantArray);
    f.validate_collections(test_report_descriptors::belkin_nostromo_mouse_and_extra());
}

#[test]
fn validate_details_jabra_link380c() {
    let mut f = Fixture::default();
    let mut telephony_info = HidCollectionInfo::default();
    telephony_info.usage = HidUsageAndPage {
        usage: 0x05,
        usage_page: mojom::kPageTelephony,
    };
    assert!(!is_always_protected(
        &telephony_info.usage,
        HidReportType::Input
    ));
    assert!(!is_always_protected(
        &telephony_info.usage,
        HidReportType::Output
    ));
    assert!(!is_always_protected(
        &telephony_info.usage,
        HidReportType::Feature
    ));
    telephony_info.report_ids = vec![0x02];
    let mut vendor_info = HidCollectionInfo::default();
    vendor_info.usage = HidUsageAndPage {
        usage: 0x01,
        usage_page: mojom::kPageVendor,
    };
    assert!(!is_always_protected(
        &vendor_info.usage,
        HidReportType::Input
    ));
    assert!(!is_always_protected(
        &vendor_info.usage,
        HidReportType::Output
    ));
    assert!(!is_always_protected(
        &vendor_info.usage,
        HidReportType::Feature
    ));
    vendor_info.report_ids = vec![0x05, 0x04];
    let mut consumer_info = HidCollectionInfo::default();
    consumer_info.usage = HidUsageAndPage {
        usage: 0x01,
        usage_page: mojom::kPageConsumer,
    };
    assert!(!is_always_protected(
        &consumer_info.usage,
        HidReportType::Input
    ));
    assert!(!is_always_protected(
        &consumer_info.usage,
        HidReportType::Output
    ));
    assert!(!is_always_protected(
        &consumer_info.usage,
        HidReportType::Feature
    ));
    consumer_info.report_ids = vec![0x01];
    f.add_top_collection_info(telephony_info);
    f.add_top_collection_info(vendor_info);
    f.add_top_collection_info(consumer_info);
    f.validate_details(true, 62, 62, 1, test_report_descriptors::jabra_link380c());
}

#[test]
fn validate_collections_jabra_link380c() {
    let mut f = Fixture::default();
    let telephony = f.add_top_collection(kUsageTelephonyHeadset, kCollectionTypeApplication);
    f.set_report_id(0x02);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 3);
    f.add_report_item(
        &telephony,
        kInput,
        kConstantAbsoluteVariablePreferredState,
        &[
            kUsageTelephonyHookSwitch,
            kUsageTelephonyLineBusyTone,
            kUsageTelephonyLine,
        ],
    );
    f.set_report_size_and_count(1, 4);
    f.add_report_item(
        &telephony,
        kInput,
        kConstantRelativeVariable,
        &[
            kUsageTelephonyPhoneMute,
            kUsageTelephonyFlash,
            kUsageTelephonyRedial,
            kUsageTelephonySpeedDial,
        ],
    );
    let keypad = f.add_child(&telephony, kUsageTelephonyKeyPad, kCollectionTypeLogical);
    f.set_logical_and_physical_bounds(0, 12, 0, 0);
    f.set_report_size_and_count(4, 1);
    f.add_report_item_range(
        &keypad,
        kInput,
        kNullableArray,
        kUsageTelephonyPhoneKey0,
        kUsageTelephonyPhoneKeyPound,
    );
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 1);
    f.add_report_item(
        &telephony,
        kInput,
        kAbsoluteVariable,
        &[kUsageTelephonyProgrammableButton],
    );
    f.set_report_size_and_count(1, 4);
    f.add_report_constant(&telephony, kInput, kConstantArray);
    f.set_report_size_and_count(1, 7);
    f.add_report_item(
        &telephony,
        kOutput,
        kAbsoluteVariablePreferredState,
        &[
            kUsageLedOffHook,
            kUsageLedSpeaker,
            kUsageLedMute,
            kUsageLedRing,
            kUsageLedHold,
            kUsageLedMicrophone,
            kUsageLedOnLine,
        ],
    );
    f.set_report_size_and_count(1, 1);
    f.add_report_item(
        &telephony,
        kOutput,
        kAbsoluteVariablePreferredState,
        &[kUsageTelephonyRinger],
    );
    f.set_report_size_and_count(1, 8);
    f.add_report_constant(&telephony, kOutput, kConstantArray);
    let vendor = f.add_top_collection(kUsageVendor + 1, kCollectionTypeApplication);
    f.set_report_id(0x05);
    f.set_logical_and_physical_bounds(0, 255, 0, 0);
    f.set_report_size_and_count(8, 62);
    f.add_report_item(&vendor, kOutput, kBufferedBytes, &[kUsageVendor + 1]);
    f.add_report_item(&vendor, kInput, kBufferedBytes, &[kUsageVendor + 1]);
    f.set_report_id(0x04);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 4);
    f.add_report_item(
        &vendor,
        kInput,
        kConstantAbsoluteVariablePreferredState,
        &[
            kUsageVendor30 + 0x20,
            kUsageVendor30 + 0xfffb,
            kUsageVendor30 + 0x97,
            kUsageVendor30 + 0x2a,
        ],
    );
    f.set_report_size_and_count(1, 5);
    f.add_report_item(
        &vendor,
        kInput,
        kConstantRelativeVariable,
        &[
            kUsageVendor30 + 0x2f,
            kUsageVendor30 + 0x21,
            kUsageVendor30 + 0x24,
            kUsageVendor30 + 0xfffd,
            kUsageVendor30 + 0x50,
        ],
    );
    let vendor_child = f.add_child(&vendor, kUsageVendor30 + 6, kCollectionTypeLogical);
    f.set_logical_and_physical_bounds(0, 12, 0, 0);
    f.set_report_size_and_count(4, 1);
    f.add_report_item_range(
        &vendor_child,
        kInput,
        kNullableArray,
        kUsageVendor30 + 0xb0,
        kUsageVendor30 + 0xbb,
    );
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 1);
    f.add_report_item(
        &vendor,
        kInput,
        kConstantAbsoluteVariablePreferredState,
        &[kUsageVendor30 + 0xfffc],
    );
    f.set_report_size_and_count(1, 2);
    f.add_report_constant(&vendor, kInput, kConstantArray);
    f.set_report_size_and_count(1, 7);
    f.add_report_item(
        &vendor,
        kOutput,
        kAbsoluteVariablePreferredState,
        &[
            kUsageVendor40 + 0x17,
            kUsageVendor40 + 0xfffb,
            kUsageVendor40 + 0x09,
            kUsageVendor40 + 0x18,
            kUsageVendor40 + 0x20,
            kUsageVendor40 + 0x21,
            kUsageVendor40 + 0x2a,
        ],
    );
    f.set_report_size_and_count(1, 1);
    f.add_report_item(
        &vendor,
        kOutput,
        kAbsoluteVariablePreferredState,
        &[kUsageVendor30 + 0x9e],
    );
    f.set_report_size_and_count(1, 8);
    f.add_report_constant(&vendor, kOutput, kConstantArray);
    f.set_report_size_and_count(1, 1);
    f.add_report_item(
        &vendor,
        kFeature,
        kAbsoluteVariablePreferredState,
        &[kUsageVendor30 + 0xffff],
    );
    f.set_report_size_and_count(1, 7);
    f.add_report_constant(&vendor, kFeature, kConstantArray);
    let consumer = f.add_top_collection(kUsageConsumerControl, kCollectionTypeApplication);
    f.set_report_id(0x01);
    f.set_logical_and_physical_bounds(0, 1, 0, 0);
    f.set_report_size_and_count(1, 9);
    f.add_report_item(
        &consumer,
        kInput,
        kAbsoluteVariable,
        &[
            kUsageConsumerVolumeDecrement,
            kUsageConsumerVolumeIncrement,
            kUsageConsumerMute,
            kUsageConsumerPlayPause,
            kUsageConsumerStop,
            kUsageConsumerScanNextTrack,
            kUsageConsumerScanPreviousTrack,
            kUsageConsumerFastForward,
            kUsageConsumerRewind,
        ],
    );
    f.set_report_size_and_count(1, 7);
    f.add_report_constant(&consumer, kInput, kConstantArray);
    f.validate_collections(test_report_descriptors::jabra_link380c());
}

#[test]
fn invalid_report_size_permitted() {
    let mut f = Fixture::default();
    // Report size can be at most 32 bits. However, some devices specify larger
    // sizes. Make sure an invalid report is still reflected in the maximum
    // report size. The descriptor below describes a report with one 128-bit
    // constant field.
    const kInvalidReportSizeDescriptor: &[u8] = &[
        0xA0, // Collection
        0x95, 0x01, //   Report Count (1)
        0x75, 0x80, //   Report Size (128)
        0x90, //   Output
    ];
    let report_descriptor_data = kInvalidReportSizeDescriptor;
    let mut info = HidCollectionInfo::default();
    info.usage = HidUsageAndPage {
        usage: 0,
        usage_page: 0,
    };
    f.add_top_collection_info(info);
    // Maximum report sizes should include the invalid report.
    f.validate_details(false, 0, 16, 0, report_descriptor_data);

    // The report item with invalid size should still be included in the
    // collection info.
    let top = f.add_top_collection(0, kCollectionTypePhysical);
    f.set_report_size_and_count(128, 1);
    f.add_report_constant(&top, kOutput, kNonNullableArray);
    f.validate_collections(report_descriptor_data);
}

#[test]
fn reasonably_huge_report_not_ignored() {
    let mut f = Fixture::default();
    // The descriptor below defines a 2^16-1 byte output report. Larger reports
    // are considered unreasonable and are ignored in the max report size
    // calculation.
    const kReasonablyHugeReportDescriptor: &[u8] = &[
        0xA0, // Collection
        0x96, 0xff, 0xff, //   Report Count (65535)
        0x75, 0x08, //   Report Size (8)
        0x90, //   Output
    ];
    let report_descriptor_data = kReasonablyHugeReportDescriptor;
    let mut info = HidCollectionInfo::default();
    info.usage = HidUsageAndPage {
        usage: 0,
        usage_page: 0,
    };
    f.add_top_collection_info(info);
    // Maximum report sizes should include the huge report.
    f.validate_details(false, 0, 65535, 0, report_descriptor_data);

    let top = f.add_top_collection(0, kCollectionTypePhysical);
    f.set_report_size_and_count(8, 65535);
    f.add_report_constant(&top, kOutput, kNonNullableArray);
    f.validate_collections(report_descriptor_data);
}

#[test]
fn unreasonably_huge_report_ignored() {
    let mut f = Fixture::default();
    // The descriptor below defines a 2^16 byte output report. The report is
    // larger than the maximum report size considered reasonable and will be
    // ignored when computing the max report size.
    const kUnreasonablyHugeReportDescriptor: &[u8] = &[
        0xA0, // Collection
        0x97, 0x00, 0x00, 0x01, 0x00, //   Report Count (65536)
        0x75, 0x08, //   Report Size (8)
        0x90, //   Output
    ];
    let report_descriptor_data = kUnreasonablyHugeReportDescriptor;
    let mut info = HidCollectionInfo::default();
    info.usage = HidUsageAndPage {
        usage: 0,
        usage_page: 0,
    };
    f.add_top_collection_info(info);
    // Maximum report sizes should not be affected by the huge report.
    f.validate_details(false, 0, 0, 0, report_descriptor_data);

    // The unreasonably huge report item should still be included in the
    // collection info.
    let top = f.add_top_collection(0, kCollectionTypePhysical);
    f.set_report_size_and_count(8, 65536);
    f.add_report_constant(&top, kOutput, kNonNullableArray);
    f.validate_collections(report_descriptor_data);
}

#[test]
fn highly_nested_report_limits_depth() {
    let mut f = Fixture::default();
    // The HID report descriptor parser sets a maximum depth to prevent issues
    // with descriptors that define many nested collections. The descriptor below
    // nests a single constant inside 51 collections.
    const kHighlyNestedReportDescriptor: &[u8] = &[
        0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0,
        0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0,
        0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0,
        0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0x95, 0x01, // Report Count (1)
        0x75, 0x08, // Report Size (8)
        0x90, // Output
    ];
    let report_descriptor_data = kHighlyNestedReportDescriptor;
    let mut info = HidCollectionInfo::default();
    info.usage = HidUsageAndPage {
        usage: 0,
        usage_page: 0,
    };
    f.add_top_collection_info(info);
    // The item in the innermost collection should still be reflected in the
    // maximum report size.
    f.validate_details(false, 0, 1, 0, report_descriptor_data);

    // Construct nested collections up to the depth limit. The item from the
    // innermost collection should be propagated to all its parents even though
    // the depth limit has been reached.
    let mut parent = f.add_top_collection(0, kCollectionTypePhysical);
    for _ in 1..50 {
        parent = f.add_child(&parent, 0, kCollectionTypePhysical);
    }
    f.set_report_size_and_count(8, 1);
    f.add_report_constant(&parent, kOutput, kNonNullableArray);
    f.validate_collections(report_descriptor_data);
}

#[test]
fn extra_end_collection_ignored() {
    let mut f = Fixture::default();
    // When the report descriptor parser encounters an End Collection item,
    // it should decrement the collection depth only if a matching Collection
    // item was previously encountered. If no Collection item was encountered,
    // the End Collection item should be ignored.
    const kExtraEndCollectionDescriptor: &[u8] = &[
        0xC0, // End Collection
        0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0,
        0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0,
        0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0,
        0xA0, 0xA0, 0xA0, 0xA0, 0xA0, 0xA0,
    ];

    // Construct nested collections up to the depth limit. If the extra End
    // Collection item was ignored, the depth limit should have prevented the
    // innermost collection from being created.
    let mut parent = f.add_top_collection(0, kCollectionTypePhysical);
    for _ in 1..50 {
        parent = f.add_child(&parent, 0, kCollectionTypePhysical);
    }
    f.validate_collections(kExtraEndCollectionDescriptor);
}

#[test]
fn zero_byte_logical_min_max() {
    let mut f = Fixture::default();
    // clang-format off
    const kZeroByteLogicalMinMaxDescriptor: &[u8] = &[
        0x05, 0x01, // Usage Page (Generic Desktop Ctrls)
        0x09, 0x04, // Usage (Joystick)
        0xA1, 0x01, // Collection (Application)
        0x75, 0x08, //   Report Size (8)
        0x95, 0x01, //   Report Count (1)
        0x09, 0x30, //   Usage (X)
        0x14, //   Logical Minimum (0)
        0x24, //   Logical Maximum (0)
        0x34, //   Physical Minimum (0)
        0x44, //   Physical Maximum (0)
        0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No
        //   Null Position)
        0xC0, // End Collection
    ];
    // clang-format on

    let top = f.add_top_collection(kUsageGenericDesktopJoystick, kCollectionTypeApplication);
    f.set_report_size_and_count(8, 1);
    f.set_logical_and_physical_bounds(0, 0, 0, 0);
    f.add_report_item(&top, kInput, kAbsoluteVariable, &[kUsageGenericDesktopX]);
    f.validate_collections(kZeroByteLogicalMinMaxDescriptor);
}

#[test]
fn one_byte_logical_min_max() {
    let mut f = Fixture::default();
    // clang-format off
    const kOneByteLogicalMinMaxDescriptor: &[u8] = &[
        0x05, 0x01, // Usage Page (Generic Desktop Ctrls)
        0x09, 0x04, // Usage (Joystick)
        0xA1, 0x01, // Collection (Application)
        0x75, 0x08, //   Report Size (8)
        0x95, 0x01, //   Report Count (1)
        0x09, 0x30, //   Usage (X)
        0x15, 0x81, //   Logical Minimum (-127)
        0x25, 0x7F, //   Logical Maximum (127)
        0x35, 0x81, //   Physical Minimum (-127)
        0x45, 0x7F, //   Physical Maximum (127)
        0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No
        //   Null Position)
        0xC0, // End Collection
    ];
    // clang-format on

    let top = f.add_top_collection(kUsageGenericDesktopJoystick, kCollectionTypeApplication);
    f.set_report_size_and_count(8, 1);
    f.set_logical_and_physical_bounds(-127, 127, -127, 127);
    f.add_report_item(&top, kInput, kAbsoluteVariable, &[kUsageGenericDesktopX]);
    f.validate_collections(kOneByteLogicalMinMaxDescriptor);
}

#[test]
fn two_byte_logical_min_max() {
    let mut f = Fixture::default();
    // clang-format off
    const kTwoByteLogicalMinMaxDescriptor: &[u8] = &[
        0x05, 0x01, // Usage Page (Generic Desktop Ctrls)
        0x09, 0x04, // Usage (Joystick)
        0xA1, 0x01, // Collection (Application)
        0x75, 0x10, //   Report Size (16)
        0x95, 0x01, //   Report Count (1)
        0x09, 0x30, //   Usage (X)
        0x16, 0x01, 0x80, //   Logical Minimum (-32767)
        0x26, 0xFF, 0x7F, //   Logical Maximum (32767)
        0x36, 0x01, 0x80, //   Physical Minimum (-32767)
        0x46, 0xFF, 0x7F, //   Physical Maximum (32767)
        0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred
        //   State,No Null Position)
        0xC0, // End Collection
    ];
    // clang-format on

    let top = f.add_top_collection(kUsageGenericDesktopJoystick, kCollectionTypeApplication);
    f.set_report_size_and_count(16, 1);
    f.set_logical_and_physical_bounds(-32767, 32767, -32767, 32767);
    f.add_report_item(&top, kInput, kAbsoluteVariable, &[kUsageGenericDesktopX]);
    f.validate_collections(kTwoByteLogicalMinMaxDescriptor);
}

#[test]
fn four_byte_logical_min_max() {
    let mut f = Fixture::default();
    // clang-format off
    const kFourByteLogicalMinMaxDescriptor: &[u8] = &[
        0x05, 0x01, // Usage Page (Generic Desktop Ctrls)
        0x09, 0x04, // Usage (Joystick)
        0xA1, 0x01, // Collection (Application)
        0x75, 0x20, //   Report Size (32)
        0x95, 0x01, //   Report Count (1)
        0x09, 0x30, //   Usage (X)
        0x17, 0x01, 0x00, 0x00, 0x80, //   Logical Minimum (-2147483647)
        0x27, 0xFF, 0xFF, 0xFF, 0x7F, //   Logical Maximum (2147483647)
        0x37, 0x01, 0x00, 0x00, 0x80, //   Physical Minimum (-2147483647)
        0x47, 0xFF, 0xFF, 0xFF, 0x7F, //   Physical Maximum (2147483647)
        0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,
        //   Preferred State,No Null Position)
        0xC0, // End Collection
    ];
    // clang-format on

    let top = f.add_top_collection(kUsageGenericDesktopJoystick, kCollectionTypeApplication);
    f.set_report_size_and_count(32, 1);
    f.set_logical_and_physical_bounds(-2147483647, 2147483647, -2147483647, 2147483647);
    f.add_report_item(&top, kInput, kAbsoluteVariable, &[kUsageGenericDesktopX]);
    f.validate_collections(kFourByteLogicalMinMaxDescriptor);
}

#[test]
fn report_id_before_first_collection() {
    let mut f = Fixture::default();
    // Report ID is a global item and stays in effect until it is changed, so a
    // Report ID item that precedes the first Collection item still applies to the
    // reports within that collection.
    // clang-format off
    const kReportIdBeforeFirstCollectionDescriptor: &[u8] = &[
        0x85, 0x01, // Report ID (1)
        0x05, 0x01, // Usage Page (Generic Desktop Ctrls)
        0x09, 0x06, // Usage (Keyboard)
        0xA1, 0x01, // Collection (Application)
        0x75, 0x08, //   Report Size (8)
        0x95, 0x02, //   Report Count (2)
        0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No
        //   Null Position)
        0xC0, // End Collection
    ];
    // clang-format on
    let report_descriptor_data = kReportIdBeforeFirstCollectionDescriptor;

    let mut keyboard = HidCollectionInfo::default();
    keyboard.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopKeyboard,
        usage_page: mojom::kPageGenericDesktop,
    };
    keyboard.report_ids = vec![0x01];
    f.add_top_collection_info(keyboard);
    f.validate_details(true, 2, 0, 0, report_descriptor_data);

    let top = f.add_top_collection(kUsageGenericDesktopKeyboard, kCollectionTypeApplication);
    f.set_report_id(0x01);
    f.set_report_size_and_count(8, 2);
    f.add_report_constant(&top, kInput, kAbsoluteVariable);
    f.validate_collections(report_descriptor_data);
}

#[test]
fn report_id_out_of_range() {
    let mut f = Fixture::default();
    // Valid report IDs are 1 to 255. Report ID zero is reserved for devices that
    // do not use report IDs, and a value wider than one byte would be truncated,
    // so both leave report ID 1 in effect for all three report items.
    // clang-format off
    const kReportIdOutOfRangeDescriptor: &[u8] = &[
        0x85, 0x01, // Report ID (1)
        0x05, 0x01, // Usage Page (Generic Desktop Ctrls)
        0x09, 0x06, // Usage (Keyboard)
        0xA1, 0x01, // Collection (Application)
        0x75, 0x08, //   Report Size (8)
        0x95, 0x02, //   Report Count (2)
        0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No
        //   Null Position)
        0x85, 0x00, //   Report ID (0)
        0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No
        //   Null Position)
        0x86, 0x00, 0x01, //   Report ID (256)
        0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No
        //   Null Position)
        0xC0, // End Collection
    ];
    // clang-format on
    let report_descriptor_data = kReportIdOutOfRangeDescriptor;

    let mut keyboard = HidCollectionInfo::default();
    keyboard.usage = HidUsageAndPage {
        usage: mojom::kGenericDesktopKeyboard,
        usage_page: mojom::kPageGenericDesktop,
    };
    keyboard.report_ids.push(1);
    f.add_top_collection_info(keyboard);
    f.validate_details(true, 6, 0, 0, report_descriptor_data);

    let top = f.add_top_collection(kUsageGenericDesktopKeyboard, kCollectionTypeApplication);
    f.set_report_id(1);
    f.set_report_size_and_count(8, 2);
    f.add_report_constant(&top, kInput, kAbsoluteVariable);
    f.add_report_constant(&top, kInput, kAbsoluteVariable);
    f.add_report_constant(&top, kInput, kAbsoluteVariable);
    f.validate_collections(report_descriptor_data);
}

#[test]
fn report_descriptor_too_large() {
    let mut f = Fixture::default();
    // A large report descriptor where every byte is 0xA0 (start collection).
    let large_report_descriptor: Vec<u8> = vec![0xA0; 65536];

    // Parsing fails to return any collections because the descriptor is too long.
    f.validate_collections(&large_report_descriptor);
}
