// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/web_bundle/web_bundle_memory_quota_consumer.h`.

/// C++ `WebBundleMemoryQuotaConsumer`: checks the memory quota while subresource
/// Web Bundles are loaded. An implementation releases the quota it allocated
/// when it is dropped, as the C++ destructor does.
pub trait WebBundleMemoryQuotaConsumer {
    /// C++ `AllocateMemory`. Returns false when the quota does not allow
    /// `num_bytes` more.
    fn AllocateMemory(&mut self, num_bytes: u64) -> bool;
}
