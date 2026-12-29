// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/nigori_storage.h`.

use chromium_proto::components::sync::protocol::nigori_local_data::NigoriLocalData;

/// Stores and loads the Nigori data on the disk.
pub trait NigoriStorage {
    /// Atomically persists `data`.
    fn store_data(&mut self, data: &NigoriLocalData);

    /// Returns the previously stored data. `None` if an error occurred or no
    /// data was stored.
    fn restore_data(&mut self) -> Option<NigoriLocalData>;

    /// Removes all the previously stored data.
    fn clear_data(&mut self);
}
