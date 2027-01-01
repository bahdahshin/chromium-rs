// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media/router/discovery/dial/parsed_dial_device_description.{h,cc}`.

use url_s2::gurl::GURL;

/// `media_router::ParsedDialDeviceDescription`. The copy constructor and the
/// assignment are `Clone`, and `operator==` is `PartialEq`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedDialDeviceDescription {
    /// UUID (UDN).
    pub unique_id: String,
    /// Short user-friendly device name.
    pub friendly_name: String,
    /// Device model name.
    pub model_name: String,
    /// The reported device type, e.g. `urn:dial-multiscreen-org:device:dial:1`.
    pub device_type: String,
    /// The DIAL application URL (used to launch DIAL applications).
    pub app_url: GURL,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let description = ParsedDialDeviceDescription::default();
        assert!(description.unique_id.is_empty());
        assert!(description.friendly_name.is_empty());
        assert!(description.model_name.is_empty());
        assert!(description.device_type.is_empty());
        assert!(!description.app_url.is_valid());
    }

    #[test]
    fn assignment_copies_every_field() {
        let source = ParsedDialDeviceDescription {
            unique_id: "uuid:1".to_string(),
            friendly_name: "Living room".to_string(),
            model_name: "Model".to_string(),
            device_type: "urn:dial-multiscreen-org:device:dial:1".to_string(),
            app_url: url_parse_s1::gurl("http://192.168.1.2/apps/"),
        };
        let mut target = ParsedDialDeviceDescription::default();
        target.clone_from(&source);
        assert_eq!(source, target);
        assert_ne!(target, ParsedDialDeviceDescription::default());
    }
}
