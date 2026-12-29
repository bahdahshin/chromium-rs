// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/indexed_db/instance/lock_request_data.h` and `.cc`.
//!
//! The C++ class derives from `base::SupportsUserData::Data`. That class is not
//! in this slice, so the data is a plain struct, and `key()` gives the address
//! that C++ uses as the key (`kKey`).

use std::ptr::addr_of;
use std::sync::atomic::AtomicU8;

use chromium_base::token::UnguessableToken;

/// The storage of the key. Its address is the key. It has interior mutability,
/// so that the compiler cannot merge it with another static.
static K_KEY: AtomicU8 = AtomicU8::new(0);

/// `LockRequestData`: the data of a lock request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockRequestData {
    pub client_token: UnguessableToken,
    pub scheduling_priority: i32,
}

impl LockRequestData {
    /// The key of this data type. `LockRequestData::kKey` in C++.
    pub fn key() -> *const () {
        addr_of!(K_KEY).cast()
    }

    /// `LockRequestData(client_token, scheduling_priority)`.
    pub fn new(client_token: UnguessableToken, scheduling_priority: i32) -> Self {
        Self {
            client_token,
            scheduling_priority,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;

    #[test]
    fn key_is_stable_and_fields_are_kept() {
        assert_eq!(LockRequestData::key(), LockRequestData::key());
        let random = TestRandom(std::cell::Cell::new(5));
        let token = UnguessableToken::create(&random);
        let data = LockRequestData::new(token, 7);
        assert_eq!(data.client_token, token);
        assert_eq!(data.scheduling_priority, 7);
    }
}
