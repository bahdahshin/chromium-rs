// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/shared_dictionary/shared_dictionary.h`.

use std::rc::Rc;

use net_base_s2::hash_value::SHA256HashValue;
use net_base_s4::io_buffer::IOBuffer;

/// `net::SharedDictionary`: the binary of a shared dictionary, which is read
/// through this interface. The C++ class is reference counted, so it is used
/// as `Rc<dyn SharedDictionary>`.
pub trait SharedDictionary {
    /// `ReadAll`: reads the whole binary of the dictionary. Returns `ERR_FAILED`
    /// if an error has occurred. Returns `OK` if the binary is already in
    /// memory. Otherwise returns `ERR_IO_PENDING`, and `callback` is called
    /// later with `OK` or `ERR_FAILED`.
    fn read_all(&self, callback: Box<dyn FnOnce(i32)>) -> i32;

    /// `data`: the buffer that holds the binary of the dictionary. `ReadAll`
    /// must have succeeded before this is called.
    fn data(&self) -> Option<Rc<dyn IOBuffer>>;

    /// `size`: the binary size of the dictionary. It can be called before
    /// `ReadAll`.
    fn size(&self) -> usize;

    /// `hash`: the hash of the binary of the dictionary. It can be called
    /// before `ReadAll`.
    fn hash(&self) -> &SHA256HashValue;

    /// `id`: the server-provided id of the dictionary. When it is not empty, it
    /// is serialized as an RFC 8941 string and sent in `Dictionary-ID`.
    fn id(&self) -> &str;
}
