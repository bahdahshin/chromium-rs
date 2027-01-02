// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/shared_image_pool_id_mojom_traits.h` and `.cc`.
//!
//! The struct traits of `gpu::SharedImagePoolId`. The value is its token.

use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojomUnguessableToken;
use gpu_command_buffer_s3::shared_image_pool_id::SharedImagePoolId;

/// `StructTraits::value`: the token of the ID, as the mojom struct has it.
pub fn shared_image_pool_id_to_mojom(input: &SharedImagePoolId) -> MojomUnguessableToken {
    // The default ID has an empty token, which is all zeros.
    let token = input.get_token().map(|token| token.token());
    let token = token.unwrap_or_default();
    MojomUnguessableToken {
        high: token.high,
        low: token.low,
    }
}

/// `StructTraits::Read`. Reads the token and builds the ID from it. `None` when
/// the token is empty: the C++ `UnguessableToken` traits reject an empty token,
/// so the C++ `Read` returns false and the message is rejected.
pub fn shared_image_pool_id_from_mojom(input: &MojomUnguessableToken) -> Option<SharedImagePoolId> {
    chromium_base::token::UnguessableToken::deserialize(input.high, input.low)
        .map(SharedImagePoolId::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_a_token() {
        let mojom = MojomUnguessableToken { high: 7, low: 9 };
        let id = shared_image_pool_id_from_mojom(&mojom).expect("token is not empty");
        assert_eq!(shared_image_pool_id_to_mojom(&id), mojom);
    }

    #[test]
    fn empty_token_is_rejected() {
        let mojom = MojomUnguessableToken { high: 0, low: 0 };
        assert_eq!(shared_image_pool_id_from_mojom(&mojom), None);
    }

    #[test]
    fn default_id_has_empty_token() {
        let mojom = MojomUnguessableToken { high: 0, low: 0 };
        assert_eq!(
            shared_image_pool_id_to_mojom(&SharedImagePoolId::default()),
            mojom
        );
    }
}
