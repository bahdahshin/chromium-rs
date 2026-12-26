// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/hermes/constants.h` and `.cc`.
//!
//! The C++ timeouts are mutable globals, which tests may change. Here they are
//! per thread, so tests on different threads do not see each other's values.

use std::cell::Cell;

/// The default of [`network_operation_timeout_ms`]: 6 minutes.
pub const DEFAULT_NETWORK_OPERATION_TIMEOUT_MS: i32 = 6 * 60 * 1000;

/// The default of [`operation_timeout_ms`]: 2 minutes.
pub const DEFAULT_OPERATION_TIMEOUT_MS: i32 = 2 * 60 * 1000;

thread_local! {
    static NETWORK_OPERATION_TIMEOUT_MS: Cell<i32> =
        const { Cell::new(DEFAULT_NETWORK_OPERATION_TIMEOUT_MS) };
    static OPERATION_TIMEOUT_MS: Cell<i32> = const { Cell::new(DEFAULT_OPERATION_TIMEOUT_MS) };
}

/// `kHermesNetworkOperationTimeoutMs`: the timeout, in ms, of D-Bus calls to
/// Hermes for operations that need network calls. It is longer than the default
/// D-Bus timeout, because those operations can be very slow.
pub fn network_operation_timeout_ms() -> i32 {
    NETWORK_OPERATION_TIMEOUT_MS.with(Cell::get)
}

/// Sets `kHermesNetworkOperationTimeoutMs` for the current thread.
pub fn set_network_operation_timeout_ms(timeout_ms: i32) {
    NETWORK_OPERATION_TIMEOUT_MS.with(|cell| cell.set(timeout_ms));
}

/// `kHermesOperationTimeoutMs`: the timeout, in ms, of D-Bus calls to Hermes for
/// operations that do not need network calls.
pub fn operation_timeout_ms() -> i32 {
    OPERATION_TIMEOUT_MS.with(Cell::get)
}

/// Sets `kHermesOperationTimeoutMs` for the current thread.
pub fn set_operation_timeout_ms(timeout_ms: i32) {
    OPERATION_TIMEOUT_MS.with(|cell| cell.set(timeout_ms));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_values() {
        assert_eq!(DEFAULT_NETWORK_OPERATION_TIMEOUT_MS, 360_000);
        assert_eq!(DEFAULT_OPERATION_TIMEOUT_MS, 120_000);
        assert_eq!(network_operation_timeout_ms(), 360_000);
        assert_eq!(operation_timeout_ms(), 120_000);
    }

    #[test]
    fn timeouts_can_be_changed_per_thread() {
        set_operation_timeout_ms(5);
        assert_eq!(operation_timeout_ms(), 5);
        let other = std::thread::spawn(operation_timeout_ms).join().unwrap_or(0);
        assert_eq!(other, DEFAULT_OPERATION_TIMEOUT_MS);
        set_operation_timeout_ms(DEFAULT_OPERATION_TIMEOUT_MS);
    }
}
