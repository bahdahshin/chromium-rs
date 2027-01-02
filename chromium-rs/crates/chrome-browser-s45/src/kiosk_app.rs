// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_mode/kiosk_app.{h,cc}`.

use chrome_browser_s1::kiosk_app_types::{KioskAppId, KioskAppType};
use ui_gfx_s1::image_skia::ImageSkia;
use url_s2::gurl::GURL;

/// `ash::KioskApp`: an app of the kiosk mode, with its name, icon and, for
/// web apps, its URL.
#[derive(Clone)]
pub struct KioskApp {
    /// `id_`: the kiosk id, which gives the type of the app.
    id: KioskAppId,
    /// `name_`: the name as displayed in the UI.
    name: String,
    /// `icon_`: the icon as displayed in the UI.
    icon: ImageSkia,
    /// `url_`: the URL as displayed in the UI. Only web apps have one.
    url: Option<GURL>,
}

impl KioskApp {
    /// Creates the app.
    ///
    /// # Panics
    ///
    /// Panics (CHECK) if the app is a web app without a URL, or has a URL and
    /// is not a web app.
    #[must_use]
    pub fn new(id: KioskAppId, name: &str, icon: ImageSkia, url: Option<GURL>) -> Self {
        let should_have_url = id.r#type == KioskAppType::WebApp;
        assert_eq!(
            should_have_url,
            url.is_some(),
            "a URL is needed for a web app only"
        );
        Self {
            id,
            name: name.to_string(),
            icon,
            url,
        }
    }

    /// The kiosk id used to identify the app, and determine its type.
    #[must_use]
    pub fn id(&self) -> &KioskAppId {
        &self.id
    }

    /// The application name as displayed in the UI.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The application icon as displayed in the UI.
    #[must_use]
    pub fn icon(&self) -> ImageSkia {
        self.icon.clone()
    }

    /// The application URL as displayed in the UI. Only present in web apps.
    #[must_use]
    pub fn url(&self) -> Option<&GURL> {
        self.url.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s1::kiosk_app_types::KioskAppType;

    fn chrome_app_id() -> KioskAppId {
        KioskAppId {
            r#type: KioskAppType::ChromeApp,
            app_id: Some("abcdef".to_string()),
            ..KioskAppId::default()
        }
    }

    fn web_app_id() -> KioskAppId {
        KioskAppId {
            r#type: KioskAppType::WebApp,
            app_id: None,
            ..KioskAppId::default()
        }
    }

    #[test]
    fn chrome_app_has_no_url() {
        let app = KioskApp::new(chrome_app_id(), "Chrome app", ImageSkia::default(), None);
        assert_eq!(app.name(), "Chrome app");
        assert_eq!(app.id(), &chrome_app_id());
        assert!(app.url().is_none());
    }

    #[test]
    fn web_app_keeps_its_url() {
        let url = url_parse_s1::gurl("https://example.com/");
        let app = KioskApp::new(
            web_app_id(),
            "Web app",
            ImageSkia::default(),
            Some(url.clone()),
        );
        assert_eq!(app.url(), Some(&url));
        let copy = app.clone();
        assert_eq!(copy.url(), Some(&url));
    }

    #[test]
    #[should_panic(expected = "a URL is needed for a web app only")]
    fn web_app_without_url_is_refused() {
        let _ = KioskApp::new(web_app_id(), "Web app", ImageSkia::default(), None);
    }

    #[test]
    #[should_panic(expected = "a URL is needed for a web app only")]
    fn chrome_app_with_url_is_refused() {
        let url = url_parse_s1::gurl("https://example.com/");
        let _ = KioskApp::new(
            chrome_app_id(),
            "Chrome app",
            ImageSkia::default(),
            Some(url),
        );
    }
}
