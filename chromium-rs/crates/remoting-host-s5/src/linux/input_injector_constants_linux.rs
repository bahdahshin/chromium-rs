// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/input_injector_constants_linux.h`.

/// `remoting::ScrollDirection`: the direction of a mouse scroll. The values are
/// the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollDirection {
    Down = -1,
    Up = 1,
    None = 0,
}
