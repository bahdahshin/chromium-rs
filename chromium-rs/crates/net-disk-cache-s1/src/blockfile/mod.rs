// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of `net/disk_cache/blockfile/` in this slice.

pub mod addr;
pub mod bitmap;
pub mod disk_format;
pub mod disk_format_base;
pub mod errors;
pub mod experiments;
pub mod file;
pub mod file_block;
pub mod file_lock;
pub mod in_flight_io;
pub mod mapped_file;
pub mod stress_support;
