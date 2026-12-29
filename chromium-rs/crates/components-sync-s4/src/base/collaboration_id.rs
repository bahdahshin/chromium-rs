// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/collaboration_id.h`.

/// A unique identifier for a collaboration, used for shared data types.
/// The C++ `base::StrongAlias<CollaborationIdTag, std::string>`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CollaborationId(String);

impl CollaborationId {
    /// Wraps `value`.
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// `StrongAlias::value()`.
    pub fn value(&self) -> &str {
        &self.0
    }

    /// The bytes that the string has allocated, for estimates of memory use.
    pub fn text_capacity(&self) -> usize {
        self.0.capacity()
    }

    /// Takes the wrapped string out.
    pub fn into_inner(self) -> String {
        self.0
    }
}
