// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/ui_manager/update_dialog_types.h`
//! and `update_dialog_types.cc`.

use ui_gfx_s1::image::Image;
use url_s2::gurl::GURL;

/// `web_app::kIconSizeForUpdateDialog`.
pub const K_ICON_SIZE_FOR_UPDATE_DIALOG: i32 = 96;

/// `web_app::WebAppIdentity`.
#[derive(Clone, Default)]
pub struct WebAppIdentity {
    pub title: String,
    pub icon: Image,
    pub start_url: GURL,
}

impl WebAppIdentity {
    /// `WebAppIdentity(title, icon, start_url)`.
    pub fn new(title: String, icon: Image, start_url: GURL) -> Self {
        Self {
            title,
            icon,
            start_url,
        }
    }
}

/// `web_app::WebAppIdentityUpdate`: an update to be presented to the user.
#[derive(Clone, Default)]
pub struct WebAppIdentityUpdate {
    pub old_title: String,
    pub new_title: Option<String>,
    pub old_icon: Image,
    pub new_icon: Option<Image>,
    pub old_start_url: GURL,
    pub new_start_url: Option<GURL>,
    /// To be used for forced app migrations, so that the user cannot ignore
    /// the update. If this is true, `new_start_url` must be set and be
    /// different from `old_start_url`.
    pub is_forced_migration: bool,
    /// If true, the icon change flag is ignored.
    pub icon_diff_is_insignificant: bool,
}

impl WebAppIdentityUpdate {
    /// `WebAppIdentityUpdate::kNameChange`.
    pub const K_NAME_CHANGE: i32 = 0b001;
    /// `WebAppIdentityUpdate::kIconChange`.
    pub const K_ICON_CHANGE: i32 = 0b010;
    /// `WebAppIdentityUpdate::kUrlChange`.
    pub const K_URL_CHANGE: i32 = 0b100;

    /// `WebAppIdentityUpdate::MakeOldIdentity`.
    pub fn make_old_identity(&self) -> WebAppIdentity {
        WebAppIdentity::new(
            self.old_title.clone(),
            self.old_icon.clone(),
            self.old_start_url.clone(),
        )
    }

    /// `WebAppIdentityUpdate::MakeNewIdentity`.
    pub fn make_new_identity(&self) -> WebAppIdentity {
        WebAppIdentity::new(
            self.new_title
                .clone()
                .unwrap_or_else(|| self.old_title.clone()),
            self.new_icon
                .clone()
                .unwrap_or_else(|| self.old_icon.clone()),
            self.new_start_url
                .clone()
                .unwrap_or_else(|| self.old_start_url.clone()),
        )
    }

    /// `WebAppIdentityUpdate::GetCombinationChangeIndex`: one bit per kind of
    /// change.
    pub fn get_combination_change_index(&self) -> i32 {
        (if self.new_title.is_some() {
            Self::K_NAME_CHANGE
        } else {
            0
        }) | (if self.new_icon.is_some() && !self.icon_diff_is_insignificant {
            Self::K_ICON_CHANGE
        } else {
            0
        }) | (if self.new_start_url.is_some() {
            Self::K_URL_CHANGE
        } else {
            0
        })
    }

    /// `WebAppIdentityUpdate::HasTitleChange`.
    pub fn has_title_change(&self) -> bool {
        self.new_title.is_some()
    }
}

/// `web_app::WebAppIdentityUpdateResult`. The values are persisted to logs,
/// so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum WebAppIdentityUpdateResult {
    /// The user accepted the update.
    Accept = 0,
    /// The user wants to uninstall the app instead of update it.
    UninstallApp = 1,
    /// The user wants to ignore this update.
    Ignore = 2,
    /// The app was uninstalled while the dialog was open.
    AppUninstalledDuringDialog = 3,
    /// The dialog was closed without user action.
    UnexpectedError = 4,
    /// The dialog was closed by direct user action, and the app is closed.
    CloseApp = 5,
}

impl WebAppIdentityUpdateResult {
    /// `WebAppIdentityUpdateResult::kMaxValue`.
    pub const MAX_VALUE: WebAppIdentityUpdateResult = WebAppIdentityUpdateResult::CloseApp;
}

/// `web_app::UpdateReviewDialogCallback`: the reply of the update dialog.
pub type UpdateReviewDialogCallback = Box<dyn FnOnce(WebAppIdentityUpdateResult)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_size_and_change_bits() {
        assert_eq!(K_ICON_SIZE_FOR_UPDATE_DIALOG, 96);
        assert_eq!(WebAppIdentityUpdate::K_NAME_CHANGE, 1);
        assert_eq!(WebAppIdentityUpdate::K_ICON_CHANGE, 2);
        assert_eq!(WebAppIdentityUpdate::K_URL_CHANGE, 4);
    }

    #[test]
    fn make_identities_fall_back_to_old_values() {
        let update = WebAppIdentityUpdate {
            old_title: "Old".to_owned(),
            new_title: Some("New".to_owned()),
            ..Default::default()
        };
        assert_eq!(update.make_old_identity().title, "Old");
        assert_eq!(update.make_new_identity().title, "New");
        let no_new = WebAppIdentityUpdate {
            old_title: "Only".to_owned(),
            ..Default::default()
        };
        assert_eq!(no_new.make_new_identity().title, "Only");
    }

    #[test]
    fn combination_change_index() {
        let mut update = WebAppIdentityUpdate::default();
        assert_eq!(update.get_combination_change_index(), 0);
        assert!(!update.has_title_change());

        update.new_title = Some("t".to_owned());
        assert_eq!(update.get_combination_change_index(), 1);
        assert!(update.has_title_change());

        update.new_icon = Some(Image::default());
        assert_eq!(update.get_combination_change_index(), 3);
        update.icon_diff_is_insignificant = true;
        assert_eq!(update.get_combination_change_index(), 1);
        update.icon_diff_is_insignificant = false;

        update.new_start_url = Some(GURL::default());
        assert_eq!(update.get_combination_change_index(), 7);
    }

    #[test]
    fn result_values_are_stable() {
        assert_eq!(WebAppIdentityUpdateResult::Accept as i32, 0);
        assert_eq!(WebAppIdentityUpdateResult::UninstallApp as i32, 1);
        assert_eq!(WebAppIdentityUpdateResult::Ignore as i32, 2);
        assert_eq!(
            WebAppIdentityUpdateResult::AppUninstalledDuringDialog as i32,
            3
        );
        assert_eq!(WebAppIdentityUpdateResult::UnexpectedError as i32, 4);
        assert_eq!(WebAppIdentityUpdateResult::CloseApp as i32, 5);
        assert_eq!(
            WebAppIdentityUpdateResult::MAX_VALUE,
            WebAppIdentityUpdateResult::CloseApp
        );
    }
}
