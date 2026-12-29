// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/video_capture/public/cpp/features.{h,cc}`.
//!
//! The only feature, `kWinCameraMonitoringInVideoCaptureService`, is declared
//! and defined only for Windows. The Linux and ChromeOS build has no feature
//! here, so this module is empty.
