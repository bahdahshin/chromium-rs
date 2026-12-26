// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::SyncToken`, `gpu::SyncPointClientId` and `gpu::ReduceSyncTokens`.
//! From `gpu/command_buffer/common/sync_token.h` and `sync_token.cc`.

use std::cmp::Ordering;

use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;

/// `GL_SYNC_TOKEN_SIZE_CHROMIUM`, from gl2/gl2ext.h. The size of the C++
/// `SyncToken` must not exceed it.
pub const GL_SYNC_TOKEN_SIZE_CHROMIUM: usize = 24;

/// Stands in for `gpu::CommandBufferId`, which is `base::IdTypeU64<CommandBuffer>`
/// in C++. The zero value is the default, as in `IdType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandBufferId(u64);

impl CommandBufferId {
    /// `IdType::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: u64) -> Self {
        Self(value)
    }

    /// `IdType::GetUnsafeValue`.
    pub const fn get_unsafe_value(self) -> u64 {
        self.0
    }
}

/// The client of a command buffer: its namespace and its ID.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncPointClientId {
    pub namespace_id: CommandBufferNamespace,
    pub command_buffer_id: CommandBufferId,
}

impl SyncPointClientId {
    /// `SyncPointClientId::SyncPointClientId`.
    pub fn new(
        in_namespace_id: CommandBufferNamespace,
        in_command_buffer_id: CommandBufferId,
    ) -> Self {
        Self {
            namespace_id: in_namespace_id,
            command_buffer_id: in_command_buffer_id,
        }
    }
}

/// `SyncPointClientId::operator<`: compares the namespace, then the ID.
impl PartialOrd for SyncPointClientId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SyncPointClientId {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.namespace_id, self.command_buffer_id)
            .cmp(&(other.namespace_id, other.command_buffer_id))
    }
}

/// A token that is released when a command buffer reaches a count.
///
/// The field order is the C++ member order, because `operator<=>` compares the
/// members in that order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SyncToken {
    verified_flush: bool,
    namespace_id: CommandBufferNamespace,
    command_buffer_id: CommandBufferId,
    release_count: u64,
}

impl Default for SyncToken {
    /// `SyncToken::SyncToken()`.
    fn default() -> Self {
        Self {
            verified_flush: false,
            namespace_id: CommandBufferNamespace::INVALID,
            command_buffer_id: CommandBufferId::default(),
            release_count: 0,
        }
    }
}

impl SyncToken {
    /// `SyncToken::SyncToken(namespace_id, command_buffer_id, release_count)`.
    pub fn new(
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
        release_count: u64,
    ) -> Self {
        Self {
            verified_flush: false,
            namespace_id,
            command_buffer_id,
            release_count,
        }
    }

    /// `SyncToken::Set`. Keeps the verified-flush flag, as the C++ does.
    pub fn set(
        &mut self,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
        release_count: u64,
    ) {
        self.namespace_id = namespace_id;
        self.command_buffer_id = command_buffer_id;
        self.release_count = release_count;
    }

    /// `SyncToken::Clear`.
    pub fn clear(&mut self) {
        self.verified_flush = false;
        self.namespace_id = CommandBufferNamespace::INVALID;
        self.command_buffer_id = CommandBufferId::default();
        self.release_count = 0;
    }

    /// `SyncToken::SetVerifyFlush`.
    pub fn set_verify_flush(&mut self) {
        self.verified_flush = true;
    }

    /// `SyncToken::HasData`: the namespace is not invalid.
    pub fn has_data(&self) -> bool {
        self.namespace_id != CommandBufferNamespace::INVALID
    }

    /// `SyncToken::GetConstData`: a copy of the bytes that the C++ struct has on
    /// a 64-bit little-endian machine. The padding is zero.
    pub fn get_const_data(&self) -> [u8; GL_SYNC_TOKEN_SIZE_CHROMIUM] {
        let mut data = [0; GL_SYNC_TOKEN_SIZE_CHROMIUM];
        data[0] = self.verified_flush.into();
        // The C++ enum has the type `int8_t`.
        data[1] = self.namespace_id as i32 as u8;
        data[8..16].copy_from_slice(&self.command_buffer_id.0.to_le_bytes());
        data[16..].copy_from_slice(&self.release_count.to_le_bytes());
        data
    }

    /// Writes the bytes of a token, as C++ callers do through the pointer of
    /// `SyncToken::GetData`. Returns false, and changes nothing, if the flag or
    /// the namespace has a value that C++ does not define.
    pub fn set_data(&mut self, data: &[u8; GL_SYNC_TOKEN_SIZE_CHROMIUM]) -> bool {
        let namespace_id = CommandBufferNamespace::from_i32(i32::from(data[1] as i8));
        let (Some(namespace_id), 0 | 1) = (namespace_id, data[0]) else {
            return false;
        };
        let number = |at: usize| u64::from_le_bytes(std::array::from_fn(|i| data[at + i]));
        *self = Self {
            verified_flush: data[0] == 1,
            namespace_id,
            command_buffer_id: CommandBufferId(number(8)),
            release_count: number(16),
        };
        true
    }

    /// `SyncToken::verified_flush`.
    pub fn verified_flush(&self) -> bool {
        self.verified_flush
    }

    /// `SyncToken::namespace_id`.
    pub fn namespace_id(&self) -> CommandBufferNamespace {
        self.namespace_id
    }

    /// `SyncToken::command_buffer_id`.
    pub fn command_buffer_id(&self) -> CommandBufferId {
        self.command_buffer_id
    }

    /// `SyncToken::release_count`.
    pub fn release_count(&self) -> u64 {
        self.release_count
    }

    /// `SyncToken::GetClientId`.
    pub fn get_client_id(&self) -> SyncPointClientId {
        SyncPointClientId::new(self.namespace_id, self.command_buffer_id)
    }
}

impl SyncToken {
    /// `SyncToken::ToDebugString`, as a method. The text is the same as the
    /// `Display` text.
    pub fn to_debug_string(&self) -> String {
        self.to_string()
    }
}

impl std::fmt::Display for SyncToken {
    /// `SyncToken::ToDebugString`. The upper and lower 32 bits of the ID are
    /// printed separately, so the IDs that the GPU IPC code builds from channel
    /// and route IDs read well. The output is lossless for other IDs too.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let id = self.command_buffer_id.get_unsafe_value();
        let channel_or_high = (0xffff_ffff & id) as u32;
        let route_or_low = (id >> 32) as u32;
        write!(
            f,
            "{}:{}:{}:{}",
            self.namespace_id as i32, channel_or_high, route_or_low, self.release_count
        )
    }
}

/// `ReduceSyncTokens`: keeps one token for each namespace and command buffer,
/// the one with the highest release count. The order of first appearance is
/// kept.
pub fn reduce_sync_tokens(tokens: &[SyncToken]) -> Vec<SyncToken> {
    let mut reduced: Vec<SyncToken> = Vec::new();
    for next_token in tokens {
        let found = reduced.iter().position(|token| {
            next_token.namespace_id() == token.namespace_id()
                && next_token.command_buffer_id() == token.command_buffer_id()
        });
        match found {
            None => reduced.push(*next_token),
            Some(index) => {
                if let Some(existing) = reduced.get_mut(index) {
                    if existing.release_count() < next_token.release_count() {
                        *existing = *next_token;
                    }
                }
            }
        }
    }
    reduced
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(ns: CommandBufferNamespace, id: u64, count: u64) -> SyncToken {
        SyncToken::new(ns, CommandBufferId::from_unsafe_value(id), count)
    }

    #[test]
    fn default_has_no_data() {
        let t = SyncToken::default();
        assert!(!t.has_data());
        assert!(!t.verified_flush());
        assert_eq!(t.release_count(), 0);
        assert_eq!(t.namespace_id(), CommandBufferNamespace::INVALID);
    }

    #[test]
    fn set_keeps_verified_flush_and_clear_resets_it() {
        let mut t = token(CommandBufferNamespace::GPU_IO, 7, 3);
        t.set_verify_flush();
        t.set(
            CommandBufferNamespace::IN_PROCESS,
            CommandBufferId::from_unsafe_value(9),
            5,
        );
        assert!(t.verified_flush());
        assert_eq!(t.release_count(), 5);
        assert!(t.has_data());
        t.clear();
        assert!(!t.verified_flush());
        assert!(!t.has_data());
        assert_eq!(t.release_count(), 0);
    }

    #[test]
    fn client_id_and_ordering() {
        let a = SyncPointClientId::new(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(2),
        );
        let b = SyncPointClientId::new(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(3),
        );
        let c = SyncPointClientId::new(
            CommandBufferNamespace::IN_PROCESS,
            CommandBufferId::from_unsafe_value(1),
        );
        assert!(a < b);
        assert!(b < c);
        assert!(!(c < a));
        assert_eq!(
            token(CommandBufferNamespace::GPU_IO, 2, 9).get_client_id(),
            a
        );
    }

    #[test]
    fn debug_string_splits_id_words() {
        let id = (0x0000_0002u64 << 32) | 0x0000_0001;
        let t = token(CommandBufferNamespace::GPU_IO, id, 42);
        assert_eq!(t.to_string(), "0:1:2:42");
        let invalid = SyncToken::default();
        assert_eq!(invalid.to_string(), "-1:0:0:0");
    }

    #[test]
    fn reduce_keeps_highest_release_per_client() {
        let tokens = [
            token(CommandBufferNamespace::GPU_IO, 1, 5),
            token(CommandBufferNamespace::GPU_IO, 2, 1),
            token(CommandBufferNamespace::GPU_IO, 1, 9),
            token(CommandBufferNamespace::GPU_IO, 1, 4),
        ];
        let reduced = reduce_sync_tokens(&tokens);
        assert_eq!(reduced.len(), 2);
        assert_eq!(reduced[0].release_count(), 9);
        assert_eq!(reduced[0].command_buffer_id().get_unsafe_value(), 1);
        assert_eq!(reduced[1].command_buffer_id().get_unsafe_value(), 2);
    }

    #[test]
    fn reduce_of_nothing_is_empty() {
        assert!(reduce_sync_tokens(&[]).is_empty());
    }

    #[test]
    fn data_round_trip() {
        for namespace_id in CommandBufferNamespace::ALL {
            let id = CommandBufferId::from_unsafe_value(0x0102_0304_0506_0708);
            let mut token = SyncToken::new(*namespace_id, id, 9);
            token.set_verify_flush();
            let mut data = token.get_const_data();
            let mut copy = SyncToken::default();
            assert!(copy.set_data(&data));
            assert_eq!(copy, token);
            data[0] = 2;
            assert!(!copy.set_data(&data));
            data[0] = 0;
            data[1] = 100;
            assert!(!copy.set_data(&data));
            assert_eq!(copy, token);
        }
    }
}
