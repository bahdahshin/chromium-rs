// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/sync_token_mojom_traits.h`.
//!
//! The struct traits of `gpu::SyncToken`. A token with data must have its
//! flush verified, and reading one that is not verified fails.

use chromium_mojom::gpu::ipc::common::sync_token::SyncToken as MojomSyncToken;
use gpu_command_buffer_client_s1::sync_token::{CommandBufferId, SyncToken};

/// `StructTraits::verified_flush`, `namespace_id`, `command_buffer_id` and
/// `release_count`, as the mojom struct holds them.
pub fn sync_token_to_mojom(token: &SyncToken) -> MojomSyncToken {
    // A token with data is always verified, as the C++ DCHECK says.
    debug_assert!(!token.has_data() || token.verified_flush());
    MojomSyncToken {
        verified_flush: token.verified_flush(),
        namespace_id: token.namespace_id(),
        command_buffer_id: token.command_buffer_id().get_unsafe_value(),
        release_count: token.release_count(),
    }
}

/// `StructTraits::Read`. `None` when the token has data but its flush is not
/// verified.
pub fn sync_token_from_mojom(data: &MojomSyncToken) -> Option<SyncToken> {
    let mut token = SyncToken::new(
        data.namespace_id,
        CommandBufferId::from_unsafe_value(data.command_buffer_id),
        data.release_count,
    );
    if token.has_data() {
        if !data.verified_flush {
            return None;
        }
        token.set_verify_flush();
    }
    Some(token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;

    #[test]
    fn round_trips_a_verified_token() {
        let mut token = SyncToken::new(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(7),
            3,
        );
        token.set_verify_flush();
        let mojom = sync_token_to_mojom(&token);
        assert_eq!(sync_token_from_mojom(&mojom), Some(token));
    }

    #[test]
    fn unverified_token_with_data_is_rejected() {
        let mojom = MojomSyncToken {
            verified_flush: false,
            namespace_id: CommandBufferNamespace::GPU_IO,
            command_buffer_id: 7,
            release_count: 3,
        };
        assert_eq!(sync_token_from_mojom(&mojom), None);
    }

    #[test]
    fn empty_token_needs_no_verification() {
        let mojom = MojomSyncToken {
            verified_flush: false,
            namespace_id: CommandBufferNamespace::INVALID,
            command_buffer_id: 0,
            release_count: 0,
        };
        assert!(sync_token_from_mojom(&mojom).is_some_and(|token| !token.has_data()));
    }
}
