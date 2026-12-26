// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/shared_dictionary/shared_dictionary_writer.h`.
//!
//! The C++ class is a `base::RefCounted` interface. The Rust trait does not
//! count references: the owner decides how the writer is shared.

/// C++ `SharedDictionaryWriter`, used to write a dictionary. After `Finish`
/// the dictionary is stored.
pub trait SharedDictionaryWriter {
    /// C++ `Append`: appends the bytes to the dictionary.
    fn Append(&mut self, data: &[u8]);

    /// C++ `Finish`: finishes writing the dictionary.
    fn Finish(&mut self);
}
