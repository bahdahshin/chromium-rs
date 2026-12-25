// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/vertical_scroll_direction.h`.

/// The vertical scroll direction of the root layer. `Null` means there is no
/// vertical scroll direction. See `services/viz/public/mojom/vertical_scroll_position.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VerticalScrollDirection {
    Null,
    Down,
    Up,
}
