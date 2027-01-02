// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Types of the shelf, `ash/public/cpp/shelf_types.h`.

use std::fmt;

/// Where the shelf is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShelfAlignment {
    Bottom,
    Left,
    Right,
    /// The locked alignment is set temporarily and not saved to preferences.
    /// Top has never been supported.
    BottomLocked,
}

impl fmt::Display for ShelfAlignment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Bottom => "Bottom",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::BottomLocked => "BottomLocked",
        };
        f.write_str(s)
    }
}

/// The state of the hotseat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotseatState {
    /// Hotseat is shown off screen.
    Hidden,
    /// Hotseat is shown within the shelf in clamshell mode.
    ShownClamshell,
    /// Hotseat is shown in the tablet mode home launcher's shelf.
    /// Compared to `ShownClamshell` state, in this state, the shelf background is
    /// not visible behind the hotseat (shelf itself is transparent on the home
    /// screen). The hotseat also differs in size, and its bounds are moved
    /// slightly up to leave more space between the hotseat background and the
    /// bottom of the screen.
    ShownHomeLauncher,
    /// Hotseat is shown above the shelf.
    Extended,
    /// No value.
    None,
}

/// The density of the hotseat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotseatDensity {
    Normal,
    SemiDense,
    Dense,
}

/// When the shelf auto-hides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShelfAutoHideBehavior {
    /// Always auto-hide.
    Always,
    /// Never auto-hide.
    Never,
    /// Always hide.
    AlwaysHidden,
}

/// Whether the auto-hidden shelf is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShelfAutoHideState {
    Shown,
    Hidden,
}

impl fmt::Display for ShelfAutoHideState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Shown => "SHOWN",
            Self::Hidden => "HIDDEN",
        };
        f.write_str(s)
    }
}

/// The visibility of the shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShelfVisibilityState {
    /// Always visible.
    Visible,
    /// A couple of pixels are reserved at the bottom for the shelf.
    AutoHide,
    /// Nothing is shown. Used for fullscreen windows.
    Hidden,
}

/// The background of the shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShelfBackgroundType {
    /// The default transparent background.
    DefaultBg,
    /// The background when a window is maximized or two windows are maximized
    /// for a split view.
    Maximized,
    /// The background when the app list is visible in tablet mode.
    HomeLauncher,
    /// The background when OOBE is active.
    Oobe,
    /// The background when login/lock/user-add is active.
    Login,
    /// The background when login/lock/user-add is active and the wallpaper is not
    /// blurred.
    LoginNonBlurredWallpaper,
    /// The background when overview is active.
    Overview,
    /// The background for the in-app shelf in tablet mode.
    InApp,
}

impl fmt::Display for ShelfBackgroundType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::DefaultBg => "DefaultBg",
            Self::Maximized => "Maximized",
            Self::HomeLauncher => "HomeLauncher",
            Self::Oobe => "Oobe",
            Self::Login => "Login",
            Self::LoginNonBlurredWallpaper => "LoginNonBlurredWallpaper",
            Self::Overview => "Overview",
            Self::InApp => "InApp",
        };
        f.write_str(s)
    }
}

/// Where a shelf item was launched from. The values are recorded in histograms.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShelfLaunchSource {
    /// The item was launched from an unknown source.
    Unknown = 0,
    /// The item was launched from a generic app list view.
    AppList = 1,
    /// The item was launched from an app list search view.
    AppListSearch = 2,
    /// The item was launched from an app list search Recommendation.
    AppListRecommendation = 3,
    /// The item was launched from the shelf itself.
    Shelf = 4,
    /// The item was launched internally, for example from test.
    Internal = 5,
}

/// An action taken on the shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShelfAction {
    /// No action was taken.
    None,
    /// A new window was created.
    NewWindowCreated,
    /// An existing inactive window was activated.
    WindowActivated,
    /// The currently active window was minimized.
    WindowMinimized,
    /// The app list launcher menu was shown.
    AppListShown,
    /// The app list launcher menu was dismissed.
    AppListDismissed,
    /// The back action was performed on the app list.
    AppListBack,
}

/// The type of a shelf item.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShelfItemType {
    /// Represents a pinned shortcut to an app, the app may be running or not.
    PinnedApp = 0,
    /// The browser shortcut button, the browser may be running or not.
    BrowserShortcut = 1,
    /// Represents an unpinned running app window. Supports these app types:
    /// Extension "V1" (legacy packaged and hosted) apps, Extension "V2" (platform)
    /// apps, and ARC (App Runtime for Chrome - Android Play Store) apps.
    App = 2,
    /// Represents an open dialog.
    Dialog = 3,
    /// Default value.
    Undefined = 4,
}

impl ShelfItemType {
    const ALL: [ShelfItemType; 5] = [
        Self::PinnedApp,
        Self::BrowserShortcut,
        Self::App,
        Self::Dialog,
        Self::Undefined,
    ];
}

/// Returns true if `item_type` is the value of one of the `ShelfItemType` values.
pub fn is_valid_shelf_item_type(item_type: i64) -> bool {
    ShelfItemType::ALL
        .iter()
        .any(|&t| i64::from(t as i32) == item_type)
}

/// Returns true for the shelf item types that are pinned.
pub fn is_pinned_shelf_item_type(item_type: ShelfItemType) -> bool {
    match item_type {
        ShelfItemType::PinnedApp | ShelfItemType::BrowserShortcut => true,
        ShelfItemType::App | ShelfItemType::Dialog | ShelfItemType::Undefined => false,
    }
}

/// Returns true if the two item types have the same pin state. Only pinned types
/// and `App` (unpinned) are compared; other types never have the same pin state.
pub fn same_pin_state(a: ShelfItemType, b: ShelfItemType) -> bool {
    if !is_pinned_shelf_item_type(a) && a != ShelfItemType::App {
        return false;
    }
    if !is_pinned_shelf_item_type(b) && b != ShelfItemType::App {
        return false;
    }
    let a_unpinned = a == ShelfItemType::App;
    let b_unpinned = b == ShelfItemType::App;
    a_unpinned == b_unpinned
}

/// The status of a shelf item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShelfItemStatus {
    /// A closed shelf item, i.e. has no live instance.
    Closed,
    /// A shelf item that has live instance.
    Running,
    /// A shelf item that needs user's attention.
    Attention,
}

/// The status of an app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppStatus {
    /// The app is ready.
    Ready,
    /// The app is blocked.
    Blocked,
    /// The app is paused.
    Paused,
    /// (For promise apps only) The promise app is pending installation.
    Pending,
    /// (For promise apps only) The promise app is currently downloading/installing.
    Installing,
    /// (For promise apps only) The promise app is finished downloading/installing.
    InstallSuccess,
    /// (For promise apps only) The promise app installing is cancelled.
    InstallCancelled,
}

/// The delimiter of the serialized form of a `ShelfId`. It must not be used in ids.
const DELIMITER: char = '|';

/// Identifies a shelf item: an app and, optionally, a launch id that allows more
/// than one shelf item per app.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShelfId {
    /// The application id associated with a set of windows.
    pub app_id: String,
    /// An id passed on app launch, to support multiple shelf items per app.
    pub launch_id: String,
}

impl ShelfId {
    /// Makes an id. A launch id requires an app id.
    pub fn new(app_id: &str, launch_id: &str) -> Self {
        debug_assert!(
            launch_id.is_empty() || !app_id.is_empty(),
            "launch ids require app ids."
        );
        Self {
            app_id: app_id.to_string(),
            launch_id: launch_id.to_string(),
        }
    }

    /// Returns true if both the application id and launch id are empty.
    /// This is often used to determine if the id is invalid.
    pub fn is_null(&self) -> bool {
        self.app_id.is_empty() && self.launch_id.is_empty()
    }

    /// Serializes the id as a string for window property usage, etc.
    /// Serialization appends ids with a delimiter that must not be used in ids.
    pub fn serialize(&self) -> String {
        debug_assert!(!self.app_id.contains(DELIMITER), "Invalid ShelfID");
        debug_assert!(!self.launch_id.contains(DELIMITER), "Invalid ShelfID");
        format!("{}{}{}", self.app_id, DELIMITER, self.launch_id)
    }

    /// Deserializes an id. A missing string gives a null id.
    pub fn deserialize(string: Option<&str>) -> Self {
        let Some(string) = string else {
            return Self::default();
        };
        let components: Vec<&str> = string.split(DELIMITER).collect();
        debug_assert_eq!(components.len(), 2, "ShelfID serialized incorrectly.");
        let app_id = components.first().copied().unwrap_or("");
        let launch_id = components.get(1).copied().unwrap_or("");
        Self::new(app_id, launch_id)
    }
}

impl fmt::Display for ShelfId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "app_id:{}, launch_id:{}", self.app_id, self.launch_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_pin_state_matches_cpp_rules() {
        assert!(same_pin_state(
            ShelfItemType::PinnedApp,
            ShelfItemType::BrowserShortcut
        ));
        assert!(same_pin_state(ShelfItemType::App, ShelfItemType::App));
        assert!(!same_pin_state(
            ShelfItemType::PinnedApp,
            ShelfItemType::App
        ));
        assert!(!same_pin_state(
            ShelfItemType::Dialog,
            ShelfItemType::Dialog
        ));
        assert!(!same_pin_state(
            ShelfItemType::Undefined,
            ShelfItemType::PinnedApp
        ));
    }

    #[test]
    fn shelf_item_type_validity() {
        assert!(is_valid_shelf_item_type(0));
        assert!(is_valid_shelf_item_type(4));
        assert!(!is_valid_shelf_item_type(5));
        assert!(!is_valid_shelf_item_type(-1));
    }

    #[test]
    fn shelf_id_serialize_round_trip() {
        let id = ShelfId::new("app", "launch");
        assert_eq!(id.serialize(), "app|launch");
        assert_eq!(ShelfId::deserialize(Some("app|launch")), id);
        assert_eq!(ShelfId::deserialize(None), ShelfId::default());
        assert!(ShelfId::default().is_null());
        assert!(!id.is_null());
    }

    #[test]
    fn shelf_id_ordering_and_display() {
        let a = ShelfId::new("a", "z");
        let b = ShelfId::new("b", "");
        assert!(a < b);
        assert!(ShelfId::new("a", "") < ShelfId::new("a", "b"));
        assert_eq!(a.to_string(), "app_id:a, launch_id:z");
    }

    #[test]
    fn display_names() {
        assert_eq!(ShelfAlignment::BottomLocked.to_string(), "BottomLocked");
        assert_eq!(ShelfAutoHideState::Hidden.to_string(), "HIDDEN");
        assert_eq!(ShelfBackgroundType::InApp.to_string(), "InApp");
    }
}
