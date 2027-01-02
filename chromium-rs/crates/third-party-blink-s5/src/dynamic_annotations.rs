// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `platform/wtf/dynamic_annotations.h` and `.cc`.
//!
//! The C++ annotations are empty unless `DYNAMIC_ANNOTATIONS_ENABLED` is
//! defined, which is not the case in this port. The macro below therefore
//! expands to nothing, and its arguments are not evaluated, as in the C++.

/// `WTF_ANNOTATE_BENIGN_RACE`: tells a race detector not to report races on
/// the memory. It does nothing here.
#[macro_export]
macro_rules! wtf_annotate_benign_race {
    ($($arg:tt)*) => {};
}
