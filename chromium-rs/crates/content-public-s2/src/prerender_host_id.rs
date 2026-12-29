// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/prerender_host_id.h`: the ID of a prerender host.
//!
//! C++ uses `base::IdType<PrerenderHost, int64_t, -1, 1>`. The ID generator
//! of `base::IdType` is not ported, so this type only holds the value.

use std::fmt;

/// `content::PrerenderHostId`: a 64-bit ID, where -1 is the invalid value.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PrerenderHostId(i64);

impl PrerenderHostId {
    /// The invalid value, `-1`.
    pub const INVALID: i64 = -1;

    /// Wraps a raw value. Any value is accepted, as in
    /// `base::IdType::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: i64) -> Self {
        Self(value)
    }

    /// The raw value.
    pub const fn get_unsafe_value(self) -> i64 {
        self.0
    }

    /// Whether the value is not the invalid value.
    pub const fn is_valid(self) -> bool {
        self.0 != Self::INVALID
    }
}

impl Default for PrerenderHostId {
    /// The invalid value, as in `base::IdType`.
    fn default() -> Self {
        Self(Self::INVALID)
    }
}

impl fmt::Debug for PrerenderHostId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PrerenderHostId({})", self.0)
    }
}
