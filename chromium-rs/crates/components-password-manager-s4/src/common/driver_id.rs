// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/common/driver_id.h`.
//!
//! `DriverId` is `base::IdType32<PasswordManagerDriverTag>`: a signed 32-bit
//! id whose value 0 is the invalid id. The C++ type is strongly typed, so only
//! the operations of the id type are given here.

/// `password_manager::DriverId`. The default value is the invalid id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DriverId(i32);

impl DriverId {
    /// The invalid id, which is also the default value.
    pub const INVALID: DriverId = DriverId(0);

    /// `IdType32(int32_t)`: wraps `value` without checks.
    pub const fn new(value: i32) -> Self {
        DriverId(value)
    }

    /// `is_valid()`: true unless this is the invalid id.
    pub const fn is_valid(self) -> bool {
        self.0 != Self::INVALID.0
    }

    /// `GetUnsafeValue()`.
    pub const fn unsafe_value(self) -> i32 {
        self.0
    }
}
