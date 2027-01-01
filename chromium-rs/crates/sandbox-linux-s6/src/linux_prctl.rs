// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/system_headers/linux_prctl.h`.
//!
//! The C++ header defines each name only when the system headers do not. The
//! values are those of the header. The names that are only for one CPU
//! architecture are compiled for that architecture, as the C++ header does.

/// `PR_SET_PDEATHSIG`.
pub const PR_SET_PDEATHSIG: i32 = 1;
/// `PR_SET_TIMERSLACK`.
pub const PR_SET_TIMERSLACK: i32 = 29;
/// `PR_SET_VMA`: the value that the Android and mainline kernels use.
pub const PR_SET_VMA: i32 = 0x5356_4d41;
/// `PR_SET_VMA_ANON_NAME`.
pub const PR_SET_VMA_ANON_NAME: u64 = 0;
/// `PR_SET_PTRACER`.
pub const PR_SET_PTRACER: i32 = 0x5961_6d61;
/// `PR_SET_PTRACER_ANY`: `(unsigned long)-1`.
pub const PR_SET_PTRACER_ANY: u64 = u64::MAX;
/// `PR_CAPBSET_READ`.
pub const PR_CAPBSET_READ: i32 = 23;
/// `PR_SVE_GET_VL`.
pub const PR_SVE_GET_VL: i32 = 51;

/// `PR_SME_GET_VL`. The C++ header defines it for ARM64 only.
#[cfg(target_arch = "aarch64")]
pub const PR_SME_GET_VL: i32 = 64;

/// `ARCH_GET_UNTAG_MASK`. The C++ header defines it for x86-64 only.
#[cfg(target_arch = "x86_64")]
pub const ARCH_GET_UNTAG_MASK: i32 = 0x4001;

/// `ARCH_ENABLE_TAGGED_ADDR`. The C++ header defines it for x86-64 only.
#[cfg(target_arch = "x86_64")]
pub const ARCH_ENABLE_TAGGED_ADDR: i32 = 0x4002;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prctl_values() {
        assert_eq!(PR_SET_PDEATHSIG, 1);
        assert_eq!(PR_SET_TIMERSLACK, 29);
        assert_eq!(PR_SET_VMA, 0x5356_4d41);
        assert_eq!(PR_SET_VMA_ANON_NAME, 0);
        assert_eq!(PR_SET_PTRACER, 0x5961_6d61);
        assert_eq!(PR_SET_PTRACER_ANY, u64::MAX);
        assert_eq!(PR_CAPBSET_READ, 23);
        assert_eq!(PR_SVE_GET_VL, 51);
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn x86_64_arch_values() {
        assert_eq!(ARCH_GET_UNTAG_MASK, 0x4001);
        assert_eq!(ARCH_ENABLE_TAGGED_ADDR, 0x4002);
    }
}
