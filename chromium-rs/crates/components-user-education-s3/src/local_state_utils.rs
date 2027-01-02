// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/local_state/local_state_utils.h` and
//! `local_state_utils.cc`.
//!
//! [`get_prefs_as_json`] writes the preferences of a pref service as pretty
//! printed JSON, with the value and the metadata of each preference.
//!
//! ## Differences from the C++
//!
//! - The C++ checks `ENABLE_EXTENSIONS_CORE` at build time. This port takes the
//!   branch that is compiled in desktop builds, where extensions are enabled:
//!   the extension metadata is written. The other branch is not ported.
//! - The pretty JSON writer is in this file, because the `chromium-base` JSON
//!   writer is compact only. It uses the same layout as
//!   `JSONWriter::OPTIONS_PRETTY_PRINT`: two spaces per level, `": "` after a key,
//!   and `{}` or `[]` for an empty dictionary or list. Scalars are written by
//!   `Value::to_json`.
//! - A preference with no store is the C++ `INVALID_STORE`, which is `None`.

use chromium_base::value::{Dict, List, Value};
use components_prefs_s1::pref_value_store::PrefStoreType;
use components_prefs_s2::pref_service::{PrefService, PreferenceValueAndStore};

/// `GetPrefsMetadata(pref_value_store_type)`: the metadata strings of the store
/// of a preference. `None` is the invalid store.
fn get_prefs_metadata(store: Option<PrefStoreType>) -> List {
    let names: &[&str] = match store {
        Some(PrefStoreType::Managed) => &["managed"],
        Some(PrefStoreType::SupervisedUser) => &["managed_by_custodian"],
        Some(PrefStoreType::Extension) => &["extension_controlled", "extension_modifiable"],
        Some(PrefStoreType::CommandLine) => &["command_line_controlled", "extension_modifiable"],
        Some(PrefStoreType::User) => {
            &["user_controlled", "user_modifiable", "extension_modifiable"]
        }
        Some(PrefStoreType::Recommended) => {
            &["recommended", "user_modifiable", "extension_modifiable"]
        }
        Some(PrefStoreType::Default) => &["default", "user_modifiable", "extension_modifiable"],
        None => &["user_modifiable", "extension_modifiable"],
    };
    names
        .iter()
        .map(|name| Value::String((*name).to_string()))
        .collect()
}

/// `HasValidPrefix(pref_name, valid_prefixes)`.
fn has_valid_prefix(pref_name: &str, valid_prefixes: &[String]) -> bool {
    valid_prefixes
        .iter()
        .any(|prefix| pref_name.starts_with(prefix.as_str()))
}

/// `base::DictValue::SetByDottedPath(path, value)`: sets `value` at the dotted
/// `path`, and creates the dictionaries on the way. A path component that is not
/// a dictionary is replaced by one.
fn set_by_dotted_path(dict: &mut Dict, path: &str, value: Value) {
    match path.split_once('.') {
        None => {
            dict.insert(path.to_string(), value);
        }
        Some((head, rest)) => {
            let entry = dict
                .entry(head.to_string())
                .or_insert_with(|| Value::Dict(Dict::new()));
            if !matches!(entry, Value::Dict(_)) {
                *entry = Value::Dict(Dict::new());
            }
            if let Value::Dict(child) = entry {
                set_by_dotted_path(child, rest, value);
            }
        }
    }
}

/// Writes `value` as pretty printed JSON. Returns false if a number cannot be
/// written, which is the failure of the C++ `JSONWriter`.
fn write_pretty(value: &Value, depth: usize, out: &mut String) -> bool {
    match value {
        Value::Dict(dict) => {
            if dict.is_empty() {
                out.push_str("{}");
                return true;
            }
            out.push_str("{\n");
            for (index, (key, child)) in dict.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                push_indent(out, depth + 1);
                out.push_str(&Value::String(key.clone()).to_json());
                out.push_str(": ");
                if !write_pretty(child, depth + 1, out) {
                    return false;
                }
            }
            out.push('\n');
            push_indent(out, depth);
            out.push('}');
        }
        Value::List(list) => {
            if list.is_empty() {
                out.push_str("[]");
                return true;
            }
            out.push_str("[\n");
            for (index, child) in list.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                push_indent(out, depth + 1);
                if !write_pretty(child, depth + 1, out) {
                    return false;
                }
            }
            out.push('\n');
            push_indent(out, depth);
            out.push(']');
        }
        Value::Double(number) if !number.is_finite() => return false,
        scalar => out.push_str(&scalar.to_json()),
    }
    true
}

fn push_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

/// `GetPrefsAsJson(pref_service, accepted_prefixes)`: the preferences of the
/// service as JSON. If `accepted_prefixes` is not empty, only the preferences
/// whose names start with one of them are written. Returns `None` if the JSON
/// cannot be written.
pub fn get_prefs_as_json(
    pref_service: &PrefService,
    accepted_prefixes: &[String],
) -> Option<String> {
    get_prefs_values_as_json(
        pref_service.get_preferences_value_and_store(),
        accepted_prefixes,
    )
}

/// The body of [`get_prefs_as_json`], for the preferences that are already read
/// from a service.
pub fn get_prefs_values_as_json(
    values: Vec<PreferenceValueAndStore>,
    accepted_prefixes: &[String],
) -> Option<String> {
    let mut local_state_values = Dict::new();
    for preference in values {
        // Only the variations and UMA preferences are written, which have no PII.
        if !accepted_prefixes.is_empty() && !has_valid_prefix(&preference.name, accepted_prefixes) {
            continue;
        }
        let mut pref_details = Dict::new();
        pref_details.insert("value".to_string(), preference.value.clone());
        pref_details.insert(
            "metadata".to_string(),
            Value::List(get_prefs_metadata(preference.store)),
        );
        set_by_dotted_path(
            &mut local_state_values,
            &preference.name,
            Value::Dict(pref_details),
        );
    }
    let mut result = String::new();
    if !write_pretty(&Value::Dict(local_state_values), 0, &mut result) {
        return None;
    }
    Some(result)
}

#[cfg(test)]
#[path = "local_state_utils_unittest.rs"]
mod unittest;
