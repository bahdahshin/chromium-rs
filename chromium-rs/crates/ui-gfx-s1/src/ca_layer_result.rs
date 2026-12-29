// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Why a CoreAnimation layer could not be used. The values that are commented
//! out in the C++ are left out here too.

/// The result of trying to use CoreAnimation delegated compositing.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CALayerResult {
    Success = 0,
    FailedUnknown = 1,
    FailedTextureNotCandidate = 5,
    FailedTileNotCandidate = 7,
    FailedQuadBlendMode = 8,
    FailedQuadClipping = 10,
    FailedDebugBoarder = 11,
    FailedPictureContent = 12,
    FailedSurfaceContent = 14,
    FailedDifferentClipSettings = 16,
    FailedRenderPassBackdropFilters = 19,
    FailedRenderPassPassMask = 20,
    FailedRenderPassFilterOperation = 21,
    FailedRenderPassSortingContextId = 22,
    FailedTooManyRenderPassDrawQuads = 23,
    FailedQuadRoundedCornerNotUniform = 26,
    FailedTooManyQuads = 27,
    FailedCopyRequests = 31,
    FailedOverlayDisabled = 32,
    FailedVideoCaptureEnabled = 33,
    /// For gpu_bench_marking only.
    UnknownDidNotSwap = 34,
    /// For gpu_bench_marking only.
    UnknownNoWidget = 35,
}

/// The largest value of `CALayerResult`.
pub const MAX_VALUE: CALayerResult = CALayerResult::UnknownNoWidget;
