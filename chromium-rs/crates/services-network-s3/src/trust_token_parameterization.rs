// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/trust_tokens/trust_token_parameterization.h` and `.cc`.
//!
//! Some of these constants may belong to the public API of the network service,
//! in `services/network/public`. They are here as in C++.

use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenProtocolVersion;

/// `base::TaskPriority`, the priority of the blocking tasks of a task runner.
/// Chromium's `base` has more priorities; only `USER_VISIBLE` is used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum TaskPriority {
    USER_VISIBLE,
}

/// `kTrustTokenDatabaseTaskPriority`: the priority for running blocking Trust
/// Tokens database IO. It is `USER_VISIBLE`, since the Trust Tokens database can
/// be on the loading critical path, for subresources.
pub const kTrustTokenDatabaseTaskPriority: TaskPriority = TaskPriority::USER_VISIBLE;

/// `kTrustTokenWriteBufferingWindow`: the longest time that Trust Tokens
/// database writes are buffered before they are committed to disk. Two seconds
/// is close to what the cookie store uses.
pub const kTrustTokenWriteBufferingWindow: TimeDelta = TimeDelta::from_secs(2);

/// `kTrustTokenKeyCommitmentWellKnownPath`: where key commitments are stored,
/// relative to the issuer origin. The leading `/` makes it an absolute path.
pub const kTrustTokenKeyCommitmentWellKnownPath: &str = "/.well-known/trust-token-keys";

/// `kTrustTokenKeyCommitmentRegistryMaxSizeBytes`: the largest key commitment
/// registry that is downloaded during key commitment checks, 4 MiB.
pub const kTrustTokenKeyCommitmentRegistryMaxSizeBytes: usize = 1 << 22;

/// `kTrustTokenPerIssuerTokenCapacity`: the maximum number of signed, unblinded
/// tokens stored per token issuer.
pub const kTrustTokenPerIssuerTokenCapacity: i32 = 500;

/// `kMaximumTrustTokenIssuanceBatchSize`: the maximum number of tokens requested
/// from an issuer at once.
pub const kMaximumTrustTokenIssuanceBatchSize: i32 = 100;

/// `kTrustTokenDefaultRedemptionRecordExpiry`: when a signed redemption record
/// expires, if the issuer gives no expiry. It is `base::Time::Max()`.
pub const kTrustTokenDefaultRedemptionRecordExpiry: Time = Time::MAX;

/// `TrustTokenMaxKeysForVersion(mojom::TrustTokenProtocolVersion)`: the maximum
/// number of keys that a protocol version supports.
pub fn trust_token_max_keys_for_version(version: TrustTokenProtocolVersion) -> usize {
    match version {
        TrustTokenProtocolVersion::kTrustTokenV3Pmb
        | TrustTokenProtocolVersion::kPrivateStateTokenV1Pmb => 3,
        TrustTokenProtocolVersion::kTrustTokenV3Voprf
        | TrustTokenProtocolVersion::kPrivateStateTokenV1Voprf => 6,
    }
}

/// `kTrustTokensMajorVersion`: the "major" version, sent with signed requests in
/// the `Sec-Private-State-Token-Crypto-Version` header. It changes only with
/// backwards-incompatible changes to signed request processing.
pub const kTrustTokensMajorVersion: &str = "PrivateStateTokenV3";

/// `kTrustTokenPerIssuerToplevelRedemptionFrequencyLimitInSeconds`: the time
/// limit on redemptions, in seconds. The third consecutive token-consuming
/// redemption fails if it is triggered within this time. It stops a site from
/// exhausting the tokens of a user. It is 48 hours.
pub const kTrustTokenPerIssuerToplevelRedemptionFrequencyLimitInSeconds: i32 = 48 * 60 * 60;
