// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/child_process_id.h`.

use crate::content_constants::INVALID_CHILD_PROCESS_UNIQUE_ID;
use crate::id_type::IdType;

/// `content::ChildProcessIdTag`: the tag that tells child process IDs apart.
pub enum ChildProcessIdTag {}

/// `content::ChildProcessId`: a 32-bit ID, invalid as `kInvalidChildProcessUniqueId`.
pub type ChildProcessId = IdType<ChildProcessIdTag, INVALID_CHILD_PROCESS_UNIQUE_ID>;
