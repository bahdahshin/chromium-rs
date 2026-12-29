// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/cbor_util.h` and `device/fido/cbor_util.cc`: redaction of
//! values in a CBOR tree.

use components_cbor_s1::values::{MapValue, Value};

/// `fido_cbor_util::Path`: the keys of one path, as CBOR values.
pub fn path<T: Into<Value>, const N: usize>(args: [T; N]) -> [Value; N] {
    args.map(Into::into)
}

/// `fido_cbor_util::RedactValueAtPaths`: returns a copy of `cbor` in which the
/// value at each path is replaced by the string `"[redacted]"`. A path that
/// is missing from the value is ignored. Paths go through arrays on their own,
/// so each array element is redacted in turn.
pub fn redact_value_at_paths(cbor: &Value, paths_to_redact: &[&[Value]]) -> Value {
    let mut response = cbor.clone();
    for field_to_redact in paths_to_redact {
        redact_path(&mut response, field_to_redact);
    }
    response
}

/// `RedactPath`, in `fido_cbor_util_internal`.
fn redact_path(cbor: &mut Value, path: &[Value]) {
    if let Value::Array(array) = cbor {
        // Mutate all the elements in the array.
        for value in array.iter_mut() {
            redact_path(value, path);
        }
        return;
    }
    let Some((field, rest)) = path.split_first() else {
        // Only maps and arrays are supported; an empty path does nothing.
        return;
    };
    let Value::Map(map) = cbor else {
        return;
    };
    // The map has no mutable lookup, so its entries are rebuilt. They stay
    // sorted and unique, because the key order is kept.
    let mut entries: Vec<(Value, Value)> = map
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let Some(index) = entries.iter().position(|(key, _)| key == field) else {
        // Could not find some part of the path, bail out.
        return;
    };
    if rest.is_empty() {
        // Found the leaf, replace the map value regardless of its type.
        entries[index].1 = Value::from("[redacted]");
    } else {
        redact_path(&mut entries[index].1, rest);
    }
    *map = MapValue::from_sorted_unique(entries);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `FidoCborUtilTest.RedactValueAtPaths`.
    #[test]
    fn fido_cbor_util_redact_value_at_paths() {
        let mut map = MapValue::new();
        map.insert(Value::from("secret"), Value::from("password"));
        map.insert(Value::from("public"), Value::from("hello"));
        let val = Value::Map(map);
        let secret = path(["secret"]);
        let redacted = redact_value_at_paths(&val, &[&secret]);
        let Value::Map(redacted_map) = &redacted else {
            panic!("not a map");
        };
        assert_eq!(
            redacted_map
                .get(&Value::from("secret"))
                .map(Value::get_string),
            Some("[redacted]")
        );
        assert_eq!(
            redacted_map
                .get(&Value::from("public"))
                .map(Value::get_string),
            Some("hello")
        );
    }
}
