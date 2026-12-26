// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/prefetch_priority.h`.

/// `content::PrefetchPriority`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PrefetchPriority {
    Low = 0,
    Medium = 1,
    High = 2,
    Highest = 3,
}
