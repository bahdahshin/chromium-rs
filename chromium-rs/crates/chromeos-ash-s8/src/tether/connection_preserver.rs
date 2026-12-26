// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/connection_preserver.h`.

/// Keeps one BLE connection after its immediate use, in the hope that it is useful
/// later. That avoids a second expensive setup of the connection. It is used only
/// after a host scan, before a host connection attempt.
pub trait ConnectionPreserver {
    /// Called after each successful host scan result, to ask that the connection
    /// with that device is kept.
    fn handle_successful_tether_availability_response(&self, device_id: &str);
}
