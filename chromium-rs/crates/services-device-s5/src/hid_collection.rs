// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/hid/hid_collection.h` and `hid_collection.cc`.
//!
//! A collection is shared with `Rc`, and its report maps and children are in
//! `RefCell`s. The C++ parent pointer is a `Weak` that is upgraded on demand,
//! so the tree has no reference cycle. Collections are used on one thread, as
//! in C++.

use std::cell::{Ref, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_mojom::services::device::public::mojom::hid as mojom;

use crate::hid_item_state_table::HidItemStateTable;
use crate::hid_report_descriptor_item::{HidReportDescriptorItem, Tag};
use crate::hid_report_item::HidReportItem;

/// The report items of one report, in the order they were read.
pub type HidReport = Vec<Box<HidReportItem>>;

/// The maximum size of the report in bits, as the Windows HID stack limits the
/// report length to a USHORT. Larger reports are ignored when the maximum
/// report size is computed.
const MAX_REASONABLE_REPORT_LENGTH_BITS: u64 = (u16::MAX as u64) * 8;

/// The maximum depth of the parser when it reads nested collections.
const MAX_REASONABLE_COLLECTION_DEPTH: i32 = 50;

/// Information about a single HID collection.
#[derive(Debug)]
pub struct HidCollection {
    // The parent collection, or none if this is a top level collection.
    parent: Weak<HidCollection>,
    // The children of this collection in the order they were encountered in
    // the report descriptor.
    children: RefCell<Vec<Rc<HidCollection>>>,
    // The usage page and usage ID associated with this collection.
    usage: mojom::HidUsageAndPage,
    // The type of this collection. Stored as an integer type rather than an
    // enum to preserve reserved and vendor-defined values.
    collection_type: u32,
    // The sequence of report IDs associated with this collection in the order
    // they were encountered in the report descriptor.
    report_ids: RefCell<Vec<u8>>,
    // Maps from report IDs to sequences of report items. Reports are divided
    // by type (input, output, or feature). The maps are ordered by report ID,
    // so that the mojom output is deterministic. The C++ unordered_map has no
    // specified order.
    input_reports: RefCell<BTreeMap<u8, HidReport>>,
    output_reports: RefCell<BTreeMap<u8, HidReport>>,
    feature_reports: RefCell<BTreeMap<u8, HidReport>>,
}

impl HidCollection {
    /// Creates a collection with no children and no reports. `parent` is the
    /// enclosing collection, or `None` for a top level collection.
    pub fn new(
        parent: Option<&Rc<HidCollection>>,
        usage_page: u32,
        usage: u32,
        collection_type: u32,
    ) -> Self {
        Self {
            parent: parent.map(Rc::downgrade).unwrap_or_default(),
            children: RefCell::new(Vec::new()),
            // The truncation to 16 bits is the conversion of the mojom struct.
            usage: mojom::HidUsageAndPage {
                usage: (usage & 0xffff) as u16,
                usage_page: (usage_page & 0xffff) as u16,
            },
            collection_type,
            report_ids: RefCell::new(Vec::new()),
            input_reports: RefCell::new(BTreeMap::new()),
            output_reports: RefCell::new(BTreeMap::new()),
            feature_reports: RefCell::new(BTreeMap::new()),
        }
    }

    /// Parses the items of a report descriptor into the top level collections.
    pub fn build_collections(items: &[Box<HidReportDescriptorItem>]) -> Vec<Rc<HidCollection>> {
        // This HID report descriptor parser implements a state machine
        // described in the HID specification. See section 6.2.2 Report
        // Descriptor.
        let mut collections = Vec::new();
        let mut state = HidItemStateTable::new();
        let mut depth: i32 = 0;
        for current_item in items {
            match current_item.tag() {
                Tag::kTagCollection => {
                    // Add a new collection. Collections at the top-most level
                    // describe separate components of the device and are often
                    // treated as separate devices. Nested components represent
                    // logical collections of fields within a report.
                    depth += 1;
                    if depth <= MAX_REASONABLE_COLLECTION_DEPTH {
                        Self::add_collection(current_item, &mut collections, &mut state);
                    }
                    state.local.reset();
                }
                Tag::kTagEndCollection => {
                    if depth <= MAX_REASONABLE_COLLECTION_DEPTH {
                        // Mark the end of the current collection. Subsequent
                        // items describe reports associated with the parent
                        // collection.
                        if let Some(current) = state.collection.take() {
                            state.collection = current.parent.upgrade();
                        }
                    }
                    state.local.reset();
                    if depth > 0 {
                        depth -= 1;
                    }
                }
                Tag::kTagInput | Tag::kTagOutput | Tag::kTagFeature => {
                    // Add a report item to an input, output, or feature report
                    // within the current collection. The properties of the
                    // report item are determined by the current descriptor item
                    // and the current item state table. Changes to input,
                    // output, and feature reports are propagated to all
                    // ancestor collections.
                    let mut collection = state.collection.clone();
                    while let Some(current) = collection {
                        current.add_report_item(
                            current_item.tag(),
                            current_item.get_short_data(),
                            &state,
                        );
                        collection = current.parent.upgrade();
                    }
                    state.local.reset();
                }
                Tag::kTagPush => {
                    // Push a copy of the current global state onto the stack.
                    // If there is no global state, the push has no effect and
                    // is ignored.
                    if let Some(top) = state.global_stack.last().cloned() {
                        state.global_stack.push(top);
                    }
                }
                Tag::kTagPop => {
                    // Pop the top item of the global state stack, returning to
                    // the previously pushed state. If there is no such item,
                    // the pop has no effect and is ignored.
                    state.global_stack.pop();
                }
                Tag::kTagReportId => {
                    // Update the current report ID. The report ID is global,
                    // but is not affected by push and pop. It remains in effect
                    // until it is changed, including when it precedes the first
                    // collection. Valid report IDs are 1 to 255, and an out of
                    // range value is malformed and leaves the current report ID
                    // in effect.
                    let report_id = current_item.get_short_data();
                    if report_id != 0 && report_id <= u32::from(u8::MAX) {
                        state.report_id = report_id;
                    }
                }
                Tag::kTagUsagePage
                | Tag::kTagLogicalMinimum
                | Tag::kTagLogicalMaximum
                | Tag::kTagPhysicalMinimum
                | Tag::kTagPhysicalMaximum
                | Tag::kTagUnitExponent
                | Tag::kTagUnit
                | Tag::kTagReportSize
                | Tag::kTagReportCount
                | Tag::kTagUsage
                | Tag::kTagUsageMinimum
                | Tag::kTagUsageMaximum
                | Tag::kTagDesignatorIndex
                | Tag::kTagDesignatorMinimum
                | Tag::kTagDesignatorMaximum
                | Tag::kTagStringIndex
                | Tag::kTagStringMinimum
                | Tag::kTagStringMaximum
                | Tag::kTagDelimiter => {
                    // Update the value associated with a local or global item
                    // in the item state table.
                    state.set_item_value(
                        current_item.tag(),
                        current_item.get_short_data(),
                        current_item.payload_size(),
                    );
                }
                _ => {}
            }
        }
        collections
    }

    fn add_collection(
        item: &HidReportDescriptorItem,
        collections: &mut Vec<Rc<HidCollection>>,
        state: &mut HidItemStateTable,
    ) {
        // Extract `usage` and `usage_page` from the current state. The usage
        // page may be set either by a global usage page, or in the high-order
        // bytes of a local usage value. When both are provided, the local usage
        // value takes precedence.
        let usage = state.local.usages.first().copied().unwrap_or(0);
        let mut usage_page = (usage >> 16) & 0xffff;
        if usage_page == 0 {
            if let Some(global) = state.global_stack.last() {
                usage_page = global.usage_page;
            }
        }

        // Create the new collection. If it is a child of another collection,
        // append it to that collection's list of children. Otherwise, append it
        // to the list of top-level collections.
        let collection_type = item.get_short_data();
        let collection = Rc::new(HidCollection::new(
            state.collection.as_ref(),
            usage_page,
            usage,
            collection_type,
        ));
        match &state.collection {
            Some(parent) => parent.children.borrow_mut().push(collection.clone()),
            None => collections.push(collection.clone()),
        }
        state.collection = Some(collection);
    }

    pub fn get_usage_page(&self) -> u16 {
        self.usage.usage_page
    }

    pub fn get_usage(&self) -> u16 {
        self.usage.usage
    }

    pub fn get_collection_type(&self) -> u32 {
        self.collection_type
    }

    /// Returns true if there are one or more report IDs associated with this
    /// collection.
    pub fn has_report_id(&self) -> bool {
        !self.report_ids.borrow().is_empty()
    }

    /// Computes the maximum size of any input, output, or feature report
    /// described by this collection, in bits. The result is the tuple of the
    /// input, output and feature sizes.
    ///
    /// A report with an item whose size would take the total past the
    /// reasonable maximum counts as zero bits, as the C++ code does.
    pub fn get_max_report_sizes(&self) -> (usize, usize, usize) {
        (
            max_report_bits(&self.input_reports.borrow()),
            max_report_bits(&self.output_reports.borrow()),
            max_report_bits(&self.feature_reports.borrow()),
        )
    }

    /// Returns the parent collection, or `None` for a top level collection.
    pub fn get_parent(&self) -> Option<Rc<HidCollection>> {
        self.parent.upgrade()
    }

    pub fn get_children(&self) -> Ref<'_, Vec<Rc<HidCollection>>> {
        self.children.borrow()
    }

    pub fn get_input_reports(&self) -> Ref<'_, BTreeMap<u8, HidReport>> {
        self.input_reports.borrow()
    }

    pub fn get_output_reports(&self) -> Ref<'_, BTreeMap<u8, HidReport>> {
        self.output_reports.borrow()
    }

    pub fn get_feature_reports(&self) -> Ref<'_, BTreeMap<u8, HidReport>> {
        self.feature_reports.borrow()
    }

    /// Adds `collection` as a child, without setting its parent. Exposed for
    /// testing.
    pub fn add_child_for_testing(&self, collection: Rc<HidCollection>) {
        self.children.borrow_mut().push(collection);
    }

    /// Adds a report item of the given `tag` to this collection. An item with
    /// any other tag is ignored.
    pub fn add_report_item(&self, tag: Tag, report_info: u32, state: &HidItemStateTable) {
        // Get the correct report map for the current report item (input,
        // output, or feature). The new item will be appended to a report in
        // this report map.
        let reports = if tag == Tag::kTagInput {
            &self.input_reports
        } else if tag == Tag::kTagOutput {
            &self.output_reports
        } else if tag == Tag::kTagFeature {
            &self.feature_reports
        } else {
            return;
        };

        // Associate the report ID with this collection. A report ID of zero is
        // only used by devices that do not use report IDs.
        if state.report_id != 0 {
            let report_id = state.report_id as u8;
            let mut ids = self.report_ids.borrow_mut();
            if !ids.contains(&report_id) {
                ids.push(report_id);
            }
        }

        // Fetch the report with the report ID matching this item, or insert a
        // new report into the map if it does not yet exist.
        let mut reports = reports.borrow_mut();
        reports
            .entry(state.report_id as u8)
            .or_default()
            .push(HidReportItem::create(tag, report_info, state));
    }

    /// Converts this collection, and its reports and children, to mojom.
    pub fn to_mojo(&self) -> mojom::HidCollectionInfo {
        let report_list = |reports: &BTreeMap<u8, HidReport>| -> Vec<mojom::HidReportDescription> {
            reports
                .iter()
                .map(|(&report_id, report)| mojom::HidReportDescription {
                    report_id,
                    items: report.iter().map(|item| item.to_mojo()).collect(),
                })
                .collect()
        };
        mojom::HidCollectionInfo {
            usage: self.usage.clone(),
            report_ids: self.report_ids.borrow().clone(),
            collection_type: self.collection_type,
            input_reports: report_list(&self.input_reports.borrow()),
            output_reports: report_list(&self.output_reports.borrow()),
            feature_reports: report_list(&self.feature_reports.borrow()),
            children: self.children.borrow().iter().map(|c| c.to_mojo()).collect(),
        }
    }
}

/// Returns the largest total size in bits of the reports in `reports`.
fn max_report_bits(reports: &BTreeMap<u8, HidReport>) -> usize {
    let mut max_report_bits: u64 = 0;
    for report in reports.values() {
        let mut report_bits: u64 = 0;
        for item in report {
            // Report size and report count are both 32-bit values. A 64-bit
            // integer type is needed to avoid overflow when computing the
            // product.
            let report_size = u64::from(item.get_report_size());
            let report_count = u64::from(item.get_report_count());
            let item_bits = report_size * report_count;
            // Ignore this report if adding the size of this item would extend
            // the total report length beyond the reasonable maximum.
            if item_bits > MAX_REASONABLE_REPORT_LENGTH_BITS
                || report_bits > MAX_REASONABLE_REPORT_LENGTH_BITS - item_bits
            {
                report_bits = 0;
                break;
            }
            report_bits += item_bits;
        }
        max_report_bits = max_report_bits.max(report_bits);
    }
    max_report_bits as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(bytes: &[u8]) -> Box<HidReportDescriptorItem> {
        HidReportDescriptorItem::create(bytes).unwrap()
    }

    #[test]
    fn nested_collections_get_their_usage_page_from_the_global_state() {
        let items = vec![
            item(&[0x05, 0x01]), // Usage page: generic desktop.
            item(&[0x09, 0x02]), // Usage: mouse.
            item(&[0xA1, 0x01]), // Collection: application.
            item(&[0x09, 0x01]), // Usage: pointer.
            item(&[0xA1, 0x00]), // Collection: physical.
            item(&[0xC0]),       // End collection.
            item(&[0xC0]),       // End collection.
        ];
        let top = HidCollection::build_collections(&items);
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].get_usage_page(), 0x01);
        assert_eq!(top[0].get_usage(), 0x02);
        assert_eq!(top[0].get_collection_type(), 0x01);
        assert_eq!(top[0].get_children().len(), 1);
        let child = top[0].get_children()[0].clone();
        assert_eq!(child.get_usage(), 0x01);
        assert_eq!(child.get_collection_type(), 0x00);
        let parent = child.get_parent().unwrap();
        assert!(Rc::ptr_eq(&parent, &top[0]));
    }

    #[test]
    fn report_items_propagate_to_ancestors() {
        let items = vec![
            item(&[0xA1, 0x01]), // Collection: application.
            item(&[0xA1, 0x00]), // Collection: physical.
            item(&[0x75, 0x08]), // Report size: 8.
            item(&[0x95, 0x02]), // Report count: 2.
            item(&[0x81, 0x02]), // Input.
            item(&[0xC0]),       // End collection.
            item(&[0xC0]),       // End collection.
        ];
        let top = HidCollection::build_collections(&items);
        assert_eq!(top[0].get_input_reports().get(&0).map(Vec::len), Some(1));
        let child = top[0].get_children()[0].clone();
        assert_eq!(child.get_input_reports().get(&0).map(Vec::len), Some(1));
        let (input_bits, output_bits, feature_bits) = top[0].get_max_report_sizes();
        assert_eq!(input_bits, 16);
        assert_eq!(output_bits, 0);
        assert_eq!(feature_bits, 0);
    }

    #[test]
    fn report_id_is_recorded_and_zero_or_large_ids_are_ignored() {
        let items = vec![
            item(&[0xA1, 0x01]), // Collection.
            item(&[0x85, 0x03]), // Report ID: 3.
            item(&[0x85, 0x00]), // Report ID: 0, ignored.
            item(&[0x85, 0x80]), // Report ID: 0x80 (see below).
            item(&[0x75, 0x01]), // Report size: 1.
            item(&[0x95, 0x01]), // Report count: 1.
            item(&[0x91, 0x02]), // Output.
            item(&[0xC0]),       // End collection.
        ];
        let top = HidCollection::build_collections(&items);
        assert!(top[0].has_report_id());
        assert_eq!(
            top[0]
                .get_output_reports()
                .keys()
                .copied()
                .collect::<Vec<_>>(),
            vec![0x80]
        );
    }

    #[test]
    fn push_and_pop_restore_the_global_state() {
        let items = vec![
            item(&[0x75, 0x08]), // Report size: 8.
            item(&[0xA4]),       // Push.
            item(&[0x75, 0x10]), // Report size: 16.
            item(&[0xB4]),       // Pop.
            item(&[0xA1, 0x01]), // Collection.
            item(&[0x95, 0x01]), // Report count: 1.
            item(&[0x81, 0x02]), // Input.
            item(&[0xC0]),       // End collection.
        ];
        let top = HidCollection::build_collections(&items);
        let input = top[0].get_input_reports();
        let report = input.get(&0).unwrap();
        assert_eq!(report[0].get_report_size(), 8);
    }

    #[test]
    fn maximum_report_size_skips_oversized_reports() {
        let items = vec![
            item(&[0xA1, 0x01]),       // Collection.
            item(&[0x75, 0x20]),       // Report size: 32.
            item(&[0x96, 0xFF, 0xFF]), // Report count: 65535.
            item(&[0x81, 0x02]),       // Input.
            item(&[0xC0]),             // End collection.
        ];
        let top = HidCollection::build_collections(&items);
        let (input_bits, _, _) = top[0].get_max_report_sizes();
        assert_eq!(input_bits, 0);
    }

    #[test]
    fn to_mojo_keeps_the_usage_and_children() {
        let items = vec![
            item(&[0x05, 0x0C]), // Usage page: consumer.
            item(&[0x09, 0x01]), // Usage: consumer control.
            item(&[0xA1, 0x01]), // Collection: application.
            item(&[0xC0]),       // End collection.
        ];
        let top = HidCollection::build_collections(&items);
        let info = top[0].to_mojo();
        assert_eq!(info.usage.usage_page, 0x0C);
        assert_eq!(info.usage.usage, 0x01);
        assert_eq!(info.collection_type, 0x01);
        assert!(info.children.is_empty());
    }
}
