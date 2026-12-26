// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/trust_token_parameterization.h`.

/// C++ `kTrustTokenPerToplevelMaxNumberOfAssociatedIssuers`.
pub const kTrustTokenPerToplevelMaxNumberOfAssociatedIssuers: i32 = 2;

/// C++ `kTrustTokenAdditionalSigningDataMaxSizeBytes`: `1 << 11`.
pub const kTrustTokenAdditionalSigningDataMaxSizeBytes: usize = 1 << 11;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_cpp() {
        assert_eq!(kTrustTokenPerToplevelMaxNumberOfAssociatedIssuers, 2);
        assert_eq!(kTrustTokenAdditionalSigningDataMaxSizeBytes, 2048);
    }
}
