// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the parts of `media/gpu/windows` in this slice. The Direct3D 11
//! calls are taken as traits, so the logic around them can be tested without a
//! device.

pub mod d3d11_video_device_format_support;
