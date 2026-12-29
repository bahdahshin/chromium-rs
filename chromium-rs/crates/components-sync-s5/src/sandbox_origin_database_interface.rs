// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `storage/browser/file_system/sandbox_origin_database_interface.h` and `.cc`.

use std::path::PathBuf;

/// `SandboxOriginDatabaseInterface::OriginRecord`: an origin and its directory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OriginRecord {
    pub origin: String,
    /// `base::FilePath`.
    pub path: PathBuf,
}

impl OriginRecord {
    /// `OriginRecord(origin, path)`.
    pub fn new(origin: &str, path: PathBuf) -> Self {
        Self {
            origin: origin.to_owned(),
            path,
        }
    }
}

/// `SandboxOriginDatabaseInterface`: maps origins to their directories in the
/// sandboxed file system.
pub trait SandboxOriginDatabaseInterface {
    /// Returns true if the origin's path is in this database.
    fn has_origin_path(&mut self, origin: &str) -> bool;

    /// Produces a unique path and adds it to the database, if the origin is not
    /// already present. The path is written to `directory`.
    fn get_path_for_origin(&mut self, origin: &str, directory: &mut PathBuf) -> bool;

    /// Removes the origin's path from the database. Returns true if the origin
    /// was removed or was not found. The actual directory is not removed.
    fn remove_path_for_origin(&mut self, origin: &str) -> bool;

    /// Lists all origins in this database into `origins`.
    fn list_all_origins(&mut self, origins: &mut Vec<OriginRecord>) -> bool;

    /// Releases all database resources in use, to save memory.
    fn drop_database(&mut self);

    /// Rewrites the database, to remove traces of deleted data from the disk.
    fn rewrite_database(&mut self);
}
