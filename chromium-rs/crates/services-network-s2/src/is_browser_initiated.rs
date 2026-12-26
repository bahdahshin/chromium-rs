// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/is_browser_initiated.h`.

/// `network::IsBrowserInitiated`: a `bool` that is a distinct type, as
/// `base::StrongAlias` makes it. It does not convert to or from `bool`
/// implicitly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IsBrowserInitiated(bool);

impl IsBrowserInitiated {
    /// Wraps `value`, as the `StrongAlias` constructor does.
    pub const fn new(value: bool) -> Self {
        Self(value)
    }

    /// `value()`: the wrapped `bool`.
    pub const fn value(self) -> bool {
        self.0
    }
}
