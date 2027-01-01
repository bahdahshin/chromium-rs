// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `platform/instrumentation/memory_coordinator/memory_consumer_registration.h`
//! and `.cc`.
//!
//! The C++ class wraps `base::AsyncMemoryConsumerRegistration`, which is not
//! in any crate. The registration is therefore a type parameter: the caller
//! creates it and passes it to `new`, and `dispose` drops it.

/// `MemoryConsumerRegistration`. The registration must be disposed before
/// the value is dropped.
pub struct MemoryConsumerRegistration<R> {
    registration: Option<R>,
}

impl<R> MemoryConsumerRegistration<R> {
    /// Takes the registration that the caller created for the consumer.
    pub fn new(registration: R) -> Self {
        Self {
            registration: Some(registration),
        }
    }

    /// Cancels the registration. This must be invoked manually whenever the
    /// registration is no longer needed.
    pub fn dispose(&mut self) {
        self.registration = None;
    }
}

impl<R> Drop for MemoryConsumerRegistration<R> {
    /// # Panics
    ///
    /// Panics if `dispose` was not called, as the C++ CHECK does.
    fn drop(&mut self) {
        assert!(
            self.registration.is_none(),
            "MemoryConsumerRegistration dropped without dispose()"
        );
    }
}
