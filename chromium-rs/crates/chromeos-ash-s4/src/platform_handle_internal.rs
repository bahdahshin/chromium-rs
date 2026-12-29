// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/platform/platform_handle_internal.h`.
//! It converts between the Mojo guid of a shared buffer and an unguessable token.

use chromeos_ash_s3::mojo_core::public::c::system::platform_handle::MojoSharedBufferGuid;
use chromium_base::token::UnguessableToken;

/// `mojo_legacy::internal::PlatformHandleInternal`. It has only static methods.
pub struct PlatformHandleInternal;

impl PlatformHandleInternal {
    /// `MarshalUnguessableToken()`.
    pub fn marshal_unguessable_token(token: &UnguessableToken) -> MojoSharedBufferGuid {
        let token = token.token();
        MojoSharedBufferGuid {
            high: token.high,
            low: token.low,
        }
    }

    /// `UnmarshalUnguessableToken()`. A zero guid gives `None`.
    pub fn unmarshal_unguessable_token(guid: &MojoSharedBufferGuid) -> Option<UnguessableToken> {
        UnguessableToken::deserialize(guid.high, guid.low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_round_trip_and_zero_is_rejected() {
        let token = UnguessableToken::deserialize(3, 4).expect("non-zero token");
        let guid = PlatformHandleInternal::marshal_unguessable_token(&token);
        assert_eq!((guid.high, guid.low), (3, 4));
        assert_eq!(
            PlatformHandleInternal::unmarshal_unguessable_token(&guid),
            Some(token)
        );
        let zero = MojoSharedBufferGuid { high: 0, low: 0 };
        assert_eq!(
            PlatformHandleInternal::unmarshal_unguessable_token(&zero),
            None
        );
    }
}
