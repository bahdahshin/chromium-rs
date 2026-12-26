// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/errors.h`: error codes reported by self
//! tests or to UMA.

/// `ERR_NO_ERROR`.
pub const ERR_NO_ERROR: i32 = 0;
/// `ERR_INIT_FAILED`.
pub const ERR_INIT_FAILED: i32 = -1;
/// `ERR_INVALID_TAIL`.
pub const ERR_INVALID_TAIL: i32 = -2;
/// `ERR_INVALID_HEAD`.
pub const ERR_INVALID_HEAD: i32 = -3;
/// `ERR_INVALID_PREV`.
pub const ERR_INVALID_PREV: i32 = -4;
/// `ERR_INVALID_NEXT`.
pub const ERR_INVALID_NEXT: i32 = -5;
/// `ERR_INVALID_ENTRY`.
pub const ERR_INVALID_ENTRY: i32 = -6;
/// `ERR_INVALID_ADDRESS`.
pub const ERR_INVALID_ADDRESS: i32 = -7;
/// `ERR_INVALID_LINKS`.
pub const ERR_INVALID_LINKS: i32 = -8;
/// `ERR_NUM_ENTRIES_MISMATCH`.
pub const ERR_NUM_ENTRIES_MISMATCH: i32 = -9;
/// `ERR_READ_FAILURE`.
pub const ERR_READ_FAILURE: i32 = -10;
/// `ERR_PREVIOUS_CRASH`.
pub const ERR_PREVIOUS_CRASH: i32 = -11;
/// `ERR_STORAGE_ERROR`.
pub const ERR_STORAGE_ERROR: i32 = -12;
/// `ERR_INVALID_MASK`.
pub const ERR_INVALID_MASK: i32 = -13;
/// `ERR_CACHE_DOOMED`: not really an error condition.
pub const ERR_CACHE_DOOMED: i32 = -14;
/// `ERR_CACHE_CREATED`: not really an error condition.
pub const ERR_CACHE_CREATED: i32 = -15;
/// `ERR_PREVIOUS_CORRUPTION`.
pub const ERR_PREVIOUS_CORRUPTION: i32 = -16;
