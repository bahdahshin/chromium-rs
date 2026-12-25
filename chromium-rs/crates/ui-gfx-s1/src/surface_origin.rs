// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Where the origin of a surface is.

/// The origin of a surface's pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfaceOrigin {
    TopLeft,
    BottomLeft,
}
