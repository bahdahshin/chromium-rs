// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/macros.h`.
//!
//! The C macros become Rust items: `MOJO_LEGACY_ALIGNAS` is `#[repr(align)]`,
//! and `MOJO_LEGACY_ALIGNOF` is `std::mem::align_of`. `MOJO_LEGACY_POINTER_FIELD`
//! adds padding for 32-bit pointers, and `MOJO_LEGACY_STATIC_ASSERT` checks C
//! struct sizes. Neither is needed here, so they are not ported.

/// `MOJO_LEGACY_IS_STRUCT_FIELD_PRESENT`. True if a field that ends at byte
/// `field_offset + field_size` is inside a struct whose `struct_size` is given.
pub const fn is_struct_field_present(
    struct_size: u32,
    field_offset: usize,
    field_size: usize,
) -> bool {
    field_offset.saturating_add(field_size) <= struct_size as usize
}
