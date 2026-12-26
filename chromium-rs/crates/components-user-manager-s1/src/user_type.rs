// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/user_manager/user_type.h` and `user_type.cc`: the type of a
//! user. The discriminants are stored in histograms, so they must not change.

use std::fmt;

/// The user type. Used in a histogram; do not modify existing types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UserType {
    /// Regular user, with a Gaia account.
    Regular = 0,
    /// Child user, with supervised options.
    Child = 6,
    /// Guest user, without authentication and without a Gaia account.
    Guest = 1,
    /// Public account user, available only through device policy.
    PublicAccount = 3,
    /// Kiosk type for Chrome apps.
    KioskChromeApp = 5,
    /// Kiosk type for Web apps.
    KioskWebApp = 9,
    /// Kiosk type for Isolated Web Apps.
    KioskIwa = 10,
    /// Kiosk type for ARCVM.
    KioskArcvmApp = 11,
}

impl UserType {
    /// `kMaxValue`, an alias for histogram.
    pub const MAX_VALUE: UserType = UserType::KioskArcvmApp;

    /// The discriminant of the C++ enum.
    pub const fn as_i32(self) -> i32 {
        self as i32
    }
}

/// Stringifies a `UserType`, as `UserTypeToString` does. The strings are for
/// logging and for a crash key.
pub fn user_type_to_string(user_type: UserType) -> &'static str {
    match user_type {
        UserType::Regular => "regular",
        UserType::Child => "child",
        UserType::Guest => "guest",
        UserType::PublicAccount => "managed-guest-session",
        UserType::KioskChromeApp => "chrome-app-kiosk",
        UserType::KioskWebApp => "web-kiosk",
        UserType::KioskIwa => "iwa-kiosk",
        UserType::KioskArcvmApp => "arcvm-kiosk",
    }
}

/// `operator<<(std::ostream&, UserType)`: writes the string of the type.
impl fmt::Display for UserType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(user_type_to_string(*self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_match_the_cpp() {
        assert_eq!(user_type_to_string(UserType::Regular), "regular");
        assert_eq!(user_type_to_string(UserType::Child), "child");
        assert_eq!(user_type_to_string(UserType::Guest), "guest");
        assert_eq!(
            user_type_to_string(UserType::PublicAccount),
            "managed-guest-session"
        );
        assert_eq!(
            user_type_to_string(UserType::KioskChromeApp),
            "chrome-app-kiosk"
        );
        assert_eq!(user_type_to_string(UserType::KioskWebApp), "web-kiosk");
        assert_eq!(user_type_to_string(UserType::KioskIwa), "iwa-kiosk");
        assert_eq!(user_type_to_string(UserType::KioskArcvmApp), "arcvm-kiosk");
    }

    #[test]
    fn display_writes_the_string() {
        assert_eq!(UserType::Guest.to_string(), "guest");
        assert_eq!(format!("{}", UserType::KioskIwa), "iwa-kiosk");
    }

    #[test]
    fn discriminants_are_stable() {
        assert_eq!(UserType::Regular.as_i32(), 0);
        assert_eq!(UserType::Guest.as_i32(), 1);
        assert_eq!(UserType::PublicAccount.as_i32(), 3);
        assert_eq!(UserType::KioskChromeApp.as_i32(), 5);
        assert_eq!(UserType::Child.as_i32(), 6);
        assert_eq!(UserType::KioskWebApp.as_i32(), 9);
        assert_eq!(UserType::KioskIwa.as_i32(), 10);
        assert_eq!(UserType::KioskArcvmApp.as_i32(), 11);
        assert_eq!(UserType::MAX_VALUE, UserType::KioskArcvmApp);
    }
}
