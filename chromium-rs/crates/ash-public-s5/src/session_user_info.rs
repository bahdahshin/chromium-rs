// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/session/user_info.h` and `.cc`: the information about a user
//! of the session.

use components_user_manager_s1::account_id::AccountId;
use components_user_manager_s1::user_type::UserType;
use ui_gfx_s1::image_skia::ImageSkia;

/// `ash::UserAvatar`.
#[derive(Clone, Default)]
pub struct UserAvatar {
    /// The avatar image.
    pub image: ImageSkia,
    /// The raw bytes for the avatar. Useful if the avatar is animated.
    pub bytes: Vec<u8>,
}

impl std::fmt::Debug for UserAvatar {
    /// The image has no `Debug` here, so it is left out.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserAvatar")
            .field("bytes", &self.bytes)
            .finish_non_exhaustive()
    }
}

impl PartialEq for UserAvatar {
    /// `operator==(UserAvatar, UserAvatar)`: the image is compared by its
    /// backing object, the bytes by their value.
    fn eq(&self, other: &Self) -> bool {
        self.image.backed_by_same_object_as(&other.image) && self.bytes == other.bytes
    }
}

/// `ash::UserInfo`.
#[derive(Clone, Debug)]
pub struct UserInfo {
    pub user_type: UserType,
    pub account_id: AccountId,
    pub display_name: String,
    pub display_email: String,
    pub given_name: String,
    pub avatar: UserAvatar,
    /// True if this user has a newly created profile (first time login on the
    /// device).
    pub is_new_profile: bool,
    /// True if the user's non-cryptohome data is ephemeral.
    pub is_ephemeral: bool,
    /// True if the user has a gaia account.
    pub has_gaia_account: bool,
    /// True if should display managed ui.
    pub should_display_managed_ui: bool,
    /// True if the account specified by `account_id` is under policy management.
    pub is_managed: bool,
}

impl Default for UserInfo {
    fn default() -> Self {
        Self {
            user_type: UserType::Regular,
            account_id: AccountId::default(),
            display_name: String::new(),
            display_email: String::new(),
            given_name: String::new(),
            avatar: UserAvatar::default(),
            is_new_profile: false,
            is_ephemeral: false,
            has_gaia_account: false,
            should_display_managed_ui: false,
            is_managed: false,
        }
    }
}

impl PartialEq for UserInfo {
    /// `operator==(UserInfo, UserInfo)`. As in the C++, `is_managed` is not
    /// compared.
    fn eq(&self, other: &Self) -> bool {
        self.user_type == other.user_type
            && self.account_id == other.account_id
            && self.display_name == other.display_name
            && self.display_email == other.display_email
            && self.given_name == other.given_name
            && self.avatar == other.avatar
            && self.is_new_profile == other.is_new_profile
            && self.is_ephemeral == other.is_ephemeral
            && self.has_gaia_account == other.has_gaia_account
            && self.should_display_managed_ui == other.should_display_managed_ui
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_flag_is_not_compared() {
        let a = UserInfo::default();
        let b = UserInfo {
            is_managed: true,
            ..UserInfo::default()
        };
        assert_eq!(a, b);
        let c = UserInfo {
            display_name: "x".to_string(),
            ..UserInfo::default()
        };
        assert_ne!(a, c);
    }

    #[test]
    fn avatar_compares_bytes() {
        let a = UserAvatar::default();
        let b = UserAvatar {
            bytes: vec![1],
            ..UserAvatar::default()
        };
        assert_ne!(a, b);
    }
}
