// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/system_headers/linux_futex.h`.
//!
//! The C++ header includes `<linux/futex.h>` and defines each constant again
//! only when the system header does not have it. The values here are the
//! fallback values, which are the Linux values. They were compared with
//! `<linux/futex.h>` on the build machine (x86_64).

pub const FUTEX_WAIT: i32 = 0;
pub const FUTEX_WAKE: i32 = 1;
pub const FUTEX_FD: i32 = 2;
pub const FUTEX_REQUEUE: i32 = 3;
pub const FUTEX_CMP_REQUEUE: i32 = 4;
pub const FUTEX_WAKE_OP: i32 = 5;
pub const FUTEX_LOCK_PI: i32 = 6;
pub const FUTEX_UNLOCK_PI: i32 = 7;
pub const FUTEX_TRYLOCK_PI: i32 = 8;
pub const FUTEX_WAIT_BITSET: i32 = 9;
pub const FUTEX_WAKE_BITSET: i32 = 10;
pub const FUTEX_WAIT_REQUEUE_PI: i32 = 11;
pub const FUTEX_CMP_REQUEUE_PI: i32 = 12;
pub const FUTEX_LOCK_PI2: i32 = 13;
pub const FUTEX_PRIVATE_FLAG: i32 = 128;
pub const FUTEX_CLOCK_REALTIME: i32 = 256;

/// `FUTEX_CMD_MASK`: `~(FUTEX_PRIVATE_FLAG | FUTEX_CLOCK_REALTIME)`, an `int`
/// in C.
pub const FUTEX_CMD_MASK: i32 = !(FUTEX_PRIVATE_FLAG | FUTEX_CLOCK_REALTIME);

pub const FUTEX_CMP_REQUEUE_PI_PRIVATE: i32 = FUTEX_CMP_REQUEUE_PI | FUTEX_PRIVATE_FLAG;
pub const FUTEX_UNLOCK_PI_PRIVATE: i32 = FUTEX_UNLOCK_PI | FUTEX_PRIVATE_FLAG;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_constants() {
        assert_eq!(FUTEX_WAIT, 0);
        assert_eq!(FUTEX_LOCK_PI2, 13);
        assert_eq!(FUTEX_PRIVATE_FLAG, 128);
        assert_eq!(FUTEX_CLOCK_REALTIME, 256);
    }

    #[test]
    fn derived_constants() {
        assert_eq!(FUTEX_CMD_MASK, -385);
        assert_eq!(FUTEX_CMP_REQUEUE_PI_PRIVATE, 140);
        assert_eq!(FUTEX_UNLOCK_PI_PRIVATE, 135);
    }
}
