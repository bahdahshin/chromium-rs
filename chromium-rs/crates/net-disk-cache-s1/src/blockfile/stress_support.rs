// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/stress_support.h`.
//!
//! The C++ macros are only checks in a stress build, which is off here
//! (`NET_BUILD_STRESS_CACHE` and `STRESS_CACHE_EXTENDED_VALIDATION` are not
//! defined). In the normal build they do nothing. These macros do the same, and
//! they do not evaluate their arguments.

/// `STRESS_NOTREACHED()`. In a normal build this does nothing.
#[macro_export]
macro_rules! stress_notreached {
    () => {};
}

/// `STRESS_DCHECK(a)`. In a normal build this does nothing, and `$cond` is not
/// evaluated.
#[macro_export]
macro_rules! stress_dcheck {
    ($cond:expr $(,)?) => {};
}
