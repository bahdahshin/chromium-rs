// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/history_context.h`.

/// `history::ContextID`: a value derived from the address of a `Context`. It
/// is used in comparison only, and is never dereferenced.
pub type ContextID = usize;

/// `history::Context`: scopes the lifetime of navigation entry references.
/// Each instance has its own address, so its `ContextID` is unique while it
/// lives. The C++ constructors are protected, so that only subclasses build
/// one; here the embedder embeds a `Context` in its own type.
#[derive(Debug, Default)]
pub struct Context {
    // A field keeps the value non-zero-sized, so that instances have distinct
    // addresses, as a C++ empty struct does.
    _size: u8,
}

impl Context {
    /// `Context::GetContextID()`.
    pub fn get_context_id(&self) -> ContextID {
        // The address is only compared, never dereferenced.
        std::ptr::from_ref(self) as ContextID
    }
}
