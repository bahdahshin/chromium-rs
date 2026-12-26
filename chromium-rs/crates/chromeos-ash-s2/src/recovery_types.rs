// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/recovery_types.h`.

use crate::cryptohome_common_types::strong_alias;

strong_alias!(
    /// `GaiaAccessToken`: a Gaia access token.
    GaiaAccessToken,
    String
);

strong_alias!(
    /// `GaiaReauthProofToken`: a Gaia reauth proof token.
    GaiaReauthProofToken,
    String
);

strong_alias!(
    /// `RecoveryRequest`: a recovery request.
    RecoveryRequest,
    String
);

strong_alias!(
    /// `CryptohomeRecoveryEpochResponse`: a response that holds bytes.
    CryptohomeRecoveryEpochResponse,
    Vec<u8>
);

strong_alias!(
    /// `CryptohomeRecoveryResponse`: a response that holds bytes.
    CryptohomeRecoveryResponse,
    Vec<u8>
);

strong_alias!(
    /// `RecoveryLedgerName`: the name of a recovery ledger.
    RecoveryLedgerName,
    String
);

strong_alias!(
    /// `RecoveryLedgerPubKey`: the public key of a recovery ledger.
    RecoveryLedgerPubKey,
    String
);

/// `CryptohomeRecoveryServerStatusCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CryptohomeRecoveryServerStatusCode {
    /// The request was completed successfully.
    Success,
    /// Failed with a network error.
    NetworkError,
    /// Failed with HTTP 401 (Unauthorized).
    AuthError,
    /// Failed with HTTP 500 to 599 (server error).
    ServerError,
    /// Failed with other errors, which are not retriable.
    FatalError,
}
