// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/database_maintenance.h`.

/// `DatabaseMaintenance`: runs the maintenance tasks of the database, such as
/// purging old data.
pub trait DatabaseMaintenance {
    /// Kicks off executing all maintenance tasks asynchronously.
    fn execute_maintenance_tasks(&self);
}
