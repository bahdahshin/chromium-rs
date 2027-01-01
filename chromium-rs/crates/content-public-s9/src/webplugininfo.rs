// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/webplugininfo.{h,cc}`.
//!
//! The strings of the plug-in are UTF-16, as `std::u16string` is in C++.
//! `kDefaultBackgroundColor` is `SkColorSetRGB(38, 38, 38)`, which is the
//! opaque colour 0xFF262626.

use std::path::PathBuf;

/// `SkColorSetRGB(38, 38, 38)`: opaque alpha 0xFF, then the three channels.
pub const DEFAULT_BACKGROUND_COLOR: u32 = 0xFF26_2626;

/// `content::WebPluginMimeType`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebPluginMimeType {
    pub mime_type: String,
    pub file_extensions: Vec<String>,
    pub description: Vec<u16>,
    pub additional_params: Vec<Param>,
}

/// `WebPluginMimeType::Param`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Param {
    pub name: Vec<u16>,
    pub value: Vec<u16>,
}

impl Param {
    pub fn new(name: Vec<u16>, value: Vec<u16>) -> Self {
        Self { name, value }
    }
}

impl WebPluginMimeType {
    /// `WebPluginMimeType(m, f, d)`: the description is ASCII, widened to
    /// UTF-16, and `f` is the only file extension.
    pub fn new(mime_type: &str, file_extension: &str, description: &str) -> Self {
        Self {
            mime_type: mime_type.to_string(),
            file_extensions: vec![file_extension.to_string()],
            description: description.encode_utf16().collect(),
            additional_params: Vec::new(),
        }
    }
}

/// `content::WebPluginInfo::PluginType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginType {
    BrowserInternalPlugin = 0,
    BrowserPlugin = 1,
}

/// `content::WebPluginInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebPluginInfo {
    pub name: Vec<u16>,
    pub path: PathBuf,
    pub version: Vec<u16>,
    pub desc: Vec<u16>,
    pub mime_types: Vec<WebPluginMimeType>,
    pub plugin_type: PluginType,
    pub background_color: u32,
}

impl Default for WebPluginInfo {
    /// `WebPluginInfo()`: the type is `PLUGIN_TYPE_BROWSER_PLUGIN`, and the
    /// background colour is the default one.
    fn default() -> Self {
        Self {
            name: Vec::new(),
            path: PathBuf::new(),
            version: Vec::new(),
            desc: Vec::new(),
            mime_types: Vec::new(),
            plugin_type: PluginType::BrowserPlugin,
            background_color: DEFAULT_BACKGROUND_COLOR,
        }
    }
}

impl WebPluginInfo {
    /// The constructor with the fake name, path, version and description.
    pub fn with_fake_fields(
        fake_name: Vec<u16>,
        fake_path: PathBuf,
        fake_version: Vec<u16>,
        fake_desc: Vec<u16>,
    ) -> Self {
        Self {
            name: fake_name,
            path: fake_path,
            version: fake_version,
            desc: fake_desc,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_colour_is_38_gray() {
        let info = WebPluginInfo::default();
        assert_eq!(info.background_color, 0xFF26_2626);
        assert_eq!(info.plugin_type, PluginType::BrowserPlugin);
        assert!(info.mime_types.is_empty());
    }

    #[test]
    fn mime_type_widens_description_to_utf16() {
        let mime = WebPluginMimeType::new("application/x-test", "tst", "Test plugin");
        assert_eq!(mime.file_extensions, vec!["tst".to_string()]);
        let expected: Vec<u16> = "Test plugin".encode_utf16().collect();
        assert_eq!(mime.description, expected);
        assert!(mime.additional_params.is_empty());
    }
}
