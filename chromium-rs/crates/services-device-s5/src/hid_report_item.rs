// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/hid/hid_report_item.h` and `hid_report_item.cc`.

use chromium_mojom::services::device::public::mojom::hid as mojom;

use crate::hid_item_state_table::{HidGlobalItemState, HidItemStateTable, HidLocalItemState};
use crate::hid_report_descriptor_item::{ReportInfo, Tag};

/// Converts a usage in the form `page << 16 | usage` to the mojom struct.
fn convert_usage_to_mojo(usage: u32) -> mojom::HidUsageAndPage {
    // The truncation to 16 bits is the intended split of the two halves.
    let usage_id = (usage & 0xffff) as u16;
    let usage_page = ((usage >> 16) & 0xffff) as u16;
    mojom::HidUsageAndPage {
        usage: usage_id,
        usage_page,
    }
}

/// An Input, Output or Feature item of a HID report, with a copy of the item
/// state that was current when it was read.
#[derive(Clone, Debug)]
pub struct HidReportItem {
    // The tag of the main item that generated this report item. Must be
    // kTagInput, kTagOutput, or kTagFeature.
    tag: Tag,
    // Data associated with the main item that generated this report item.
    report_info: ReportInfo,
    // The report ID associated with this report, or 0 if none.
    report_id: u8,
    // A copy of the local and global item state when this report item was
    // encountered.
    local: HidLocalItemState,
    global: HidGlobalItemState,
    // If true, the usages for this item are defined by `local.usage_minimum`
    // and `local.usage_maximum`. If false, the usages are defined by
    // `local.usages`.
    is_range: bool,
}

impl HidReportItem {
    /// Creates the report item for a main item with `short_data` and the
    /// state `state`. The report ID is truncated to 8 bits.
    pub fn new(tag: Tag, short_data: u32, state: &HidItemStateTable) -> Self {
        let mut local = state.local.clone();
        if state.local.string_index != 0 {
            local.string_minimum = state.local.string_index;
            local.string_maximum = state.local.string_index;
        }
        if state.local.designator_index != 0 {
            local.designator_minimum = state.local.designator_index;
            local.designator_maximum = state.local.designator_index;
        }
        Self {
            tag,
            report_info: ReportInfo::from_bits(short_data),
            report_id: state.report_id as u8,
            local,
            global: state.global_stack.last().cloned().unwrap_or_default(),
            is_range: state.local.usage_minimum != state.local.usage_maximum,
        }
    }

    /// Creates the report item and returns it in a box, as the C++ factory
    /// returns a `unique_ptr`.
    pub fn create(tag: Tag, short_data: u32, state: &HidItemStateTable) -> Box<Self> {
        Box::new(Self::new(tag, short_data, state))
    }

    pub fn get_tag(&self) -> Tag {
        self.tag
    }

    pub fn get_report_info(&self) -> &ReportInfo {
        &self.report_info
    }

    /// Returns the report ID of the report this item is part of.
    pub fn get_report_id(&self) -> u8 {
        self.report_id
    }

    /// Returns true if this item defines a usage range (minimum and maximum),
    /// or false if it defines a list of usages.
    pub fn is_range(&self) -> bool {
        self.is_range
    }

    /// Returns true if the report item is an absolute type, or false if it is
    /// a relative type.
    pub fn is_absolute(&self) -> bool {
        !self.report_info.absolute_or_relative
    }

    /// Returns true if the report item is an array type. (e.g., keyboard scan
    /// codes)
    pub fn is_array(&self) -> bool {
        !self.report_info.array_or_variable
    }

    /// If `is_range` is false, returns the list of usages associated with this
    /// item.
    pub fn get_usages(&self) -> &[u32] {
        &self.local.usages
    }

    /// If `is_range` is true, returns the minimum of the range of usages.
    /// The value is truncated to 16 bits.
    pub fn get_usage_minimum(&self) -> u16 {
        self.local.usage_minimum as u16
    }

    /// If `is_range` is true, returns the maximum of the range of usages.
    /// The value is truncated to 16 bits.
    pub fn get_usage_maximum(&self) -> u16 {
        self.local.usage_maximum as u16
    }

    /// Returns the minimum string index, truncated to 16 bits.
    pub fn get_string_minimum(&self) -> u16 {
        self.local.string_minimum as u16
    }

    /// Returns the maximum string index, truncated to 16 bits.
    pub fn get_string_maximum(&self) -> u16 {
        self.local.string_maximum as u16
    }

    /// Returns the minimum designator index, truncated to 16 bits.
    pub fn get_designator_minimum(&self) -> u16 {
        self.local.designator_minimum as u16
    }

    /// Returns the maximum designator index, truncated to 16 bits.
    pub fn get_designator_maximum(&self) -> u16 {
        self.local.designator_maximum as u16
    }

    /// Returns true if the item supports reporting a value outside the logical
    /// range as a null value.
    pub fn has_null(&self) -> bool {
        self.report_info.null
    }

    /// Returns the width of each field defined by this item, in bits.
    pub fn get_report_size(&self) -> u32 {
        self.global.report_size
    }

    /// Returns the number of fields defined by this item.
    pub fn get_report_count(&self) -> u32 {
        self.global.report_count
    }

    /// Returns a 32-bit value representing a unit definition for the current
    /// item, or 0 if the item is not assigned a unit.
    pub fn get_unit(&self) -> u32 {
        self.global.unit
    }

    /// Returns a value representing the exponent applied to the assigned unit.
    pub fn get_unit_exponent(&self) -> u32 {
        self.global.unit_exponent
    }

    /// Returns the signed minimum value for this item.
    pub fn get_logical_minimum(&self) -> i32 {
        self.global.logical_minimum
    }

    /// Returns the signed maximum value for this item.
    pub fn get_logical_maximum(&self) -> i32 {
        self.global.logical_maximum
    }

    /// Returns the signed minimum value for this item in the declared units,
    /// for scaling purposes.
    pub fn get_physical_minimum(&self) -> i32 {
        self.global.physical_minimum
    }

    /// Returns the signed maximum value for this item in the declared units,
    /// for scaling purposes.
    pub fn get_physical_maximum(&self) -> i32 {
        self.global.physical_maximum
    }

    /// Converts this item to its mojom form.
    pub fn to_mojo(&self) -> mojom::HidReportItem {
        let mut report_item = mojom::HidReportItem {
            is_range: self.is_range,
            // Data associated with the Main item.
            is_constant: self.report_info.data_or_constant,
            is_variable: self.report_info.array_or_variable,
            is_relative: self.report_info.absolute_or_relative,
            wrap: self.report_info.wrap,
            is_non_linear: self.report_info.linear,
            no_preferred_state: self.report_info.preferred,
            has_null_position: self.report_info.null,
            is_volatile: self.report_info.is_volatile,
            is_buffered_bytes: self.report_info.bit_field_or_buffer,
            ..Default::default()
        };

        // Local items.
        for &item in &self.local.usages {
            report_item.usages.push(convert_usage_to_mojo(item));
        }
        report_item.usage_minimum = convert_usage_to_mojo(self.local.usage_minimum);
        report_item.usage_maximum = convert_usage_to_mojo(self.local.usage_maximum);
        report_item.designator_minimum = self.local.designator_minimum;
        report_item.designator_maximum = self.local.designator_maximum;
        report_item.string_minimum = self.local.string_minimum;
        report_item.string_maximum = self.local.string_maximum;

        // Global items.
        report_item.logical_minimum = self.global.logical_minimum;
        report_item.logical_maximum = self.global.logical_maximum;
        report_item.physical_minimum = self.global.physical_minimum;
        report_item.physical_maximum = self.global.physical_maximum;
        report_item.unit_exponent = self.global.unit_exponent;
        report_item.unit = self.global.unit;
        report_item.report_size = self.global.report_size;
        report_item.report_count = self.global.report_count;
        report_item
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid_item_state_table::HidItemStateTable;

    #[test]
    fn usage_is_split_into_page_and_id() {
        let usage = convert_usage_to_mojo(0x0007_0004);
        assert_eq!(usage.usage, 0x0004);
        assert_eq!(usage.usage_page, 0x0007);
    }

    #[test]
    fn string_and_designator_indices_set_their_ranges() {
        let mut table = HidItemStateTable::new();
        table.local.string_index = 5;
        table.local.designator_index = 9;
        let item = HidReportItem::new(Tag::kTagInput, 0, &table);
        assert_eq!(item.get_string_minimum(), 5);
        assert_eq!(item.get_string_maximum(), 5);
        assert_eq!(item.get_designator_minimum(), 9);
        assert_eq!(item.get_designator_maximum(), 9);
    }

    #[test]
    fn range_is_set_when_minimum_and_maximum_differ() {
        let mut table = HidItemStateTable::new();
        table.local.usage_minimum = 1;
        table.local.usage_maximum = 3;
        assert!(HidReportItem::new(Tag::kTagInput, 0, &table).is_range());
        table.local.usage_maximum = 1;
        assert!(!HidReportItem::new(Tag::kTagInput, 0, &table).is_range());
    }

    #[test]
    fn report_info_flags_come_from_the_short_data() {
        let item = HidReportItem::new(Tag::kTagInput, 0b10, &HidItemStateTable::new());
        assert!(item.get_report_info().array_or_variable);
        assert!(!item.is_array());
        assert!(item.is_absolute());
    }
}
