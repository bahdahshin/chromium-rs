// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/cryptohome_key_constants.h`
//! and `.cc`.

/// `kCryptohomeGaiaKeyLabel`.
pub const CRYPTOHOME_GAIA_KEY_LABEL: &str = "gaia";
/// `kCryptohomeLocalPasswordKeyLabel`.
pub const CRYPTOHOME_LOCAL_PASSWORD_KEY_LABEL: &str = "local-password";
/// `kCryptohomeGaiaKeyLegacyLabelPrefix`.
pub const CRYPTOHOME_GAIA_KEY_LEGACY_LABEL_PREFIX: &str = "legacy-";
/// `kCryptohomePinLabel`.
pub const CRYPTOHOME_PIN_LABEL: &str = "pin";
/// `kCryptohomePublicMountLabel`.
pub const CRYPTOHOME_PUBLIC_MOUNT_LABEL: &str = "publicmount";
/// `kCryptohomeWildcardLabel`. The empty label matches any key.
pub const CRYPTOHOME_WILDCARD_LABEL: &str = "";
/// `kCryptohomeRecoveryKeyLabel`.
pub const CRYPTOHOME_RECOVERY_KEY_LABEL: &str = "recovery";
