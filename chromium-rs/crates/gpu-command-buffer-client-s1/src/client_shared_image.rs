// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::ClientSharedImage` and its helper types.
//! From `gpu/command_buffer/client/client_shared_image.h` and `.cc`.
//!
//! Only `SharedImageExportResult` is ported so far. The rest of
//! `ClientSharedImage` needs the SharedImageInterface, GLES2, raster and WebGPU
//! traits, which are not written yet.

use crate::sync_token::SyncToken;

/// `gpu::SharedImageExportResult`: the sync tokens of an export. One token
/// is for the write, and any number are for reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharedImageExportResult {
    write_sync_token: SyncToken,
    read_sync_tokens: Vec<SyncToken>,
}

impl SharedImageExportResult {
    /// The private constructor of the C++ class.
    pub(crate) fn new(write_sync_token: SyncToken, read_sync_tokens: Vec<SyncToken>) -> Self {
        Self {
            write_sync_token,
            read_sync_tokens,
        }
    }

    /// `SharedImageExportResult::CreateEmptyResult`.
    pub fn create_empty_result() -> Self {
        Self::default()
    }

    /// `SharedImageExportResult::CreateForTesting(read_sync_token)`: one read
    /// token, if it has data.
    pub fn create_for_testing_read(read_sync_token: &SyncToken) -> Self {
        let reads = if read_sync_token.has_data() {
            vec![*read_sync_token]
        } else {
            Vec::new()
        };
        Self::new(SyncToken::default(), reads)
    }

    /// `SharedImageExportResult::CreateForTesting(write, reads)`.
    pub fn create_for_testing(
        write_sync_token: &SyncToken,
        read_sync_tokens: Vec<SyncToken>,
    ) -> Self {
        Self::new(*write_sync_token, read_sync_tokens)
    }

    /// `SharedImageExportResult::IsEqualForTesting(sync_token)`. An empty token
    /// is equal to a result without data. Otherwise the result must have only
    /// one read token, which is the same.
    pub fn is_equal_for_testing_token(&self, sync_token: &SyncToken) -> bool {
        if !sync_token.has_data() {
            return !self.has_data();
        }
        !self.write_sync_token.has_data()
            && self.read_sync_tokens.len() == 1
            && self.read_sync_tokens.first() == Some(sync_token)
    }

    /// `SharedImageExportResult::IsEqualForTesting(other)`: the write tokens and
    /// the read token lists are equal.
    pub fn is_equal_for_testing(&self, other_result: &SharedImageExportResult) -> bool {
        self.write_sync_token == other_result.write_sync_token
            && self.read_sync_tokens == other_result.read_sync_tokens
    }

    /// `SharedImageExportResult::HasData`: the write token or a read token has
    /// data.
    pub fn has_data(&self) -> bool {
        self.write_sync_token.has_data()
            || self.read_sync_tokens.iter().any(|token| token.has_data())
    }

    /// `SharedImageExportResult::ToDebugString`: `write:<token>` and
    /// `read:[<tokens>]`, joined by commas. An empty result is `empty`.
    pub fn to_debug_string(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.write_sync_token.has_data() {
            parts.push(format!("write:{}", self.write_sync_token));
        }
        if !self.read_sync_tokens.is_empty() {
            let reads: Vec<String> = self
                .read_sync_tokens
                .iter()
                .map(|token| token.to_string())
                .collect();
            let mut text = String::from("read:[");
            text.push_str(&reads.join(","));
            text.push(']');
            parts.push(text);
        }
        if parts.is_empty() {
            "empty".to_string()
        } else {
            parts.join(",")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync_token::CommandBufferId;
    use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;

    fn token(id: u64, count: u64) -> SyncToken {
        SyncToken::new(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(id),
            count,
        )
    }

    #[test]
    fn empty_result_has_no_data() {
        let result = SharedImageExportResult::create_empty_result();
        assert!(!result.has_data());
        assert_eq!(result.to_debug_string(), "empty");
        assert!(result.is_equal_for_testing_token(&SyncToken::default()));
    }

    #[test]
    fn read_token_only_when_it_has_data() {
        let with_data = SharedImageExportResult::create_for_testing_read(&token(1, 2));
        assert!(with_data.has_data());
        assert!(with_data.is_equal_for_testing_token(&token(1, 2)));
        assert!(!with_data.is_equal_for_testing_token(&token(1, 3)));
        let without = SharedImageExportResult::create_for_testing_read(&SyncToken::default());
        assert!(!without.has_data());
    }

    #[test]
    fn debug_string_lists_write_then_reads() {
        let result = SharedImageExportResult::create_for_testing(
            &token(4, 7),
            vec![token(5, 1), token(6, 2)],
        );
        assert_eq!(
            result.to_debug_string(),
            "write:0:4:0:7,read:[0:5:0:1,0:6:0:2]"
        );
    }

    #[test]
    fn equality_for_testing_compares_both_lists() {
        let a = SharedImageExportResult::create_for_testing(&token(1, 1), vec![token(2, 2)]);
        let b = SharedImageExportResult::create_for_testing(&token(1, 1), vec![token(2, 2)]);
        let c = SharedImageExportResult::create_for_testing(&token(1, 1), Vec::new());
        assert!(a.is_equal_for_testing(&b));
        assert!(!a.is_equal_for_testing(&c));
    }
}
