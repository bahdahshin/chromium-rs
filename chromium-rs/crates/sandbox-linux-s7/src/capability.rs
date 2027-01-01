// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/system_headers/capability.h`: the capability
//! structures and constants of `<linux/capability.h>`, for the `capget` and
//! `capset` system calls.
//!
//! The values are the ones of the `#ifndef` fallbacks of the C++ header.

/// `_LINUX_CAPABILITY_VERSION_3`: the version of the capability header.
pub const LINUX_CAPABILITY_VERSION_3: u32 = 0x2008_0522;

/// `_LINUX_CAPABILITY_U32S_3`: the number of 32-bit words of each set.
pub const LINUX_CAPABILITY_U32S_3: usize = 2;

/// `CAP_TO_INDEX(x)`: the index of the 32-bit word that holds capability `x`.
pub const fn cap_to_index(x: u32) -> u32 {
    x >> 5
}

/// `CAP_TO_MASK(x)`: the bit of capability `x` in its 32-bit word.
pub const fn cap_to_mask(x: u32) -> u32 {
    1 << (x & 31)
}

/// `CAP_SYS_CHROOT`.
pub const CAP_SYS_CHROOT: u32 = 18;

/// `CAP_SYS_ADMIN`.
pub const CAP_SYS_ADMIN: u32 = 21;

/// `struct cap_hdr`: the header of `capget` and `capset`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CapHdr {
    pub version: u32,
    pub pid: i32,
}

/// `struct cap_data`: one set of capabilities, in one 32-bit word.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CapData {
    pub effective: u32,
    pub permitted: u32,
    pub inheritable: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_the_header() {
        assert_eq!(LINUX_CAPABILITY_VERSION_3, 0x2008_0522);
        assert_eq!(LINUX_CAPABILITY_U32S_3, 2);
        assert_eq!(CAP_SYS_CHROOT, 18);
        assert_eq!(CAP_SYS_ADMIN, 21);
    }

    #[test]
    fn index_and_mask_of_a_capability() {
        assert_eq!(cap_to_index(CAP_SYS_ADMIN), 0);
        assert_eq!(cap_to_mask(CAP_SYS_ADMIN), 1 << 21);
        assert_eq!(cap_to_index(40), 1);
        assert_eq!(cap_to_mask(40), 1 << 8);
        assert_eq!(cap_to_mask(31), 1 << 31);
    }

    #[test]
    fn structure_sizes_match_the_kernel() {
        assert_eq!(std::mem::size_of::<CapHdr>(), 8);
        assert_eq!(std::mem::size_of::<CapData>(), 12);
    }
}
