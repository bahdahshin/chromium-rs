// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/auth_types.h`.
//!
//! Each `base::StrongAlias` is a newtype with the same derives as the alias.

macro_rules! string_alias {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub String);

        impl $name {
            /// Wraps `value`.
            pub fn new(value: String) -> Self {
                Self(value)
            }

            /// `StrongAlias::value()`.
            pub fn value(&self) -> &str {
                &self.0
            }
        }
    };
}

string_alias!(
    /// `ash::GaiaPassword`.
    GaiaPassword
);
string_alias!(
    /// `ash::SamlPassword`.
    SamlPassword
);
string_alias!(
    /// `ash::OnlinePassword`.
    OnlinePassword
);
string_alias!(
    /// `ash::LocalPasswordInput`.
    LocalPasswordInput
);
string_alias!(
    /// `ash::PasswordInput`.
    PasswordInput
);
