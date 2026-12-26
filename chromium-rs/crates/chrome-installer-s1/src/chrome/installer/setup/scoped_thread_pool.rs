// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/installer/setup/scoped_thread_pool.h` and `.cc`.
//!
//! The C++ code uses the global `base::ThreadPoolInstance`. There is no thread
//! pool in the Rust crates yet, so the instance is passed in as a
//! [`ThreadPoolInstance`]. The caller owns it.

/// The part of `base::ThreadPoolInstance` that `ScopedThreadPool` uses.
pub trait ThreadPoolInstance {
    /// `ThreadPoolInstance::CreateAndStartWithDefaultParams(name)`.
    fn create_and_start_with_default_params(&self, name: &str);

    /// `ThreadPoolInstance::Get()->Shutdown()`.
    fn shutdown(&self);
}

/// `ScopedThreadPool`: starts a thread pool when it is created and shuts it
/// down when it is dropped. It cannot be copied.
pub struct ScopedThreadPool<'a> {
    pool: &'a dyn ThreadPoolInstance,
}

impl<'a> ScopedThreadPool<'a> {
    /// `ScopedThreadPool::ScopedThreadPool()`: starts the pool as "chrome_setup".
    pub fn new(pool: &'a dyn ThreadPoolInstance) -> Self {
        pool.create_and_start_with_default_params("chrome_setup");
        Self { pool }
    }
}

impl Drop for ScopedThreadPool<'_> {
    /// `ScopedThreadPool::~ScopedThreadPool()`.
    fn drop(&mut self) {
        self.pool.shutdown();
    }
}
