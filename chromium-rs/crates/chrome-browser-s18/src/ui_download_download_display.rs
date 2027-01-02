// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/download/download_display.h` and
//! `download_display.cc`.
//!
//! [`DownloadDisplay`] is the interface of the download toolbar button (the
//! download bubble). The implementations are in other files. The content id
//! of an offline item belongs to another slice, so it is an associated type.
//!
//! The C++ `std::u16string` is `&[u16]` here.

/// `DownloadDisplay::IconState`: how the icon is drawn, from the state of the
/// downloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconState {
    Progress,
    Complete,
    DeepScanning,
    ContentCheckPending,
}

/// `DownloadDisplay::IconActive`: whether the icon uses the active color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconActive {
    Inactive,
    Active,
}

/// `DownloadDisplay::ProgressInfo`: how the progress ring and the badge are
/// shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgressInfo {
    /// The number of currently active downloads.
    pub download_count: i32,
    /// The percentage complete of all in-progress downloads.
    pub progress_percentage: i32,
    /// Whether the final size of all downloads is known. The default is true.
    pub progress_certain: bool,
}

impl Default for ProgressInfo {
    /// The C++ default member initializers: 0, 0 and `progress_certain` true.
    fn default() -> Self {
        Self {
            download_count: 0,
            progress_percentage: 0,
            progress_certain: true,
        }
    }
}

impl ProgressInfo {
    /// `FieldsEqualExceptPercentage`: compares the count and the certainty, but
    /// not the percentage.
    pub fn fields_equal_except_percentage(&self, other: &Self) -> bool {
        (self.download_count, self.progress_certain)
            == (other.download_count, other.progress_certain)
    }
}

/// `DownloadDisplay::IconUpdateInfo`: the changes to make to the icon. `None`
/// means no change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IconUpdateInfo {
    pub new_state: Option<IconState>,
    pub new_active: Option<IconActive>,
    pub new_progress: Option<ProgressInfo>,
    /// Whether an animated icon is shown.
    pub show_animation: bool,
}

/// `DownloadDisplay`: the download toolbar button.
pub trait DownloadDisplay {
    /// `offline_items_collection::ContentId`, which belongs to another slice.
    type ContentId: ?Sized;

    /// Shows the download display.
    fn show(&mut self);

    /// Hides the download display at once.
    fn hide(&mut self);

    /// Whether the download display is visible.
    fn is_showing(&self) -> bool;

    /// Enables the actions of a click on the download display.
    fn enable(&mut self);

    /// Disables the actions of a click on the download display.
    fn disable(&mut self);

    /// Updates the icon from `updates`, and possibly shows an animation.
    fn update_download_icon(&mut self, updates: &IconUpdateInfo);

    /// Shows the detailed information: a popup, a dialog or a partial view.
    fn show_details(&mut self);

    /// Hides the detailed information.
    fn hide_details(&mut self);

    /// Whether the details are visible.
    fn is_showing_details(&self) -> bool;

    /// Called when the offline items (history) initialization completes.
    fn on_offline_items_initialized(&mut self);

    /// Announces an accessible alert at once.
    fn announce_accessible_alert_now(&mut self, alert_text: &[u16]);

    /// Whether the window is in fullscreen, and the view that hosts the
    /// download display is hidden.
    fn is_fullscreen_with_parent_view_hidden(&self) -> bool;

    /// Whether the exclusive access bubble should be shown when a download
    /// starts in fullscreen. It is not, when the user cannot exit fullscreen,
    /// or in immersive fullscreen, where the toolbar is revealed when the
    /// downloads finish.
    fn should_show_exclusive_access_bubble(&self) -> bool;

    /// Opens the security subpage of the download with `id`, if it exists.
    fn open_security_subpage(&mut self, id: &Self::ContentId);

    /// The current icon state.
    fn get_icon_state(&self) -> IconState;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_info_default_is_certain() {
        let info = ProgressInfo::default();
        assert_eq!(info.download_count, 0);
        assert_eq!(info.progress_percentage, 0);
        assert!(info.progress_certain);
    }

    #[test]
    fn fields_equal_except_percentage_ignores_only_the_percentage() {
        let a = ProgressInfo {
            download_count: 2,
            progress_percentage: 10,
            progress_certain: true,
        };
        let b = ProgressInfo {
            progress_percentage: 90,
            ..a
        };
        assert_ne!(a, b);
        assert!(a.fields_equal_except_percentage(&b));

        let c = ProgressInfo {
            download_count: 3,
            ..a
        };
        assert!(!a.fields_equal_except_percentage(&c));

        let d = ProgressInfo {
            progress_certain: false,
            ..a
        };
        assert!(!a.fields_equal_except_percentage(&d));
    }

    #[test]
    fn icon_update_info_defaults_to_no_change() {
        let updates = IconUpdateInfo::default();
        assert_eq!(updates.new_state, None);
        assert_eq!(updates.new_active, None);
        assert_eq!(updates.new_progress, None);
        assert!(!updates.show_animation);
    }
}
