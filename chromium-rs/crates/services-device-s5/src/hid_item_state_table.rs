// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/hid/hid_item_state_table.h` and
//! `hid_item_state_table.cc`.

use std::rc::Rc;

use chromium_mojom::services::device::public::mojom::hid as mojom;

use crate::hid_collection::HidCollection;
use crate::hid_report_descriptor_item::Tag;

/// The global item state. The C++ `HidGlobalItemState` is a copyable struct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HidGlobalItemState {
    // Global items. See section 6.2.2.7 of the HID specifications.
    pub usage_page: u32,
    pub logical_minimum: i32,
    pub logical_maximum: i32,
    pub physical_minimum: i32,
    pub physical_maximum: i32,
    pub unit_exponent: u32,
    pub unit: u32,
    pub report_size: u32,
    pub report_count: u32,
}

impl Default for HidGlobalItemState {
    fn default() -> Self {
        Self {
            usage_page: u32::from(mojom::kPageUndefined),
            logical_minimum: 0,
            logical_maximum: 0,
            physical_minimum: 0,
            physical_maximum: 0,
            unit_exponent: 0,
            unit: 0,
            report_size: 0,
            report_count: 0,
        }
    }
}

/// The local item state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HidLocalItemState {
    // Local items. See section 6.2.2.8 of the HID specifications.
    pub usages: Vec<u32>,
    pub usage_minimum: u32,
    pub usage_maximum: u32,
    pub designator_index: u32,
    pub designator_minimum: u32,
    pub designator_maximum: u32,
    pub string_index: u32,
    pub string_minimum: u32,
    pub string_maximum: u32,
    pub delimiter: u32,
}

impl HidLocalItemState {
    /// Clears the local item state. `delimiter` is cleared as well, as in the
    /// C++ code.
    pub fn reset(&mut self) {
        self.usages.clear();
        self.usage_minimum = 0;
        self.usage_maximum = 0;
        self.designator_index = 0;
        self.designator_minimum = 0;
        self.designator_maximum = 0;
        self.string_index = 0;
        self.string_minimum = 0;
        self.string_maximum = 0;
        self.delimiter = 0;
    }
}

/// The item state table, used when parsing the HID report descriptor.
#[derive(Debug, Default)]
pub struct HidItemStateTable {
    /// The collection that will be modified when main items are encountered.
    /// `None` is the C++ `nullptr`.
    pub collection: Option<Rc<HidCollection>>,
    /// The report ID is part of the global item state but is not affected by
    /// push or pop items.
    pub report_id: u32,
    /// The global item state. The global state is represented as a stack in
    /// order to handle push and pop items. The last element holds the current
    /// state.
    pub global_stack: Vec<HidGlobalItemState>,
    /// The local item state.
    pub local: HidLocalItemState,
}

fn is_global_item(tag: Tag) -> bool {
    matches!(
        tag,
        Tag::kTagUsagePage
            | Tag::kTagLogicalMinimum
            | Tag::kTagLogicalMaximum
            | Tag::kTagPhysicalMinimum
            | Tag::kTagPhysicalMaximum
            | Tag::kTagUnitExponent
            | Tag::kTagUnit
            | Tag::kTagReportSize
            | Tag::kTagReportId
            | Tag::kTagReportCount
    )
}

fn maybe_combine_usage_and_usage_page(usage: u32, global_stack: &[HidGlobalItemState]) -> u32 {
    // Check if the usage value already has a usage page in the upper bytes.
    if usage > u32::from(u16::MAX) {
        return usage;
    }
    // No global state, just return the usage value.
    match global_stack.last() {
        None => usage,
        // Combine the global usage page with the usage value.
        Some(global) => (global.usage_page << 16) | usage,
    }
}

/// Interprets `value` as a two's complement signed integer `payload_size`
/// bytes wide. The value is returned as a 32-bit signed integer, extending the
/// sign bit as needed.
fn int32_from_value_and_size(value: u32, payload_size: usize) -> i32 {
    match payload_size {
        0 => 0,
        // The byte and the halfword are truncated, then sign-extended.
        1 => i32::from(value as u8 as i8),
        2 => i32::from(value as u16 as i16),
        _ => {
            debug_assert_eq!(payload_size, 4);
            value as i32
        }
    }
}

impl HidItemStateTable {
    /// Creates a table with no collection, report ID 0, an empty global stack
    /// and an empty local state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the value of a local or global item.
    ///
    /// # Panics
    ///
    /// Panics if `tag` is not a global or local item that this table keeps,
    /// as the C++ `NOTREACHED()` does. The collection parser never passes such a
    /// tag.
    pub fn set_item_value(&mut self, tag: Tag, value: u32, payload_size: usize) {
        if is_global_item(tag) {
            if self.global_stack.is_empty() {
                self.global_stack.push(HidGlobalItemState::default());
            }
            let Some(global) = self.global_stack.last_mut() else {
                return;
            };
            match tag {
                Tag::kTagUsagePage => global.usage_page = value,
                Tag::kTagLogicalMinimum => {
                    global.logical_minimum = int32_from_value_and_size(value, payload_size);
                }
                Tag::kTagLogicalMaximum => {
                    global.logical_maximum = int32_from_value_and_size(value, payload_size);
                }
                Tag::kTagPhysicalMinimum => {
                    global.physical_minimum = int32_from_value_and_size(value, payload_size);
                }
                Tag::kTagPhysicalMaximum => {
                    global.physical_maximum = int32_from_value_and_size(value, payload_size);
                }
                Tag::kTagUnitExponent => global.unit_exponent = value,
                Tag::kTagUnit => global.unit = value,
                Tag::kTagReportSize => global.report_size = value,
                Tag::kTagReportCount => global.report_count = value,
                _ => panic!("Unexpected global item in HID report descriptor"),
            }
        } else {
            let global_stack = &self.global_stack;
            let local = &mut self.local;
            match tag {
                Tag::kTagUsage => local
                    .usages
                    .push(maybe_combine_usage_and_usage_page(value, global_stack)),
                Tag::kTagUsageMinimum => {
                    local.usage_minimum = maybe_combine_usage_and_usage_page(value, global_stack);
                }
                Tag::kTagUsageMaximum => {
                    local.usage_maximum = maybe_combine_usage_and_usage_page(value, global_stack);
                }
                Tag::kTagDesignatorIndex => local.designator_index = value,
                Tag::kTagDesignatorMinimum => local.designator_minimum = value,
                Tag::kTagDesignatorMaximum => local.designator_maximum = value,
                Tag::kTagStringIndex => local.string_index = value,
                Tag::kTagStringMinimum => local.string_minimum = value,
                Tag::kTagStringMaximum => local.string_maximum = value,
                Tag::kTagDelimiter => local.delimiter = value,
                _ => panic!("Unexpected local item in HID report descriptor"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_values_are_sign_extended_by_payload_size() {
        assert_eq!(int32_from_value_and_size(0xFF, 1), -1);
        assert_eq!(int32_from_value_and_size(0x7F, 1), 127);
        assert_eq!(int32_from_value_and_size(0xFFFF, 2), -1);
        assert_eq!(int32_from_value_and_size(0x8000, 2), -32768);
        assert_eq!(int32_from_value_and_size(0xFFFF_FFFF, 4), -1);
        assert_eq!(int32_from_value_and_size(0xFFFF_FFFF, 0), 0);
    }

    #[test]
    fn usage_is_combined_with_the_global_usage_page() {
        let mut table = HidItemStateTable::new();
        table.set_item_value(Tag::kTagUsagePage, 0x01, 1);
        table.set_item_value(Tag::kTagUsage, 0x06, 1);
        assert_eq!(table.local.usages, vec![0x0001_0006]);
    }

    #[test]
    fn usage_with_a_page_in_the_high_bytes_is_kept() {
        let mut table = HidItemStateTable::new();
        table.set_item_value(Tag::kTagUsagePage, 0x01, 1);
        table.set_item_value(Tag::kTagUsage, 0x0007_0006, 4);
        assert_eq!(table.local.usages, vec![0x0007_0006]);
    }

    #[test]
    fn global_items_are_stored_in_the_top_of_the_stack() {
        let mut table = HidItemStateTable::new();
        table.set_item_value(Tag::kTagReportSize, 8, 1);
        table.set_item_value(Tag::kTagReportCount, 3, 1);
        table.set_item_value(Tag::kTagLogicalMinimum, 0xFF, 1);
        let global = table.global_stack.last().unwrap();
        assert_eq!(global.report_size, 8);
        assert_eq!(global.report_count, 3);
        assert_eq!(global.logical_minimum, -1);
    }

    #[test]
    fn reset_clears_the_local_state() {
        let mut table = HidItemStateTable::new();
        table.set_item_value(Tag::kTagUsage, 1, 1);
        table.set_item_value(Tag::kTagDelimiter, 2, 1);
        table.local.reset();
        assert_eq!(table.local, HidLocalItemState::default());
    }
}
