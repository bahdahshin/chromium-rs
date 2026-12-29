// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/trust_tokens/trust_token_key_commitment_getter.h`.

use chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenKeyCommitmentResult;
use url_s3::origin::Origin;

/// C++ `TrustTokenKeyCommitmentGetter`: fetches key commitments
/// asynchronously. They are used for precondition checks before issuance and
/// for validating tokens received in issuance responses.
///
/// A null C++ `TrustTokenKeyCommitmentResultPtr` is `None`.
pub trait TrustTokenKeyCommitmentGetter {
    /// C++ `Get`: calls `on_done` with the result, once.
    fn Get(&self, origin: &Origin, on_done: Box<dyn FnOnce(Option<TrustTokenKeyCommitmentResult>)>);
}

/// C++ `SynchronousTrustTokenKeyCommitmentGetter`: fetches key commitments
/// synchronously.
pub trait SynchronousTrustTokenKeyCommitmentGetter {
    /// C++ `GetSync`. A null C++ result is `None`.
    fn GetSync(&self, origin: &Origin) -> Option<TrustTokenKeyCommitmentResult>;
}
