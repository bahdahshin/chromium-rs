// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/printing/usb_printer_id.h` and `.cc`.
//!
//! The IEEE 1284 Device ID is bytes, so keys and values are `Vec<u8>`.

use std::collections::BTreeMap;

/// Keys and values of an IEEE 1284 Device ID. A key maps to its values.
pub type DeviceIdMapping = BTreeMap<Vec<u8>, Vec<Vec<u8>>>;

const MANUFACTURER: &[u8] = b"MANUFACTURER";
const MANUFACTURER_ABBR: &[u8] = b"MFG";
const MODEL: &[u8] = b"MODEL";
const MODEL_ABBR: &[u8] = b"MDL";
const COMMAND_SET: &[u8] = b"COMMAND SET";
const COMMAND_SET_ABBR: &[u8] = b"CMD";
const CHROMEOS_RAW_ID: &[u8] = b"CHROMEOS_RAW_ID";

/// The six ASCII characters that `base::TRIM_WHITESPACE` removes from a
/// `std::string`.
fn is_trim_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

fn trim_whitespace(mut text: &[u8]) -> &[u8] {
    while let [first, rest @ ..] = text {
        if !is_trim_whitespace(*first) {
            break;
        }
        text = rest;
    }
    while let [rest @ .., last] = text {
        if !is_trim_whitespace(*last) {
            break;
        }
        text = rest;
    }
    text
}

/// `base::SplitString` with `TRIM_WHITESPACE` and `SPLIT_WANT_NONEMPTY` on a
/// single byte separator. Each piece is trimmed, and the empty ones are left
/// out.
fn split_trimmed_nonempty(text: &[u8], separator: u8) -> Vec<&[u8]> {
    text.split(|byte| *byte == separator)
        .map(trim_whitespace)
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// `base::SplitStringIntoKeyValuePairs` with the rules of
/// `AppendStringViewKeyValue`. A pair is `(key, value)`. The value starts after
/// all leading delimiters of the value. A pair without a key delimiter has an
/// empty key.
fn split_key_value_pairs(
    input: &[u8],
    kv_delimiter: u8,
    pair_delimiter: u8,
) -> Vec<(&[u8], &[u8])> {
    split_trimmed_nonempty(input, pair_delimiter)
        .into_iter()
        .map(
            |pair| match pair.iter().position(|byte| *byte == kv_delimiter) {
                None => (&pair[..0], &pair[..0]),
                Some(key_end) => {
                    let key = &pair[..key_end];
                    let remains = &pair[key_end..];
                    let value_start = remains
                        .iter()
                        .position(|byte| *byte != kv_delimiter)
                        .unwrap_or(remains.len());
                    (key, &remains[value_start..])
                }
            },
        )
        .collect()
}

/// `chromeos::UsbPrinterId`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsbPrinterId {
    raw_id: Vec<u8>,
    make: Vec<u8>,
    model: Vec<u8>,
    /// List of supported document formats (MIME types).
    command_set: Vec<Vec<u8>>,
}

impl UsbPrinterId {
    /// `UsbPrinterId()`: every field is empty.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses `device_id_data`, the data portion of the response to a USB
    /// Printer Class-Specific GET_DEVICE_ID Request.
    pub fn from_device_id_data(device_id_data: &[u8]) -> Self {
        let mut id = Self::new();
        let mappings = build_device_id_mapping(device_id_data);

        // Save the original ID.
        if let Some(raw) = mappings.get(CHROMEOS_RAW_ID).and_then(|v| v.first()) {
            id.raw_id = raw.clone();
        }

        // Save make.
        if let Some(values) = mappings
            .get(MANUFACTURER)
            .or_else(|| mappings.get(MANUFACTURER_ABBR))
        {
            if let Some(first) = values.first() {
                id.make = first.clone();
            }
        }

        // Save model.
        if let Some(values) = mappings.get(MODEL).or_else(|| mappings.get(MODEL_ABBR)) {
            if let Some(first) = values.first() {
                id.model = first.clone();
            }
        }

        // Save command set.
        if let Some(values) = mappings
            .get(COMMAND_SET)
            .or_else(|| mappings.get(COMMAND_SET_ABBR))
        {
            id.command_set = values.clone();
        }
        id
    }

    /// `make()`.
    pub fn make(&self) -> &[u8] {
        &self.make
    }

    /// `model()`.
    pub fn model(&self) -> &[u8] {
        &self.model
    }

    /// `command_set()`.
    pub fn command_set(&self) -> &[Vec<u8>] {
        &self.command_set
    }

    /// `raw_id()`.
    pub fn raw_id(&self) -> &[u8] {
        &self.raw_id
    }

    /// `set_make()`, only used in testing.
    pub fn set_make(&mut self, make: Vec<u8>) {
        self.make = make;
    }

    /// `set_model()`, only used in testing.
    pub fn set_model(&mut self, model: Vec<u8>) {
        self.model = model;
    }

    /// `set_command_set()`, only used in testing.
    pub fn set_command_set(&mut self, command_set: Vec<Vec<u8>>) {
        self.command_set = command_set;
    }

    /// `set_raw_id()`, only used in testing.
    pub fn set_raw_id(&mut self, raw_id: Vec<u8>) {
        self.raw_id = raw_id;
    }
}

/// `chromeos::BuildDeviceIdMapping`. The first two bytes hold the length, and
/// are skipped. Terms with an empty key, or without values, are left out. The
/// whole ID is added under `CHROMEOS_RAW_ID`, after any value that the ID
/// already had under that key.
pub fn build_device_id_mapping(data: &[u8]) -> DeviceIdMapping {
    // Must contain at least the length information.
    let Some(printer_id) = data.get(2..) else {
        return BTreeMap::new();
    };

    let mut ret: DeviceIdMapping = BTreeMap::new();
    for (key, value) in split_key_value_pairs(printer_id, b':', b';') {
        if key.is_empty() {
            continue;
        }
        let values: Vec<Vec<u8>> = split_trimmed_nonempty(value, b',')
            .into_iter()
            .map(<[u8]>::to_vec)
            .collect();
        if values.is_empty() {
            continue;
        }
        ret.insert(key.to_vec(), values);
    }
    ret.entry(CHROMEOS_RAW_ID.to_vec())
        .or_default()
        .push(printer_id.to_vec());
    ret
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Device ID with the two length bytes, as the device sends it. The
    /// terms are in key order, as the test helper writes them.
    const DEFAULT_DEVICE_ID: &[u8] = b"xxCMD:ESCPL2,BDC,D4,END4,GENEP;MDL:ET-2700;MFG:EPSON;";

    fn default_mapping() -> DeviceIdMapping {
        let mut mapping = DeviceIdMapping::new();
        mapping.insert(
            b"CMD".to_vec(),
            ["ESCPL2", "BDC", "D4", "END4", "GENEP"]
                .iter()
                .map(|value| value.as_bytes().to_vec())
                .collect(),
        );
        mapping.insert(b"MDL".to_vec(), vec![b"ET-2700".to_vec()]);
        mapping.insert(b"MFG".to_vec(), vec![b"EPSON".to_vec()]);
        mapping
    }

    #[test]
    fn empty_device_id() {
        assert!(build_device_id_mapping(&[]).is_empty());
        // The length bytes alone give no terms, but the raw ID is the empty
        // text after them.
        let mapping = build_device_id_mapping(b"xx");
        assert_eq!(mapping.get(CHROMEOS_RAW_ID), Some(&vec![Vec::new()]));
        assert_eq!(mapping.len(), 1);
    }

    #[test]
    fn simple_sanity_test() {
        let mut expected = default_mapping();
        // The output also includes the original buffer, without the two
        // leading size bytes.
        expected.insert(
            CHROMEOS_RAW_ID.to_vec(),
            vec![DEFAULT_DEVICE_ID[2..].to_vec()],
        );
        assert_eq!(build_device_id_mapping(DEFAULT_DEVICE_ID), expected);
    }

    #[test]
    fn usb_printer_id_reads_the_fields() {
        let id = UsbPrinterId::from_device_id_data(DEFAULT_DEVICE_ID);
        assert_eq!(id.make(), b"EPSON");
        assert_eq!(id.model(), b"ET-2700");
        assert_eq!(
            id.command_set(),
            ["ESCPL2", "BDC", "D4", "END4", "GENEP"]
                .iter()
                .map(|value| value.as_bytes().to_vec())
                .collect::<Vec<_>>()
                .as_slice()
        );
        assert_eq!(id.raw_id(), &DEFAULT_DEVICE_ID[2..]);
    }

    #[test]
    fn raw_id_from_a_term_comes_first() {
        // The raw ID of the device is added after the term of the same name,
        // and the first value is the one that UsbPrinterId keeps.
        let data = b"xxCHROMEOS_RAW_ID:abc;MFG:EPSON;";
        let mapping = build_device_id_mapping(data);
        assert_eq!(
            mapping.get(CHROMEOS_RAW_ID),
            Some(&vec![b"abc".to_vec(), data[2..].to_vec()])
        );
        assert_eq!(UsbPrinterId::from_device_id_data(data).raw_id(), b"abc");
    }

    #[test]
    fn abbreviated_keys_are_used_when_full_keys_are_missing() {
        let mapping = build_device_id_mapping(b"xxMFG:Acme;MDL:Gadget 9;CMD:PCL,PS;");
        let id = UsbPrinterId::from_device_id_data(b"xxMFG:Acme;MDL:Gadget 9;CMD:PCL,PS;");
        assert_eq!(id.make(), b"Acme");
        assert_eq!(id.model(), b"Gadget 9");
        assert_eq!(
            id.command_set(),
            [b"PCL".to_vec(), b"PS".to_vec()].as_slice()
        );
        assert!(mapping.contains_key(b"MFG".as_slice()));
    }

    #[test]
    fn whitespace_and_empty_terms_are_dropped() {
        // A key keeps the spaces before its delimiter, so "MANUFACTURER " is a
        // different key. The value skips the delimiters that follow the key.
        let data = b"xx; : ;MANUFACTURER:  Acme Corp ;MODEL:  ;COMMAND SET: PCL , ,PS ;MFG :X;";
        let mapping = build_device_id_mapping(data);
        assert!(!mapping.contains_key(b"".as_slice()));
        assert!(!mapping.contains_key(b"MODEL".as_slice()));
        assert_eq!(
            mapping.get(b"MANUFACTURER".as_slice()),
            Some(&vec![b"Acme Corp".to_vec()])
        );
        assert_eq!(mapping.get(b"MFG ".as_slice()), Some(&vec![b"X".to_vec()]));
        assert!(!mapping.contains_key(b"MFG".as_slice()));
        assert_eq!(
            mapping.get(b"COMMAND SET".as_slice()),
            Some(&vec![b"PCL".to_vec(), b"PS".to_vec()])
        );
    }

    #[test]
    fn setters_set_the_fields() {
        let mut id = UsbPrinterId::new();
        id.set_make(b"M".to_vec());
        id.set_model(b"N".to_vec());
        id.set_command_set(vec![b"X".to_vec()]);
        id.set_raw_id(b"R".to_vec());
        assert_eq!(id.make(), b"M");
        assert_eq!(id.model(), b"N");
        assert_eq!(id.command_set(), [b"X".to_vec()].as_slice());
        assert_eq!(id.raw_id(), b"R");
    }
}
