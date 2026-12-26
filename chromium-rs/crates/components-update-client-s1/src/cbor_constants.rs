// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cbor/constants.h`. The C++ `cbor::constants` namespace.

pub const ADDITIONAL_INFORMATION_MASK: u8 = 0x1F;
pub const MAJOR_TYPE_MASK: u8 = 0xE0;
pub const MAJOR_TYPE_BIT_SHIFT: u8 = 5;
pub const ADDITIONAL_INFORMATION_1_BYTE: u8 = 24;
pub const ADDITIONAL_INFORMATION_2_BYTES: u8 = 25;
pub const ADDITIONAL_INFORMATION_4_BYTES: u8 = 26;
pub const ADDITIONAL_INFORMATION_8_BYTES: u8 = 27;

/// `cbor::constants::kUnsupportedMajorType`. The C++ string is defined in
/// `components/cbor/reader.cc`, which is not in this slice.
pub const UNSUPPORTED_MAJOR_TYPE: &str = "Unsupported major type.";

/// `cbor::constants::SimpleValue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SimpleValue {
    False = 20,
    True = 21,
    Null = 22,
    Undefined = 23,
}
