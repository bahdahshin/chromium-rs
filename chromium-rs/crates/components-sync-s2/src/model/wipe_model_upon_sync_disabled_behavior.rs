// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/wipe_model_upon_sync_disabled_behavior.h`.

/// `WipeModelUponSyncDisabledBehavior`: whether and when the sync code that
/// deals with a local model wipes all the data in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WipeModelUponSyncDisabledBehavior {
    /// The local data is never deleted. The lifetime of the local data is fully
    /// decoupled from the sync metadata.
    Never,
    /// The local data is deleted every time sync is permanently disabled (useful
    /// for account storage). The lifetime of the local data is then coupled with
    /// the sync metadata.
    Always,
}
