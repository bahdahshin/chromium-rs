// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/shared_dictionary/shared_dictionary_in_memory.{h,cc}`.

use std::cell::Cell;
use std::rc::Rc;

use net_base_s2::hash_value::SHA256HashValue;
use net_base_s2::net_error_list::OK;
use net_base_s4::io_buffer::IOBuffer;
use net_device_bound_sessions_s1::shared_dictionary::SharedDictionary;

/// `network::SharedDictionaryInMemory`: a shared dictionary whose binary is
/// already in memory, so that `read_all` returns `OK` at once.
pub struct SharedDictionaryInMemory {
    data: Rc<dyn IOBuffer>,
    size: usize,
    sha256: SHA256HashValue,
    id: String,
    /// `read_all_called_`, which only the debug build checks.
    read_all_called: Cell<bool>,
}

impl SharedDictionaryInMemory {
    /// Creates the dictionary. `data` holds the binary, `size` is its length,
    /// `sha256` is its hash and `id` is the server-provided id.
    pub fn new(data: Rc<dyn IOBuffer>, size: usize, sha256: &SHA256HashValue, id: &str) -> Self {
        Self {
            data,
            size,
            sha256: *sha256,
            id: id.to_owned(),
            read_all_called: Cell::new(false),
        }
    }
}

impl SharedDictionary for SharedDictionaryInMemory {
    /// `ReadAll`: the binary is in memory, so this returns `OK`. `callback` is
    /// never called, as in the C++.
    fn read_all(&self, _callback: Box<dyn FnOnce(i32)>) -> i32 {
        self.read_all_called.set(true);
        OK
    }

    /// `data`: the binary. `ReadAll` must have been called before, as the C++
    /// DCHECKs.
    fn data(&self) -> Option<Rc<dyn IOBuffer>> {
        debug_assert!(self.read_all_called.get());
        Some(self.data.clone())
    }

    fn size(&self) -> usize {
        self.size
    }

    fn hash(&self) -> &SHA256HashValue {
        &self.sha256
    }

    fn id(&self) -> &str {
        &self.id
    }
}
