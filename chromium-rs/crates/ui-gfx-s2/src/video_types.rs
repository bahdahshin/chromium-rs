// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/video_types.h`.

/// How a video buffer is protected.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProtectedVideoType {
    Clear = 0,
    SoftwareProtected = 1,
    HardwareProtected = 2,
}

/// The largest value of [`ProtectedVideoType`].
pub const PROTECTED_VIDEO_TYPE_MAX_VALUE: ProtectedVideoType =
    ProtectedVideoType::HardwareProtected;
