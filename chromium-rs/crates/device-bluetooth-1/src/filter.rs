// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The discovery filter that the adapter merges and compares.
//!
//! `BluetoothDiscoveryFilter` is in `device/bluetooth/bluetooth_discovery_filter.{h,cc}`,
//! which is not part of this crate. The adapter only needs the five operations
//! below from it, so they are a trait that the platform supplies.

/// The operations the adapter needs from `BluetoothDiscoveryFilter`.
pub trait DiscoveryFilter: Clone {
    /// `BluetoothDiscoveryFilter()`: no restriction on the scan.
    fn new_default() -> Self;

    /// `BluetoothDiscoveryFilter(BLUETOOTH_TRANSPORT_DUAL)`.
    fn new_dual_transport() -> Self;

    /// `IsDefault()`.
    fn is_default(&self) -> bool;

    /// `Equals(other)`.
    fn equals(&self, other: &Self) -> bool;

    /// `CopyFrom(other)`: makes `self` a copy of `other`.
    fn copy_from(&mut self, other: &Self);

    /// `BluetoothDiscoveryFilter::Merge(a, b)`. `b` is absent for a session that
    /// was started without a filter.
    fn merge(a: &Self, b: Option<&Self>) -> Self;
}
