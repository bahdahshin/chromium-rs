// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/platform/wayland/host/dump_util.h`: helpers that turn flags,
//! lists and map entries into text for dumps and logs.

use std::collections::BTreeMap;

/// `ToBoolString`: `base::ToString(bool)`, which is "true" or "false".
pub fn to_bool_string(b: bool) -> &'static str {
    if b {
        "true"
    } else {
        "false"
    }
}

/// `GetWindowName`: the C++ version reads the name of a window and always
/// returns "exits" for a window that is not null, and "nullptr" for null.
/// `window` is `None` for a null pointer.
pub fn get_window_name<T: ?Sized>(window: Option<&T>) -> &'static str {
    if window.is_some() {
        "exits"
    } else {
        "nullptr"
    }
}

/// `ListToString`: each element followed by a comma.
pub fn list_to_string<S: AsRef<str>>(list: &[S]) -> String {
    let mut out = String::new();
    for item in list {
        out.push_str(item.as_ref());
        out.push(',');
    }
    out
}

/// `ToMatchingKeyMaskString`: the values, each followed by a comma, whose key
/// shares at least one bit with `mask`. The entries are visited in key order,
/// as `std::map` does.
pub fn to_matching_key_mask_string<V: AsRef<str>>(mask: i32, map: &BTreeMap<i32, V>) -> String {
    let mut out = String::new();
    for (key, value) in map {
        if key & mask != 0 {
            out.push_str(value.as_ref());
            out.push(',');
        }
    }
    out
}

/// `GetMapValueOrDefault`: the value for `key`, or `default_value` when the
/// map has no such key.
pub fn get_map_value_or_default<'a, K: Ord, V: AsRef<str>>(
    map: &'a BTreeMap<K, V>,
    key: &K,
    default_value: &'a str,
) -> &'a str {
    match map.get(key) {
        Some(value) => value.as_ref(),
        None => default_value,
    }
}

/// `GetMapValueOrDefault(map, key)` with the C++ default argument
/// `default_value = "unknown"`.
pub fn get_map_value_or_unknown<'a, K: Ord, V: AsRef<str>>(
    map: &'a BTreeMap<K, V>,
    key: &K,
) -> &'a str {
    get_map_value_or_default(map, key, "unknown")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bool_strings() {
        assert_eq!("true", to_bool_string(true));
        assert_eq!("false", to_bool_string(false));
    }

    #[test]
    fn window_name_is_null_or_not() {
        let window = 5u8;
        assert_eq!("exits", get_window_name(Some(&window)));
        assert_eq!("nullptr", get_window_name::<u8>(None));
    }

    #[test]
    fn list_and_masks() {
        assert_eq!("", list_to_string::<String>(&[]));
        assert_eq!("a,b,", list_to_string(&["a", "b"]));

        let map: BTreeMap<i32, String> = [
            (1, "one".to_string()),
            (2, "two".to_string()),
            (4, "four".to_string()),
        ]
        .into_iter()
        .collect();
        assert_eq!("one,four,", to_matching_key_mask_string(5, &map));
        assert_eq!("", to_matching_key_mask_string(8, &map));
        assert_eq!("one,two,four,", to_matching_key_mask_string(7, &map));
    }

    #[test]
    fn map_value_or_default() {
        let map: BTreeMap<i32, String> = [(1, "one".to_string())].into_iter().collect();
        assert_eq!("one", get_map_value_or_default(&map, &1, "unknown"));
        assert_eq!("unknown", get_map_value_or_default(&map, &2, "unknown"));
        assert_eq!("one", get_map_value_or_unknown(&map, &1));
        assert_eq!("unknown", get_map_value_or_unknown(&map, &2));
    }
}
