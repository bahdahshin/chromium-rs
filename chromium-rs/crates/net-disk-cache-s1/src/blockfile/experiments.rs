// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/experiments.h`: the experiment groups
//! that the cache reports. Only add new groups at the end of the list, and
//! always increase the number.

/// `NO_EXPERIMENT`.
pub const NO_EXPERIMENT: i32 = 0;
/// `EXPERIMENT_OLD_FILE1`.
pub const EXPERIMENT_OLD_FILE1: i32 = 3;
/// `EXPERIMENT_OLD_FILE2`.
pub const EXPERIMENT_OLD_FILE2: i32 = 4;
/// `EXPERIMENT_DELETED_LIST_OUT`.
pub const EXPERIMENT_DELETED_LIST_OUT: i32 = 11;
/// `EXPERIMENT_DELETED_LIST_CONTROL`.
pub const EXPERIMENT_DELETED_LIST_CONTROL: i32 = 12;
/// `EXPERIMENT_DELETED_LIST_IN`.
pub const EXPERIMENT_DELETED_LIST_IN: i32 = 13;
/// `EXPERIMENT_DELETED_LIST_OUT2`.
pub const EXPERIMENT_DELETED_LIST_OUT2: i32 = 14;
// There is no EXPERIMENT_SIMPLE_YES since this enum is used in the standard
// backend only.
/// `EXPERIMENT_SIMPLE_CONTROL`.
pub const EXPERIMENT_SIMPLE_CONTROL: i32 = 15;
/// `EXPERIMENT_SHADER_CACHE_BACKEND_WIPED`.
pub const EXPERIMENT_SHADER_CACHE_BACKEND_WIPED: i32 = 16;
