// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/memory_dump_provider_proxy.{h,cc}`.
//!
//! Forwards memory dumps to a callback. The C++ class registers itself with the
//! process-wide `MemoryDumpManager`, which is not in the source tree as a
//! crate, so the registration is a trait that the caller supplies.
//! The trace types of `base::trace_event` are type parameters.

use std::rc::Rc;

/// The part of `base::trace_event::MemoryDumpManager` that this class uses.
pub trait MemoryDumpRegistry {
    /// Registers the provider with `provider_id` under `name`.
    fn register_dump_provider(&self, provider_id: usize, name: &str);

    /// Unregisters the provider with `provider_id`.
    fn unregister_dump_provider(&self, provider_id: usize);
}

/// The callback that receives each dump.
pub type MemoryDumpCb<A, P> = Box<dyn Fn(&A, &mut P)>;

/// Forwards each dump to `dump_cb`. See the module documentation.
pub struct MemoryDumpProviderProxy<A, P> {
    registry: Rc<dyn MemoryDumpRegistry>,
    provider_id: usize,
    dump_cb: MemoryDumpCb<A, P>,
}

impl<A, P> std::fmt::Debug for MemoryDumpProviderProxy<A, P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryDumpProviderProxy")
            .field("provider_id", &self.provider_id)
            .finish_non_exhaustive()
    }
}

impl<A, P> MemoryDumpProviderProxy<A, P> {
    /// Creates the proxy and registers it under `name`. `provider_id` identifies
    /// the proxy to `registry`: it must be unique among the registered providers.
    pub fn new(
        registry: Rc<dyn MemoryDumpRegistry>,
        provider_id: usize,
        name: &str,
        dump_cb: MemoryDumpCb<A, P>,
    ) -> Self {
        registry.register_dump_provider(provider_id, name);
        Self {
            registry,
            provider_id,
            dump_cb,
        }
    }

    /// Calls the dump callback. Always returns true.
    pub fn on_memory_dump(&self, args: &A, pmd: &mut P) -> bool {
        (self.dump_cb)(args, pmd);
        true
    }
}

impl<A, P> Drop for MemoryDumpProviderProxy<A, P> {
    fn drop(&mut self) {
        self.registry.unregister_dump_provider(self.provider_id);
    }
}
