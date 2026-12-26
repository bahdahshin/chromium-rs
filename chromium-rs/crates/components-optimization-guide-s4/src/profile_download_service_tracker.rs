// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/profile_download_service_tracker.h`.

/// `download::BackgroundDownloadService`, which is not ported here.
pub trait BackgroundDownloadService {}

/// `optimization_guide::ProfileDownloadServiceTracker`.
pub trait ProfileDownloadServiceTracker {
    /// `GetBackgroundDownloadService`. Returns `None` when no valid profile
    /// exists, as the C++ returns null.
    fn get_background_download_service(&self) -> Option<&dyn BackgroundDownloadService>;
}
