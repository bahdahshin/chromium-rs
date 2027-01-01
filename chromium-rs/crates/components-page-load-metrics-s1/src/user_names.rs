// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_manager/user_names.{h,cc}`.
//!
//! The C++ keeps the special accounts in a singleton. Here each is a
//! `OnceLock`, which gives the same `const AccountId&` for every call.

use std::sync::OnceLock;

use components_user_manager_s1::account_id::AccountId;
use google_apis_gaia_s1::gaia_auth_util::canonicalize_email;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// Stub Gaia user name. For tests and CrOS on Linux dev build only.
pub const STUB_USER_EMAIL: &str = "stub-user@example.com";

/// Stub Gaia user id. For tests and CrOS on Linux dev build only.
pub const STUB_USER_ID: &str = "1234567890123456789012";

/// Username for Guest session user. Should match cros constant in
/// platform/libchromeos/chromeos/cryptohome.h
pub const GUEST_USER_NAME: &str = "$guest";

/// Domain that is used for all supervised users.
pub const SUPERVISED_USER_DOMAIN: &str = "locally-managed.localhost";

/// Domain that is used for ARC kiosk users.
pub const ARC_KIOSK_DOMAIN: &str = "arc-kiosk-apps.device-local.localhost";

/// Username for Demo session user.
const DEMO_USER_NAME: &str = "demouser@demo.app.local";

/// Username for Signin account id.
const SIGN_IN_USER: &str = "sign-in-user-id";

/// Canonicalizes a GAIA user ID, accounting for the legacy guest mode user ID
/// which does trips up gaia::CanonicalizeEmail() because it does not contain an
/// @ symbol.
pub fn canonicalize_user_id(user_id: &str) -> String {
    if user_id == GUEST_USER_NAME {
        return user_id.to_owned();
    }
    canonicalize_email(user_id)
}

/// The special accounts, as `FixedAccountManager` holds them.
struct FixedAccounts {
    stub_account_id: AccountId,
    signin_account_id: AccountId,
    guest_account_id: AccountId,
    demo_account_id: AccountId,
}

fn fixed_accounts() -> &'static FixedAccounts {
    static FIXED: OnceLock<FixedAccounts> = OnceLock::new();
    FIXED.get_or_init(|| FixedAccounts {
        stub_account_id: AccountId::from_user_email_gaia_id(
            STUB_USER_EMAIL,
            GaiaId::new(STUB_USER_ID.to_owned()),
        ),
        signin_account_id: AccountId::from_user_email(SIGN_IN_USER),
        guest_account_id: AccountId::from_user_email(GUEST_USER_NAME),
        demo_account_id: AccountId::from_user_email(DEMO_USER_NAME),
    })
}

/// Stub account id for a Gaia user.
/// Note: StubAccountId is used for all tests, not only ChromeOS tests.
pub fn stub_account_id() -> &'static AccountId {
    &fixed_accounts().stub_account_id
}

/// AccountId for the login screen. It identifies ephemeral profile that is used
/// to display WebUI during OOBE and SignIn.
pub fn sign_in_account_id() -> &'static AccountId {
    &fixed_accounts().signin_account_id
}

pub fn guest_account_id() -> &'static AccountId {
    &fixed_accounts().guest_account_id
}

pub fn demo_account_id() -> &'static AccountId {
    &fixed_accounts().demo_account_id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalize_user_id_keeps_guest_name() {
        assert_eq!(canonicalize_user_id(GUEST_USER_NAME), GUEST_USER_NAME);
    }

    #[test]
    fn canonicalize_user_id_canonicalizes_email() {
        assert_eq!(
            canonicalize_user_id("First.Last@Example.com"),
            canonicalize_email("First.Last@Example.com")
        );
    }

    #[test]
    fn fixed_accounts_are_the_same_object_each_time() {
        assert!(std::ptr::eq(stub_account_id(), stub_account_id()));
        assert_eq!(sign_in_account_id().get_user_email(), SIGN_IN_USER);
        assert_eq!(guest_account_id().get_user_email(), GUEST_USER_NAME);
        assert_eq!(demo_account_id().get_user_email(), DEMO_USER_NAME);
        assert_eq!(stub_account_id().get_user_email(), STUB_USER_EMAIL);
    }
}
