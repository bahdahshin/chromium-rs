// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluetooth_gatt_attribute_helpers.h` and `.cc`: reads
//! the options of a BlueZ GATT call, which are an `a{sv}` D-Bus dictionary.

use std::collections::BTreeMap;

use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::MessageReader;

/// `bluez::ReadOptions`: reads the `a{sv}` array of `reader` into `options`.
/// Each key maps to its variant, which is read by a `MessageReader`.
///
/// On failure, `options` is cleared and `false` is returned. A key that is
/// repeated replaces the variant of the earlier one, as `emplace` followed by
/// `at` does in C++.
///
/// The C++ also returns `false` when `options` is null. A Rust reference cannot
/// be null, so that case does not exist here.
pub fn read_options<L: LibDbus>(
    reader: &mut MessageReader<L>,
    options: &mut BTreeMap<String, MessageReader<L>>,
) -> bool {
    let mut array_reader = MessageReader::new(None);
    if !reader.pop_array(&mut array_reader) {
        return false;
    }
    let mut dict_entry_reader = MessageReader::new(None);
    let mut key = String::new();
    while array_reader.has_more_data() {
        if !array_reader.pop_dict_entry(&mut dict_entry_reader)
            || !dict_entry_reader.pop_string(&mut key)
        {
            options.clear();
            return false;
        }
        let value = options
            .entry(key.clone())
            .or_insert_with(|| MessageReader::new(None));
        if !dict_entry_reader.pop_variant(value) {
            options.clear();
            return false;
        }
    }
    true
}
