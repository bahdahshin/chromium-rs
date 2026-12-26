// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/constants/cryptohome_key_delegate_constants.h`
//! and `.cc`.

/// The name of the D-Bus service that Chrome runs and that implements
/// `org.chromium.CryptohomeKeyDelegateInterface`.
pub const CRYPTOHOME_KEY_DELEGATE_SERVICE_NAME: &str = "org.chromium.CryptohomeKeyDelegate";

/// The path of the D-Bus service of [`CRYPTOHOME_KEY_DELEGATE_SERVICE_NAME`].
pub const CRYPTOHOME_KEY_DELEGATE_SERVICE_PATH: &str = "/org/chromium/CryptohomeKeyDelegate";
