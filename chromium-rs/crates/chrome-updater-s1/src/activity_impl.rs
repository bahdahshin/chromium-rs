// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/activity_impl.h`.
//!
//! The C++ functions use the home directories and the active file of
//! `activity_impl_util_posix.h`. Here those come from the `util` argument, as
//! an [`ActivityUtilPosix`](crate::activity_impl_util_posix::ActivityUtilPosix).
//! The Posix implementation is in `activity_impl_posix.rs`. The Windows and
//! macOS versions are not ported.

pub use crate::activity_impl_posix::{clear_active_bit, get_active_bit};
