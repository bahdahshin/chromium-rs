// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of gpu/command_buffer/service/ref_counted_lock.h and .cc.
//!
//! `RefCountedLock` is shared with `Arc`. `GetDrDcLockPtr` returns the mutex
//! itself. `RefCountedLockHelperDrDc` holds an optional lock, and locks it only
//! when there is one.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chromium_base::feature::FeatureList;
use gpu_config_s1::gpu_finch_features;

/// `gpu::RefCountedLock`: a reference-counted `base::Lock`.
///
/// The C++ class has virtual methods, so other code can subclass it. The Rust
/// version is a plain struct, because no other crate overrides them.
#[derive(Debug, Default)]
pub struct RefCountedLock {
    lock: Mutex<()>,
}

impl RefCountedLock {
    /// `RefCountedLock::RefCountedLock()`.
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// `RefCountedLock::GetDrDcLockPtr()`.
    pub fn get_dr_dc_lock_ptr(&self) -> &Mutex<()> {
        &self.lock
    }

    /// `RefCountedLock::AssertAcquired()`.
    ///
    /// `std::sync::Mutex` does not say which thread holds it. The check is
    /// done with `try_lock`: it fails while any thread holds the lock, the
    /// calling thread included. It is checked only in debug builds, as the
    /// C++ check is a DCHECK. In a release build the call does nothing.
    pub fn assert_acquired(&self) {
        debug_assert!(
            self.lock.try_lock().is_err(),
            "RefCountedLock::AssertAcquired: the lock is not held"
        );
    }
}

/// `gpu::RefCountedLockHelperDrDc`.
#[derive(Debug, Default)]
pub struct RefCountedLockHelperDrDc {
    lock: Option<Arc<RefCountedLock>>,
}

impl RefCountedLockHelperDrDc {
    /// `RefCountedLockHelperDrDc(scoped_refptr<RefCountedLock> lock)`.
    ///
    /// The C++ DCHECKs that `lock` is present exactly when
    /// `features::NeedThreadSafeAndroidMedia()` is enabled. That check is
    /// done here in debug builds.
    pub fn new(lock: Option<Arc<RefCountedLock>>, features: &FeatureList) -> Self {
        debug_assert_eq!(
            gpu_finch_features::need_thread_safe_android_media(features),
            lock.is_some()
        );
        Self { lock }
    }

    /// `GetDrDcLockPtr()`: the mutex, or `None` when there is no lock.
    pub fn get_dr_dc_lock_ptr(&self) -> Option<&Mutex<()>> {
        self.lock.as_deref().map(RefCountedLock::get_dr_dc_lock_ptr)
    }

    /// `GetDrDcLock()`: the shared lock, or `None` when there is none.
    pub fn get_dr_dc_lock(&self) -> Option<&Arc<RefCountedLock>> {
        self.lock.as_ref()
    }

    /// `AssertAcquiredDrDcLock()`: does nothing when there is no lock.
    pub fn assert_acquired_dr_dc_lock(&self) {
        if let Some(lock) = &self.lock {
            lock.assert_acquired();
        }
    }

    /// `GetScopedDrDcLock()`: a guard for the lock, or `None` when there is no
    /// lock (`base::AutoLockMaybe(nullptr)` does not lock).
    pub fn get_scoped_dr_dc_lock(&self) -> Option<MutexGuard<'_, ()>> {
        self.get_dr_dc_lock_ptr()
            .map(|m| m.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
