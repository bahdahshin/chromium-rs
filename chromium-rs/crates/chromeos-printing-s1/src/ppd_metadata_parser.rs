// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/printing/ppd_metadata_parser.h` and `.cc`.
//!
//! The parsing functions read PPD metadata JSON. Each `parse_*` function
//! attempts to parse as much of the JSON as it can, returns `None` on an
//! irrecoverable error, and never returns `Some` of an empty container.
//!
//! The C++ maps are `base::flat_map`s, which are sorted by key. The Rust maps
//! are `BTreeMap`s, which are also sorted by key.

use std::collections::BTreeMap;

use chromium_base::strings::string_to_int;
use chromium_base::value::{Dict, JsonOptions, Value};

use crate::version::Version;

/// Limitations on when a PPD is shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Restrictions {
    pub min_milestone: Option<Version>,
    pub max_milestone: Option<Version>,
}

/// The manufacturer and model of a reverse index entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReverseIndexLeaf {
    pub manufacturer: String,
    pub model: String,
}

/// A printer parsed from printers metadata.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedPrinter {
    pub user_visible_printer_name: String,
    pub effective_make_and_model: String,
    pub restrictions: Restrictions,
}

/// A single leaf value of a forward index.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedIndexLeaf {
    pub ppd_basename: String,
    pub restrictions: Restrictions,
    pub license: String,
}

/// The leaf values of one effective-make-and-model string.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedIndexValues {
    pub values: Vec<ParsedIndexLeaf>,
}

/// Maps manufacturer names to basenames of printers metadata.
pub type ParsedManufacturers = BTreeMap<String, String>;

pub type ParsedPrinters = Vec<ParsedPrinter>;

/// Keyed on effective-make-and-model strings.
pub type ParsedIndex = BTreeMap<String, ParsedIndexValues>;

/// Maps USB product IDs to effective-make-and-model strings.
pub type ParsedUsbIndex = BTreeMap<i32, String>;

/// Maps USB vendor IDs to manufacturer names.
pub type ParsedUsbVendorIdMap = BTreeMap<i32, String>;

/// Keyed on effective-make-and-model strings.
pub type ParsedReverseIndex = BTreeMap<String, ReverseIndexLeaf>;

/// The JSON type that a key must have.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    List,
    Dict,
}

/// Parses `input` as a dictionary, then returns the value of `key`, which must
/// have the type `kind` and must not be empty.
///
/// Parsing uses `JSON_PARSE_CHROMIUM_EXTENSIONS`.
fn parse_json_and_unnest_key(input: &str, key: &str, kind: Kind) -> Option<Value> {
    let Some(Value::Dict(mut parsed)) =
        Value::from_json_with(input, JsonOptions::CHROMIUM_EXTENSIONS)
    else {
        return None;
    };
    let unnested = parsed.remove(key)?;
    let is_empty = match (&unnested, kind) {
        (Value::List(list), Kind::List) => list.is_empty(),
        (Value::Dict(dict), Kind::Dict) => dict.is_empty(),
        _ => return None,
    };
    (!is_empty).then_some(unnested)
}

/// Returns the restrictions of a dictionary. A milestone that is not a number,
/// or that does not make a valid version, is left unset.
fn parse_restrictions_from_dict(dict: &Dict) -> Restrictions {
    let mut restrictions = Restrictions::default();
    if let Some(min) = dict.get("minMilestone").and_then(Value::as_double) {
        let min_milestone = Version::new(&(min as i32).to_string());
        if min_milestone.is_valid() {
            restrictions.min_milestone = Some(min_milestone);
        }
    }
    if let Some(max) = dict.get("maxMilestone").and_then(Value::as_double) {
        let max_milestone = Version::new(&(max as i32).to_string());
        if max_milestone.is_valid() {
            restrictions.max_milestone = Some(max_milestone);
        }
    }
    restrictions
}

/// Returns a printer from a leaf dictionary of printers metadata. The name and
/// the effective make and model must be non-empty strings.
fn parse_printer_from_dict(dict: &Dict) -> Option<ParsedPrinter> {
    let effective_make_and_model = dict.get("emm").and_then(Value::as_str)?;
    let name = dict.get("name").and_then(Value::as_str)?;
    if effective_make_and_model.is_empty() || name.is_empty() {
        return None;
    }
    let restrictions = match dict.get("restriction").and_then(Value::as_dict) {
        Some(restriction) => parse_restrictions_from_dict(restriction),
        None => Restrictions::default(),
    };
    Some(ParsedPrinter {
        user_visible_printer_name: name.to_string(),
        effective_make_and_model: effective_make_and_model.to_string(),
        restrictions,
    })
}

/// Returns a leaf of a forward index. The name must be a string; an empty
/// name is kept. An empty license is left unset.
fn parsed_index_leaf_from(value: &Value) -> Option<ParsedIndexLeaf> {
    let Value::Dict(dict) = value else {
        return None;
    };
    let ppd_basename = dict.get("name").and_then(Value::as_str)?;
    let restrictions = match dict.get("restriction").and_then(Value::as_dict) {
        Some(restriction) => parse_restrictions_from_dict(restriction),
        None => Restrictions::default(),
    };
    let license = match dict.get("license").and_then(Value::as_str) {
        Some(license) if !license.is_empty() => license.to_string(),
        _ => String::new(),
    };
    Some(ParsedIndexLeaf {
        ppd_basename: ppd_basename.to_string(),
        restrictions,
        license,
    })
}

/// Returns the leaf values of one forward index entry. Leaves that do not
/// parse are skipped. Returns `None` if no leaf is left.
fn unnest_ppd_metadata(value: &Value) -> Option<ParsedIndexValues> {
    let Value::Dict(dict) = value else {
        return None;
    };
    let leaves = dict.get("ppdMetadata").and_then(Value::as_list)?;
    if leaves.is_empty() {
        return None;
    }
    let values: Vec<ParsedIndexLeaf> = leaves.iter().filter_map(parsed_index_leaf_from).collect();
    if values.is_empty() {
        return None;
    }
    Some(ParsedIndexValues { values })
}

/// Parses `locales_json` and returns the list of locales. Values that are not
/// strings are skipped.
pub fn parse_locales(locales_json: &str) -> Option<Vec<String>> {
    let Some(Value::List(list)) = parse_json_and_unnest_key(locales_json, "locales", Kind::List)
    else {
        return None;
    };
    let locales: Vec<String> = list
        .iter()
        .filter_map(|value| value.as_str().map(str::to_string))
        .collect();
    (!locales.is_empty()).then_some(locales)
}

/// Parses `manufacturers_json`. Values that are not strings are skipped.
pub fn parse_manufacturers(manufacturers_json: &str) -> Option<ParsedManufacturers> {
    let Some(Value::Dict(files)) =
        parse_json_and_unnest_key(manufacturers_json, "filesMap", Kind::Dict)
    else {
        return None;
    };
    let manufacturers: ParsedManufacturers = files
        .iter()
        .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_string())))
        .collect();
    (!manufacturers.is_empty()).then_some(manufacturers)
}

/// Parses `forward_index_json`. Entries without a usable `ppdMetadata` list are
/// skipped.
pub fn parse_forward_index(forward_index_json: &str) -> Option<ParsedIndex> {
    let Some(Value::Dict(ppd_index)) =
        parse_json_and_unnest_key(forward_index_json, "ppdIndex", Kind::Dict)
    else {
        return None;
    };
    let parsed: ParsedIndex = ppd_index
        .iter()
        .filter_map(|(key, value)| Some((key.clone(), unnest_ppd_metadata(value)?)))
        .collect();
    (!parsed.is_empty()).then_some(parsed)
}

/// Parses `usb_index_json`. Keys that are not integers, and entries without a
/// non-empty `effectiveMakeAndModel`, are skipped.
pub fn parse_usb_index(usb_index_json: &str) -> Option<ParsedUsbIndex> {
    let Some(Value::Dict(usb_index)) =
        parse_json_and_unnest_key(usb_index_json, "usbIndex", Kind::Dict)
    else {
        return None;
    };
    let mut parsed = ParsedUsbIndex::new();
    for (key, value) in &usb_index {
        let Some(product_id) = string_to_int::<i32>(key) else {
            continue;
        };
        let Value::Dict(leaf) = value else {
            continue;
        };
        let Some(effective_make_and_model) = leaf
            .get("effectiveMakeAndModel")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
        else {
            continue;
        };
        parsed.insert(product_id, effective_make_and_model.to_string());
    }
    (!parsed.is_empty()).then_some(parsed)
}

/// Parses `usb_vendor_id_map_json`. Entries without an integer `vendorId` or a
/// non-empty `vendorName` are skipped.
pub fn parse_usb_vendor_id_map(usb_vendor_id_map_json: &str) -> Option<ParsedUsbVendorIdMap> {
    let Some(Value::List(entries)) =
        parse_json_and_unnest_key(usb_vendor_id_map_json, "entries", Kind::List)
    else {
        return None;
    };
    let mut usb_vendor_ids = ParsedUsbVendorIdMap::new();
    for entry in &entries {
        let Value::Dict(description) = entry else {
            continue;
        };
        let vendor_id = description.get("vendorId").and_then(Value::as_int);
        let vendor_name = description.get("vendorName").and_then(Value::as_str);
        if let (Some(vendor_id), Some(vendor_name)) = (vendor_id, vendor_name) {
            if !vendor_name.is_empty() {
                usb_vendor_ids.insert(vendor_id, vendor_name.to_string());
            }
        }
    }
    (!usb_vendor_ids.is_empty()).then_some(usb_vendor_ids)
}

/// Parses `printers_json`. Printers that do not parse are skipped.
pub fn parse_printers(printers_json: &str) -> Option<ParsedPrinters> {
    let Some(Value::List(list)) = parse_json_and_unnest_key(printers_json, "printers", Kind::List)
    else {
        return None;
    };
    let printers: ParsedPrinters = list
        .iter()
        .filter_map(|value| match value {
            Value::Dict(dict) => parse_printer_from_dict(dict),
            _ => None,
        })
        .collect();
    (!printers.is_empty()).then_some(printers)
}

/// Parses `reverse_index_json`. Entries without a non-empty manufacturer and
/// model are skipped.
pub fn parse_reverse_index(reverse_index_json: &str) -> Option<ParsedReverseIndex> {
    let Some(Value::Dict(makes_and_models)) =
        parse_json_and_unnest_key(reverse_index_json, "reverseIndex", Kind::Dict)
    else {
        return None;
    };
    let mut parsed = ParsedReverseIndex::new();
    for (key, value) in &makes_and_models {
        let Value::Dict(entry) = value else {
            continue;
        };
        let manufacturer = entry.get("manufacturer").and_then(Value::as_str);
        let model = entry.get("model").and_then(Value::as_str);
        if let (Some(manufacturer), Some(model)) = (manufacturer, model) {
            if !manufacturer.is_empty() && !model.is_empty() {
                parsed.insert(
                    key.clone(),
                    ReverseIndexLeaf {
                        manufacturer: manufacturer.to_string(),
                        model: model.to_string(),
                    },
                );
            }
        }
    }
    (!parsed.is_empty()).then_some(parsed)
}

#[cfg(test)]
#[path = "ppd_metadata_parser_tests.rs"]
mod tests;
