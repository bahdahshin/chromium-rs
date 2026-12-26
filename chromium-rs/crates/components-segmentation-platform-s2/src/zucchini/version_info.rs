// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/version_info.h`. The constants are the
//! versions of Zucchini that external tools read at compile time.

/// `kMajorVersion`. A change in the major version means that a patch cannot
/// be applied by a binary whose major version does not match.
pub const MAJOR_VERSION: u16 = 2;

/// `kMinorVersion`. A change in the minor version may make a patch unusable
/// at the element level.
pub const MINOR_VERSION: u16 = 0;

/// `kInvalidVersion`: the empty or error value of a version number.
pub const INVALID_VERSION: u16 = 0xffff;
