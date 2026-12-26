// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/encryption_scheme.h` and `encryption_scheme.cc`.

use std::collections::BTreeSet;
use std::fmt;

/// `media::EncryptionScheme`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EncryptionScheme {
    /// Not encrypted.
    Unencrypted = 0,
    /// 'cenc' subsample encryption using AES-CTR mode.
    Cenc,
    /// 'cbcs' pattern encryption using AES-CBC mode.
    Cbcs,
}

/// `EncryptionScheme::kMinValue`.
pub const ENCRYPTION_SCHEME_MIN_VALUE: EncryptionScheme = EncryptionScheme::Unencrypted;

/// `EncryptionScheme::kMaxValue`.
pub const ENCRYPTION_SCHEME_MAX_VALUE: EncryptionScheme = EncryptionScheme::Cbcs;

/// `base::EnumSet<EncryptionScheme>`, as a set of the values.
pub type EncryptionSchemeSet = BTreeSet<EncryptionScheme>;

/// `GetEncryptionSchemeName`. The C++ `default` case, "Unknown", is for values
/// outside the enum, which a Rust enum does not have.
pub fn get_encryption_scheme_name(encryption_scheme: EncryptionScheme) -> String {
    let name = match encryption_scheme {
        EncryptionScheme::Unencrypted => "Unencrypted",
        EncryptionScheme::Cenc => "CENC",
        EncryptionScheme::Cbcs => "CBCS",
    };
    name.to_owned()
}

/// `operator<<` for `EncryptionScheme`: writes `GetEncryptionSchemeName`.
impl fmt::Display for EncryptionScheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&get_encryption_scheme_name(*self))
    }
}
