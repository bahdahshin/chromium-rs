// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/shared_image_pool_id.h` and `.cc`.

use chromium_base::token::{Token, UnguessableToken};

/// `gpu::SharedImagePoolId`: a unique, unguessable identifier for a
/// SharedImagePool. The default value has an empty token.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SharedImagePoolId {
    /// Zero when empty, like the empty `base::UnguessableToken`.
    token: Token,
}

impl SharedImagePoolId {
    /// `SharedImagePoolId(const base::UnguessableToken& token)`.
    pub fn new(token: UnguessableToken) -> Self {
        Self {
            token: token.token(),
        }
    }

    /// `SharedImagePoolId::Create()`: a new id with a random value from `random`.
    pub fn create(random: &dyn chromium_base::token::Random) -> Self {
        Self::new(UnguessableToken::create(random))
    }

    /// `SharedImagePoolId::ToString()`.
    pub fn to_string_repr(&self) -> String {
        self.token.to_string()
    }

    /// `SharedImagePoolId::IsValid()`.
    pub fn is_valid(&self) -> bool {
        !self.token.is_zero()
    }

    /// `SharedImagePoolId::GetToken()`. `None` when the id is empty.
    pub fn get_token(&self) -> Option<UnguessableToken> {
        UnguessableToken::deserialize(self.token.high, self.token.low)
    }
}
