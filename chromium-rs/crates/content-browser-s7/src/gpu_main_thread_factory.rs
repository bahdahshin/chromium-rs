// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/gpu/gpu_main_thread_factory.{h,cc}`.
//!
//! The C++ keeps one factory function pointer in a global. The function's
//! argument and result types are those of the caller's thread type, so the
//! Rust port keeps the registered pointer in a [`GpuMainThreadFactory`] value
//! that the embedder owns. Its default is "no factory", as the C++ null
//! pointer is.

use std::sync::Mutex;

use gpu_config_s1::gpu_preferences::GpuPreferences;

/// `GpuMainThreadFactoryFunction`: creates the GPU main thread from the
/// in-process child thread parameters and the GPU preferences. `P` and `R`
/// are the parameter type and the thread type of the embedder.
pub type GpuMainThreadFactoryFunction<P, R> = fn(&P, &GpuPreferences) -> R;

/// The slot of `g_gpu_main_thread_factory`.
#[derive(Debug)]
pub struct GpuMainThreadFactory<P, R> {
    create: Mutex<Option<GpuMainThreadFactoryFunction<P, R>>>,
}

impl<P, R> Default for GpuMainThreadFactory<P, R> {
    fn default() -> Self {
        Self {
            create: Mutex::new(None),
        }
    }
}

impl<P, R> GpuMainThreadFactory<P, R> {
    /// `RegisterGpuMainThreadFactory`. Passing `None` clears the factory.
    pub fn register(&self, create: Option<GpuMainThreadFactoryFunction<P, R>>) {
        *self
            .create
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = create;
    }

    /// `GetGpuMainThreadFactory`.
    pub fn get(&self) -> Option<GpuMainThreadFactoryFunction<P, R>> {
        *self
            .create
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(_params: &u32, _prefs: &GpuPreferences) -> u32 {
        7
    }

    #[test]
    fn starts_empty_and_returns_what_was_registered() {
        let factory: GpuMainThreadFactory<u32, u32> = GpuMainThreadFactory::default();
        assert!(factory.get().is_none());
        factory.register(Some(make));
        let registered = factory.get().expect("a registered factory");
        assert_eq!(registered(&1, &GpuPreferences::default()), 7);
        factory.register(None);
        assert!(factory.get().is_none());
    }
}
