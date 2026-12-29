// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/sequence_id.h`: the IDs of the scheduler's
//! sequences. The C++ uses `base::IdTypeU32`, a strongly typed 32-bit ID that
//! the tag type makes distinct. `chromium-base` has no such type, so
//! [`IdTypeU32`] is the part of it that this header needs.

use std::marker::PhantomData;

/// `base::IdTypeU32<Tag>`: a 32-bit ID with a tag, so that IDs of different
/// tags cannot be mixed.
pub struct IdTypeU32<Tag> {
    value: u32,
    tag: PhantomData<fn() -> Tag>,
}

impl<Tag> IdTypeU32<Tag> {
    /// `from_unsafe_value(value)`: the ID with this value.
    pub const fn from_unsafe_value(value: u32) -> Self {
        Self {
            value,
            tag: PhantomData,
        }
    }

    /// `GetUnsafeValue()`.
    pub const fn get_unsafe_value(self) -> u32 {
        self.value
    }
}

impl<Tag> Clone for IdTypeU32<Tag> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag> Copy for IdTypeU32<Tag> {}

impl<Tag> PartialEq for IdTypeU32<Tag> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<Tag> Eq for IdTypeU32<Tag> {}

impl<Tag> std::fmt::Debug for IdTypeU32<Tag> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("IdTypeU32").field(&self.value).finish()
    }
}

/// `gpu::SyncPointOrderData`: the tag of the sequences of the scheduler. The C++
/// class is only declared in the header.
pub enum SyncPointOrderData {}

/// `gpu::SequenceId`.
pub type SequenceId = IdTypeU32<SyncPointOrderData>;

/// `gpu::WaitSequenceTag`: the tag of the wait-only sequences. The C++ class is
/// only declared in the header.
pub enum WaitSequenceTag {}

/// `gpu::WaitSequenceId`: the ID of a wait-only sequence, which cannot be used
/// with the full sequence APIs.
pub type WaitSequenceId = IdTypeU32<WaitSequenceTag>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_keep_their_value() {
        let id = SequenceId::from_unsafe_value(7);
        assert_eq!(id.get_unsafe_value(), 7);
        assert_eq!(id, SequenceId::from_unsafe_value(7));
        assert_ne!(id, SequenceId::from_unsafe_value(8));
    }
}
