// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/storage_type.h`.

/// Represents whether the nature of a local database in terms of data ownership.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StorageType {
    /// The nature of the data in storage is not attributed explicitly to an
    /// account. This is the default and the one used for sync-the-feature.
    #[default]
    Unspecified,
    /// Account storage: all data can be attributed to a server-side account,
    /// so it is removed from local storage when the user signs out.
    Account,
}
