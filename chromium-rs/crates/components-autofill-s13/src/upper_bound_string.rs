// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/database_utils/upper_bound_string.h` and `.cc`.

/// `database_utils::UpperBoundString()`: the prefix followed by the byte
/// 0xFF. The C++ `std::string` may hold any bytes, so this returns bytes.
pub fn upper_bound_string(prefix: &[u8]) -> Vec<u8> {
    let mut upper_bound = prefix.to_vec();
    upper_bound.push(u8::MAX);
    upper_bound
}
