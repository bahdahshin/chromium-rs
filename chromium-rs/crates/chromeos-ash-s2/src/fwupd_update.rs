// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/fwupd/fwupd_update.h` and `.cc`.

use std::path::PathBuf;

/// `FwupdUpdate`: the details of an update that fwupd reports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FwupdUpdate {
    pub version: String,
    pub description: String,
    pub priority: i32,
    /// The path of the update file. It can be any path, so it is not a `String`.
    pub filepath: PathBuf,
    pub checksum: String,
}

impl FwupdUpdate {
    /// `FwupdUpdate(version, description, priority, filepath, checksum)`.
    pub fn new(
        version: &str,
        description: &str,
        priority: i32,
        filepath: PathBuf,
        checksum: &str,
    ) -> Self {
        Self {
            version: version.to_string(),
            description: description.to_string(),
            priority,
            filepath,
            checksum: checksum.to_string(),
        }
    }
}

/// `FwupdUpdateList`.
pub type FwupdUpdateList = Vec<FwupdUpdate>;
