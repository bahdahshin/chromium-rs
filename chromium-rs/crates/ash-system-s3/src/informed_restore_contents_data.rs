// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/wm/window_restore/informed_restore_contents_data.{h,cc}`.

use ui_gfx_s1::image_skia::ImageSkia;
use url_s2::gurl::GURL;

/// The dialog describes the previous session in a different way for each type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogType {
    #[default]
    Normal,
    Crash,
    Update,
}

/// A tab of a browser window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabInfo {
    /// The url used to create the tab navigation.
    pub url: GURL,
    /// The final url shown to the user.
    pub virtual_url: GURL,
    pub title: String,
}

impl TabInfo {
    /// `TabInfo(url, title)`: the virtual url is empty.
    pub fn new(url: GURL, title: &str) -> Self {
        Self::with_virtual_url(url, GURL::default(), title)
    }

    /// `TabInfo(url, virtual_url, title)`.
    pub fn with_virtual_url(url: GURL, virtual_url: GURL, title: &str) -> Self {
        Self {
            url,
            virtual_url,
            title: title.to_string(),
        }
    }
}

/// An app window in the dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppInfo {
    /// The app id. Used to retrieve the app name and icon from the app registry
    /// cache.
    pub app_id: String,
    /// For a browser, the active tab title. Otherwise, a temporary title that
    /// is replaced once the titles are fetched with `app_id`.
    pub title: String,
    /// Identifies the restore content item when its data is updated.
    pub window_id: i32,
    /// Only used by the browser: the urls and titles of its tabs.
    pub tab_infos: Vec<TabInfo>,
}

impl AppInfo {
    pub fn new(app_id: &str, title: &str, window_id: i32) -> Self {
        Self::with_tab_infos(app_id, title, window_id, Vec::new())
    }

    pub fn with_tab_infos(
        app_id: &str,
        title: &str,
        window_id: i32,
        tab_infos: Vec<TabInfo>,
    ) -> Self {
        Self {
            app_id: app_id.to_string(),
            title: title.to_string(),
            window_id,
            tab_infos,
        }
    }
}

pub type AppsInfos = Vec<AppInfo>;

/// The data needed to fill the informed restore dialog.
#[derive(Default)]
pub struct InformedRestoreContentsData {
    /// The image read from the image file. Null if the file was missing or the
    /// decoding failed.
    pub image: ImageSkia,
    /// One entry for each app window. There can be several entries with the
    /// same app id.
    pub apps_infos: AppsInfos,
    /// Whether the previous session crashed. The dialog has slightly different
    /// strings in this case.
    pub last_session_crashed: bool,
    /// The dialog has slightly different strings depending on its type.
    pub dialog_type: DialogType,
    /// Runs when the restore button is pressed.
    pub restore_callback: Option<Box<dyn FnOnce()>>,
    /// Runs when the cancel button is pressed.
    pub cancel_callback: Option<Box<dyn FnOnce()>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_info_defaults_the_virtual_url_to_empty() {
        let url = GURL::default();
        let tab = TabInfo::new(url.clone(), "title");
        assert_eq!(tab.url, url);
        assert_eq!(tab.virtual_url, GURL::default());
        assert_eq!(tab.title, "title");
    }

    #[test]
    fn app_info_keeps_its_tabs() {
        let app = AppInfo::with_tab_infos("app", "title", 7, vec![TabInfo::default()]);
        assert_eq!(app.app_id, "app");
        assert_eq!(app.window_id, 7);
        assert_eq!(app.tab_infos.len(), 1);
        assert_eq!(AppInfo::new("app", "title", 7).tab_infos.len(), 0);
    }

    #[test]
    fn dialog_is_normal_and_has_no_callbacks() {
        let data = InformedRestoreContentsData::default();
        assert_eq!(data.dialog_type, DialogType::Normal);
        assert!(!data.last_session_crashed);
        assert!(data.restore_callback.is_none());
        assert!(data.cancel_callback.is_none());
    }
}
