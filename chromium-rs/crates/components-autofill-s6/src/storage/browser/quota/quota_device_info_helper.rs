// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/quota/quota_device_info_helper.h` and `.cc`.
//!
//! The C++ asks `base::SysInfo` for the disk and the memory. Those are operating
//! system calls, so the caller supplies them as the two `os_` methods. The
//! methods that the quota code uses, `amount_of_total_disk_space` and
//! `amount_of_physical_memory`, are the C++ virtual methods, with the C++ logic
//! as their defaults. Tests override them.

use std::path::Path;

/// `QuotaDeviceInfoHelper`: the size of the disk and of the memory.
pub trait QuotaDeviceInfoHelper {
    /// `base::SysInfo::AmountOfTotalDiskSpace(path)`: the size of the volume that
    /// holds `path`, or `None` when it cannot be queried.
    fn os_amount_of_total_disk_space(&self, path: &Path) -> Option<i64>;

    /// `base::SysInfo::AmountOfTotalPhysicalMemory().InBytes()`.
    fn os_amount_of_total_physical_memory(&self) -> u64;

    /// `AmountOfTotalDiskSpace(path)`: the size of the volume that holds `path`,
    /// or -1 when it cannot be queried.
    fn amount_of_total_disk_space(&self, path: &Path) -> i64 {
        self.os_amount_of_total_disk_space(path).unwrap_or(-1)
    }

    /// `AmountOfPhysicalMemory()`: the size of the physical memory in bytes.
    fn amount_of_physical_memory(&self) -> u64 {
        self.os_amount_of_total_physical_memory()
    }
}
