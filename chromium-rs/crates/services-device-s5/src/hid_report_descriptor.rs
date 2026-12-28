// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/hid/hid_report_descriptor.h` and
//! `hid_report_descriptor.cc`. The C++ files are in no slice, so this module
//! is only here for the tests of this crate, which parse report descriptors
//! through `HidReportDescriptor`. The module is public, since it is the only
//! way to reach the parser from outside.

use std::rc::Rc;

use chromium_mojom::services::device::public::mojom::hid::HidCollectionInfo;

use crate::hid_collection::HidCollection;
use crate::hid_report_descriptor_item::HidReportDescriptorItem;

/// A report descriptor larger than this is not parsed, as in C++.
const MAX_REPORT_DESCRIPTOR_SIZE_BYTES: usize = 65535;
const BITS_PER_BYTE: usize = 8;

/// The result of `HidReportDescriptor::get_details`: the top-level collections,
/// whether a report ID is used, and the maximum input, output and feature report
/// sizes in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HidReportDescriptorDetails {
    pub top_level_collections: Vec<HidCollectionInfo>,
    pub has_report_id: bool,
    pub max_input_report_bytes: usize,
    pub max_output_report_bytes: usize,
    pub max_feature_report_bytes: usize,
}

/// A parsed HID report descriptor.
#[derive(Debug)]
pub struct HidReportDescriptor {
    collections: Vec<Rc<HidCollection>>,
}

impl HidReportDescriptor {
    /// Parses `bytes` into the top-level collections. A descriptor larger than
    /// 65535 bytes gives no collections.
    pub fn new(bytes: &[u8]) -> Self {
        let mut items: Vec<Box<HidReportDescriptorItem>> = Vec::new();
        if bytes.len() <= MAX_REPORT_DESCRIPTOR_SIZE_BYTES {
            let mut header_index = 0;
            while header_index < bytes.len() {
                // The slice is never empty here, so `create` does not fail.
                let Some(rest) = bytes.get(header_index..) else {
                    break;
                };
                let Some(item) = HidReportDescriptorItem::create(rest) else {
                    break;
                };
                header_index += item.get_size();
                items.push(item);
            }
        }
        Self {
            collections: HidCollection::build_collections(&items),
        }
    }

    /// The top-level collections, in the order of the descriptor.
    pub fn collections(&self) -> &[Rc<HidCollection>] {
        &self.collections
    }

    /// Returns the top-level collections in mojom form, whether a report ID is
    /// used, and the maximum report sizes in bytes.
    pub fn get_details(&self) -> HidReportDescriptorDetails {
        let mut max_input_report_bits = 0;
        let mut max_output_report_bits = 0;
        let mut max_feature_report_bits = 0;
        let mut has_report_id = false;
        let mut top_level_collections = Vec::new();

        for collection in &self.collections {
            let (input_bits, output_bits, feature_bits) = collection.get_max_report_sizes();
            top_level_collections.push(collection.to_mojo());
            if collection.has_report_id() {
                has_report_id = true;
            }
            max_input_report_bits = max_input_report_bits.max(input_bits);
            max_output_report_bits = max_output_report_bits.max(output_bits);
            max_feature_report_bits = max_feature_report_bits.max(feature_bits);
        }

        // Convert bits into bytes.
        HidReportDescriptorDetails {
            top_level_collections,
            has_report_id,
            max_input_report_bytes: max_input_report_bits / BITS_PER_BYTE,
            max_output_report_bytes: max_output_report_bits / BITS_PER_BYTE,
            max_feature_report_bytes: max_feature_report_bits / BITS_PER_BYTE,
        }
    }
}
