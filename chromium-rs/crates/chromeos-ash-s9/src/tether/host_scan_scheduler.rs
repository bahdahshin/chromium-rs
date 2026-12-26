// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/host_scan_scheduler.h`.

/// `HostScanScheduler`: an interface that starts scans when the device is
/// offline.
pub trait HostScanScheduler {
    fn attempt_scan_if_offline(&self);
}
