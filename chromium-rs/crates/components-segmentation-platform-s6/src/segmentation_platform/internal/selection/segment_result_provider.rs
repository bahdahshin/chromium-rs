// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The enum `SegmentResultProvider::ResultState` of
//! `components/segmentation_platform/internal/selection/segment_result_provider.h`.
//!
//! Only the enum is ported here, because `stats` needs it. The rest of the
//! header (`SegmentResultProvider` and `SegmentResult`) is not ported.

/// `SegmentResultProvider::ResultState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultState {
    Unknown = 0,
    ServerModelDatabaseScoreUsed = 1,
    ServerModelSegmentInfoNotAvailable = 2,
    ServerModelSignalsNotCollected = 3,
    ServerModelDatabaseScoreNotReady = 4,
    DefaultModelDatabaseScoreUsed = 5,
    DefaultModelSegmentInfoNotAvailable = 6,
    DefaultModelSignalsNotCollected = 7,
    DefaultModelDatabaseScoreNotReady = 8,
    DefaultModelExecutionFailed = 9,
    DefaultModelExecutionScoreUsed = 10,
    ServerModelExecutionFailed = 11,
    ServerModelExecutionScoreUsed = 12,
}
