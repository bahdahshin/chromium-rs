// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/sync_stop_metadata_fate.h`.

/// What happens to the sync metadata when sync stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SyncStopMetadataFate {
    KeepMetadata,
    ClearMetadata,
}
