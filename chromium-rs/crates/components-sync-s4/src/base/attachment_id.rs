// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/attachment_id.h`.

/// Server-generated opaque identifier for a committed Sync blob attachment.
/// The C++ `base::StrongAlias<AttachmentIdTag, std::string>`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AttachmentId(String);

impl AttachmentId {
    /// Wraps `value`.
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// `StrongAlias::value()`.
    pub fn value(&self) -> &str {
        &self.0
    }

    /// Takes the wrapped string out.
    pub fn into_inner(self) -> String {
        self.0
    }
}
