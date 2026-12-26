// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers that map enum values to strings. Ports `remoting/base/name_value_map.h`.

/// `NameMapElement<T>`: one value with its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameMapElement<T> {
    pub value: T,
    pub name: &'static str,
}

/// `ValueToNameUnchecked`: the name of `value`, or `None` if it is not in `map`.
pub fn value_to_name_unchecked<T: PartialEq + Copy>(
    map: &[NameMapElement<T>],
    value: T,
) -> Option<&'static str> {
    map.iter()
        .find(|entry| entry.value == value)
        .map(|entry| entry.name)
}

/// `ValueToName`. A value that is not in `map` fails a `DCHECK` in C++; here
/// it is a `debug_assert`, and the result is the empty string in release
/// builds (C++ returns a null pointer).
pub fn value_to_name<T: PartialEq + Copy>(map: &[NameMapElement<T>], value: T) -> &'static str {
    let result = value_to_name_unchecked(map, value);
    debug_assert!(result.is_some(), "value is not in the name map");
    result.unwrap_or("")
}

/// `NameToValue`: the value called `name`, or `None`.
pub fn name_to_value<T: Copy>(map: &[NameMapElement<T>], name: &str) -> Option<T> {
    map.iter()
        .find(|entry| entry.name == name)
        .map(|entry| entry.value)
}
