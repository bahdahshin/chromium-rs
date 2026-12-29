// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/temp_scoped_dir_cleaner.h`.
//!
//! The C++ class has no members and no methods. It is a base class whose only
//! code is its protected virtual destructor. That destructor is the `Drop` of
//! a value that implements this trait, which Rust gives by itself.

/// `TempScopedDirCleaner`. A marker for values that clean up a temporary
/// directory when they are dropped.
pub trait TempScopedDirCleaner {}
