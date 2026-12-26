// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_string_conversions.h` and `.cc`.

use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::engine::connection_status::ConnectionStatus;

/// `ConnectionStatusToString`: the name of the enum value.
pub fn connection_status_to_string(status: ConnectionStatus) -> &'static str {
    match status {
        ConnectionStatus::NotAttempted => "CONNECTION_NOT_ATTEMPTED",
        ConnectionStatus::Ok => "CONNECTION_OK",
        ConnectionStatus::AuthError => "CONNECTION_AUTH_ERROR",
        ConnectionStatus::ServerError => "CONNECTION_SERVER_ERROR",
    }
}

/// `PassphraseTypeToString`: the name of the enum value.
pub fn passphrase_type_to_string(passphrase_type: PassphraseType) -> &'static str {
    match passphrase_type {
        PassphraseType::ImplicitPassphrase => "PassphraseType::kImplicitPassphrase",
        PassphraseType::KeystorePassphrase => "PassphraseType::kKeystorePassphrase",
        PassphraseType::FrozenImplicitPassphrase => "PassphraseType::kFrozenImplicitPassphrase",
        PassphraseType::CustomPassphrase => "PassphraseType::kCustomPassphrase",
        PassphraseType::TrustedVaultPassphrase => "PassphraseType::kTrustedVaultPassphrase",
    }
}
