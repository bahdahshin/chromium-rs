// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/embedder/configuration.h`.

/// `mojo_legacy::core::Configuration`, the settings of the embedder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Configuration {
    /// Indicates whether this process should act as the sole broker process within
    /// its graph of interconnected Mojo-embedder processes. This setting is only
    /// relevant in multiprocess environments.
    pub is_broker_process: bool,
    /// If `true`, this process will always attempt to allocate shared memory
    /// directly rather than synchronously delegating to a broker process where
    /// applicable.
    /// This is useful to set in processes which are not acting as the broker but
    /// which are otherwise sufficiently privileged to allocate named shared memory
    /// objects.
    pub force_direct_shared_memory_allocation: bool,
    /// Maximum number of active memory mappings.
    pub max_mapping_table_size: usize,
    /// Maximum data size of messages sent over message pipes, in bytes.
    pub max_message_num_bytes: usize,
    /// Maximum size of a single shared memory segment, in bytes.
    pub max_shared_memory_num_bytes: usize,
    /// If true we will not advertise our capabilities to our peer.
    pub dont_advertise_capabilities: bool,
}

impl Default for Configuration {
    fn default() -> Self {
        Self {
            is_broker_process: false,
            force_direct_shared_memory_allocation: false,
            max_mapping_table_size: 1_000_000,
            max_message_num_bytes: 256 * 1024 * 1024,
            max_shared_memory_num_bytes: 1024 * 1024 * 1024,
            dont_advertise_capabilities: false,
        }
    }
}
