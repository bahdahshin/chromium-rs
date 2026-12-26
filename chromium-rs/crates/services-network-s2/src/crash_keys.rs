// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/crash_keys.{h,cc}`.

use std::cell::OnceCell;

use components_crash_s1::crash_key_base_support::{
    allocate_crash_key_string, clear_crash_key_string, set_crash_key_string, BaseCrashKeyString,
    CrashKeySize,
};

thread_local! {
    /// The crash key, allocated the first time it is used. The C++ keeps it in
    /// a function-local static, which holds null when no crash key support is
    /// installed. That null is kept here too.
    static CRASH_KEY: OnceCell<Option<&'static BaseCrashKeyString>> = const { OnceCell::new() };
}

/// `GetCrashKey()`: the `network_deserialization` crash key, with 32 bytes.
fn get_crash_key() -> Option<&'static BaseCrashKeyString> {
    CRASH_KEY.with(|cell| {
        *cell.get_or_init(|| {
            allocate_crash_key_string("network_deserialization", CrashKeySize::Size32)
        })
    })
}

/// `network::debug::SetDeserializationCrashKeyString`.
pub fn set_deserialization_crash_key_string(value: &[u8]) {
    if let Some(crash_key) = get_crash_key() {
        set_crash_key_string(crash_key, value);
    }
}

/// `network::debug::ClearDeserializationCrashKeyString`.
pub fn clear_deserialization_crash_key_string() {
    if let Some(crash_key) = get_crash_key() {
        clear_crash_key_string(crash_key);
    }
}
