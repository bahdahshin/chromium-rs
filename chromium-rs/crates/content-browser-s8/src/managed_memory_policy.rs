// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The data of `cc/trees/managed_memory_policy.h` that the interfaces of this
//! slice take. The constructors and `PriorityCutoffToTileMemoryLimitPolicy()`
//! are in another slice and are not ported here.

use gpu_command_buffer_s3::gpu_memory_allocation::PriorityCutoff;

/// `cc::ManagedMemoryPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManagedMemoryPolicy {
    pub bytes_limit_when_visible: usize,
    pub priority_cutoff_when_visible: PriorityCutoff,
    pub num_resources_limit: usize,
}
