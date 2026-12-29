// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/public/string_utils.h` and `.cc`.
//!
//! The C++ `operator<<` overloads write the enumerator name to an
//! `std::ostream`. Rust has no such operator for types of another crate, so
//! each overload is a function that writes the name to a [`fmt::Write`]. The
//! match arms list every enumerator, as the C++ `switch` does.

use std::fmt;

use chromeos_ash_s10::common_types::{AshAuthFactor, AuthHubMode, AuthPurpose};

/// `operator<<(std::ostream&, AuthPurpose)`: writes the name of `purpose`.
pub fn write_auth_purpose<W: fmt::Write>(out: &mut W, purpose: AuthPurpose) -> fmt::Result {
    out.write_str(auth_purpose_name(purpose))
}

/// The name that [`write_auth_purpose`] writes.
pub fn auth_purpose_name(purpose: AuthPurpose) -> &'static str {
    match purpose {
        AuthPurpose::Login => "Login",
        AuthPurpose::AuthSettings => "AuthSettings",
        AuthPurpose::ScreenUnlock => "ScreenUnlock",
        AuthPurpose::WebAuthN => "WebAuthN",
        AuthPurpose::UserVerification => "UserVerification",
    }
}

/// `operator<<(std::ostream&, AshAuthFactor)`: writes the name of `factor`.
pub fn write_ash_auth_factor<W: fmt::Write>(out: &mut W, factor: AshAuthFactor) -> fmt::Result {
    out.write_str(ash_auth_factor_name(factor))
}

/// The name that [`write_ash_auth_factor`] writes.
pub fn ash_auth_factor_name(factor: AshAuthFactor) -> &'static str {
    match factor {
        AshAuthFactor::GaiaPassword => "GaiaPassword",
        AshAuthFactor::CryptohomePin => "CryptohomePin",
        AshAuthFactor::SmartCard => "SmartCard",
        AshAuthFactor::SmartUnlock => "SmartUnlock",
        AshAuthFactor::Recovery => "Recovery",
        AshAuthFactor::LegacyPin => "LegacyPin",
        AshAuthFactor::LegacyFingerprint => "LegacyFingerprint",
        AshAuthFactor::LocalPassword => "LocalPassword",
        AshAuthFactor::Fingerprint => "Fingerprint",
    }
}

/// `operator<<(std::ostream&, AuthHubMode)`: writes the name of `mode`.
pub fn write_auth_hub_mode<W: fmt::Write>(out: &mut W, mode: AuthHubMode) -> fmt::Result {
    out.write_str(auth_hub_mode_name(mode))
}

/// The name that [`write_auth_hub_mode`] writes.
pub fn auth_hub_mode_name(mode: AuthHubMode) -> &'static str {
    match mode {
        AuthHubMode::None => "None",
        AuthHubMode::LoginScreen => "LoginScreen",
        AuthHubMode::InSession => "InSession",
    }
}
