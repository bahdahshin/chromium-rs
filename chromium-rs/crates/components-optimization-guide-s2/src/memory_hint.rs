// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/memory_hint.h` and
//! `memory_hint.cc`.

use chromium_base::time::Time;
use chromium_proto::components::optimization_guide::proto::hints::Hint;

/// A representation of a hint to be used by in-memory caches.
#[derive(Clone, Debug, PartialEq)]
pub struct MemoryHint {
    /// Not available if the hint was sourced from the Optimization Hints
    /// component. Otherwise it is set.
    expiry_time: Option<Time>,
    /// `None` is the C++ null `unique_ptr`.
    hint: Option<Box<Hint>>,
}

impl MemoryHint {
    /// `MemoryHint(optional<Time>, unique_ptr<Hint>)`.
    pub fn new(expiry_time: Option<Time>, hint: Option<Box<Hint>>) -> Self {
        Self { expiry_time, hint }
    }

    /// `MemoryHint(Time, Hint&&)`: the hint is moved in and the expiry time is
    /// set.
    pub fn from_hint(expiry_time: Time, hint: Hint) -> Self {
        Self {
            expiry_time: Some(expiry_time),
            hint: Some(Box::new(hint)),
        }
    }

    /// `expiry_time()`.
    pub fn expiry_time(&self) -> Option<Time> {
        self.expiry_time
    }

    /// `hint()`: the hint. The caller must not keep the reference after the
    /// containing object is evicted from an in-memory cache.
    pub fn hint(&self) -> Option<&Hint> {
        self.hint.as_deref()
    }
}
