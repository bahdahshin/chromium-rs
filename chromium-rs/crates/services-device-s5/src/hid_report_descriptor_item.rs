// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/hid/hid_report_descriptor_item.h` and
//! `hid_report_descriptor_item.cc`.

/// The tag of an element of a HID report descriptor. The value is the main,
/// global or local tag shifted left by two bits, with the item type in the low
/// two bits, as in the C++ `HidReportDescriptorItem::Tag`. Values that no
/// constant names are kept as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Tag(pub u8);

// Item types.
const TYPE_MAIN: u8 = 0;
const TYPE_GLOBAL: u8 = 1;
const TYPE_LOCAL: u8 = 2;
const TYPE_RESERVED: u8 = 3;

// Tags of main items.
const MAIN_TAG_DEFAULT: u8 = 0x00;
const MAIN_TAG_INPUT: u8 = 0x08;
const MAIN_TAG_OUTPUT: u8 = 0x09;
const MAIN_TAG_FEATURE: u8 = 0x0B;
const MAIN_TAG_COLLECTION: u8 = 0x0A;
const MAIN_TAG_END_COLLECTION: u8 = 0x0C;

// Tags of global items.
const GLOBAL_TAG_USAGE_PAGE: u8 = 0x00;
const GLOBAL_TAG_LOGICAL_MINIMUM: u8 = 0x01;
const GLOBAL_TAG_LOGICAL_MAXIMUM: u8 = 0x02;
const GLOBAL_TAG_PHYSICAL_MINIMUM: u8 = 0x03;
const GLOBAL_TAG_PHYSICAL_MAXIMUM: u8 = 0x04;
const GLOBAL_TAG_UNIT_EXPONENT: u8 = 0x05;
const GLOBAL_TAG_UNIT: u8 = 0x06;
const GLOBAL_TAG_REPORT_SIZE: u8 = 0x07;
const GLOBAL_TAG_REPORT_ID: u8 = 0x08;
const GLOBAL_TAG_REPORT_COUNT: u8 = 0x09;
const GLOBAL_TAG_PUSH: u8 = 0x0A;
const GLOBAL_TAG_POP: u8 = 0x0B;

// Tags of local items.
const LOCAL_TAG_USAGE: u8 = 0x00;
const LOCAL_TAG_USAGE_MINIMUM: u8 = 0x01;
const LOCAL_TAG_USAGE_MAXIMUM: u8 = 0x02;
const LOCAL_TAG_DESIGNATOR_INDEX: u8 = 0x03;
const LOCAL_TAG_DESIGNATOR_MINIMUM: u8 = 0x04;
const LOCAL_TAG_DESIGNATOR_MAXIMUM: u8 = 0x05;
const LOCAL_TAG_STRING_INDEX: u8 = 0x07;
const LOCAL_TAG_STRING_MINIMUM: u8 = 0x08;
const LOCAL_TAG_STRING_MAXIMUM: u8 = 0x09;
const LOCAL_TAG_DELIMITER: u8 = 0x0A;

// The tag of a long item.
const RESERVED_TAG_LONG: u8 = 0xF;

/// Builds a tag from the item tag and the item type, as the C++ enum does.
const fn make_tag(item_tag: u8, item_type: u8) -> Tag {
    Tag((item_tag << 2) | item_type)
}

impl Tag {
    pub const kTagDefault: Tag = make_tag(MAIN_TAG_DEFAULT, TYPE_MAIN);
    pub const kTagInput: Tag = make_tag(MAIN_TAG_INPUT, TYPE_MAIN);
    pub const kTagOutput: Tag = make_tag(MAIN_TAG_OUTPUT, TYPE_MAIN);
    pub const kTagFeature: Tag = make_tag(MAIN_TAG_FEATURE, TYPE_MAIN);
    pub const kTagCollection: Tag = make_tag(MAIN_TAG_COLLECTION, TYPE_MAIN);
    pub const kTagEndCollection: Tag = make_tag(MAIN_TAG_END_COLLECTION, TYPE_MAIN);
    pub const kTagUsagePage: Tag = make_tag(GLOBAL_TAG_USAGE_PAGE, TYPE_GLOBAL);
    pub const kTagLogicalMinimum: Tag = make_tag(GLOBAL_TAG_LOGICAL_MINIMUM, TYPE_GLOBAL);
    pub const kTagLogicalMaximum: Tag = make_tag(GLOBAL_TAG_LOGICAL_MAXIMUM, TYPE_GLOBAL);
    pub const kTagPhysicalMinimum: Tag = make_tag(GLOBAL_TAG_PHYSICAL_MINIMUM, TYPE_GLOBAL);
    pub const kTagPhysicalMaximum: Tag = make_tag(GLOBAL_TAG_PHYSICAL_MAXIMUM, TYPE_GLOBAL);
    pub const kTagUnitExponent: Tag = make_tag(GLOBAL_TAG_UNIT_EXPONENT, TYPE_GLOBAL);
    pub const kTagUnit: Tag = make_tag(GLOBAL_TAG_UNIT, TYPE_GLOBAL);
    pub const kTagReportSize: Tag = make_tag(GLOBAL_TAG_REPORT_SIZE, TYPE_GLOBAL);
    pub const kTagReportId: Tag = make_tag(GLOBAL_TAG_REPORT_ID, TYPE_GLOBAL);
    pub const kTagReportCount: Tag = make_tag(GLOBAL_TAG_REPORT_COUNT, TYPE_GLOBAL);
    pub const kTagPush: Tag = make_tag(GLOBAL_TAG_PUSH, TYPE_GLOBAL);
    pub const kTagPop: Tag = make_tag(GLOBAL_TAG_POP, TYPE_GLOBAL);
    pub const kTagUsage: Tag = make_tag(LOCAL_TAG_USAGE, TYPE_LOCAL);
    pub const kTagUsageMinimum: Tag = make_tag(LOCAL_TAG_USAGE_MINIMUM, TYPE_LOCAL);
    pub const kTagUsageMaximum: Tag = make_tag(LOCAL_TAG_USAGE_MAXIMUM, TYPE_LOCAL);
    pub const kTagDesignatorIndex: Tag = make_tag(LOCAL_TAG_DESIGNATOR_INDEX, TYPE_LOCAL);
    pub const kTagDesignatorMinimum: Tag = make_tag(LOCAL_TAG_DESIGNATOR_MINIMUM, TYPE_LOCAL);
    pub const kTagDesignatorMaximum: Tag = make_tag(LOCAL_TAG_DESIGNATOR_MAXIMUM, TYPE_LOCAL);
    pub const kTagStringIndex: Tag = make_tag(LOCAL_TAG_STRING_INDEX, TYPE_LOCAL);
    pub const kTagStringMinimum: Tag = make_tag(LOCAL_TAG_STRING_MINIMUM, TYPE_LOCAL);
    pub const kTagStringMaximum: Tag = make_tag(LOCAL_TAG_STRING_MAXIMUM, TYPE_LOCAL);
    pub const kTagDelimiter: Tag = make_tag(LOCAL_TAG_DELIMITER, TYPE_LOCAL);
    pub const kTagLong: Tag = make_tag(RESERVED_TAG_LONG, TYPE_RESERVED);
}

/// The data of a HID Input, Output or Feature item, as in section 6.2.2.5 of
/// the Device Class Definition for HID v1.11. The C++ struct is a bit field
/// with two reserved bytes after it. The bits are numbered as on a
/// little-endian machine: bit 0 is `data_or_constant`, and bit 8 is
/// `bit_field_or_buffer`. The reserved bits are not kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReportInfo {
    pub data_or_constant: bool,
    pub array_or_variable: bool,
    pub absolute_or_relative: bool,
    pub wrap: bool,
    pub linear: bool,
    pub preferred: bool,
    pub null: bool,
    pub is_volatile: bool,
    pub bit_field_or_buffer: bool,
}

impl ReportInfo {
    /// Reads the bit field from the 32-bit value of a short item, as the C++
    /// code does with `reinterpret_cast`.
    pub fn from_bits(bits: u32) -> Self {
        let bit = |n: u32| ((bits >> n) & 1) == 1;
        Self {
            data_or_constant: bit(0),
            array_or_variable: bit(1),
            absolute_or_relative: bit(2),
            wrap: bit(3),
            linear: bit(4),
            preferred: bit(5),
            null: bit(6),
            is_volatile: bit(7),
            bit_field_or_buffer: bit(8),
        }
    }

    /// Returns the bit field as a 32-bit value. The reserved bits are zero.
    pub fn to_bits(self) -> u32 {
        let flags = [
            self.data_or_constant,
            self.array_or_variable,
            self.absolute_or_relative,
            self.wrap,
            self.linear,
            self.preferred,
            self.null,
            self.is_volatile,
            self.bit_field_or_buffer,
        ];
        flags
            .iter()
            .enumerate()
            .fold(0u32, |bits, (n, &flag)| bits | (u32::from(flag) << n))
    }
}

/// An element of a HID report descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HidReportDescriptorItem {
    tag: Tag,
    short_data: u32,
    payload_size: usize,
}

impl HidReportDescriptorItem {
    /// Parses the item that starts at `bytes[0]`. Returns `None` if `bytes` is
    /// empty. The C++ code needs at least one byte to read the item header.
    fn new(bytes: &[u8]) -> Option<Self> {
        let first = *bytes.first()?;
        // The bit fields of the header are numbered as on a little-endian
        // machine: size in bits 0 and 1, type in bits 2 and 3, tag in bits 4
        // to 7.
        let size = first & 0x3;
        let item_type = (first >> 2) & 0x3;
        let item_tag = (first >> 4) & 0xF;
        let mut item = Self {
            tag: make_tag(item_tag, item_type),
            short_data: 0,
            payload_size: 0,
        };

        if item.is_long() {
            // In a long item, the payload size is the second byte.
            if let Some(&length) = bytes.get(1) {
                item.payload_size = usize::from(length);
            }
        } else {
            // As per HID spec, a bSize value of 3 means 4 bytes.
            item.payload_size = if size == 0x3 { 4 } else { usize::from(size) };
            let payload = bytes.get(item.get_header_size()..).unwrap_or(&[]);
            let length = item.payload_size;
            if let Some(data) = payload.get(..length) {
                // The payload is copied into the first bytes of the 32-bit
                // value, with the same byte order as a memory copy.
                let mut buffer = [0u8; 4];
                if let Some(destination) = buffer.get_mut(..length) {
                    destination.copy_from_slice(data);
                }
                item.short_data = u32::from_ne_bytes(buffer);
            }
        }
        Some(item)
    }

    /// Creates an item from the bytes that start with its header. Returns
    /// `None` if `bytes` is empty.
    pub fn create(bytes: &[u8]) -> Option<Box<Self>> {
        Self::new(bytes).map(Box::new)
    }

    /// The tag of this item.
    pub fn tag(&self) -> Tag {
        self.tag
    }

    /// Returns true for a long item, false otherwise.
    pub fn is_long(&self) -> bool {
        self.tag() == Tag::kTagLong
    }

    /// Raw data of a short item. The value is not valid for a long item, and
    /// the C++ DCHECK on that is a `debug_assert!` here.
    pub fn get_short_data(&self) -> u32 {
        debug_assert!(!self.is_long());
        self.short_data
    }

    /// Size of this item in bytes, including the header.
    pub fn get_size(&self) -> usize {
        self.get_header_size() + self.payload_size()
    }

    /// Size of this item in bytes, excluding the header.
    pub fn payload_size(&self) -> usize {
        self.payload_size
    }

    fn get_header_size(&self) -> usize {
        if self.is_long() {
            3
        } else {
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_is_rejected() {
        assert!(HidReportDescriptorItem::create(&[]).is_none());
    }

    #[test]
    fn short_item_with_one_byte_payload() {
        // Global usage page with a one-byte payload: header 0x05, payload 0x01.
        let item = HidReportDescriptorItem::create(&[0x05, 0x01]).unwrap();
        assert_eq!(item.tag(), Tag::kTagUsagePage);
        assert!(!item.is_long());
        assert_eq!(item.payload_size(), 1);
        assert_eq!(item.get_size(), 2);
        assert_eq!(item.get_short_data(), 0x01);
    }

    #[test]
    fn short_item_with_size_three_has_four_bytes() {
        let item = HidReportDescriptorItem::create(&[0x0B, 1, 2, 3, 4]).unwrap();
        assert_eq!(item.tag(), Tag::kTagUsage);
        assert_eq!(item.payload_size(), 4);
        assert_eq!(item.get_size(), 5);
        assert_eq!(item.get_short_data(), u32::from_ne_bytes([1, 2, 3, 4]));
    }

    #[test]
    fn truncated_payload_keeps_zero_data() {
        // Size three announces four payload bytes, but only two follow.
        let item = HidReportDescriptorItem::create(&[0x0B, 1, 2]).unwrap();
        assert_eq!(item.payload_size(), 4);
        assert_eq!(item.get_short_data(), 0);
    }

    #[test]
    fn long_item_reads_the_payload_size_from_the_second_byte() {
        let item = HidReportDescriptorItem::create(&[0xFE, 7, 0]).unwrap();
        assert!(item.is_long());
        assert_eq!(item.tag(), Tag::kTagLong);
        assert_eq!(item.payload_size(), 7);
        assert_eq!(item.get_size(), 10);
    }

    #[test]
    fn long_item_without_a_size_byte_has_no_payload() {
        let item = HidReportDescriptorItem::create(&[0xFE]).unwrap();
        assert!(item.is_long());
        assert_eq!(item.payload_size(), 0);
        assert_eq!(item.get_size(), 3);
    }

    #[test]
    fn report_info_round_trips_through_bits() {
        let info = ReportInfo::from_bits(0x0000_0101);
        assert!(info.data_or_constant);
        assert!(info.bit_field_or_buffer);
        assert!(!info.array_or_variable);
        assert_eq!(info.to_bits(), 0x0000_0101);
    }
}
