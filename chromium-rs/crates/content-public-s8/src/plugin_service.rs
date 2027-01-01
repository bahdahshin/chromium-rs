// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/plugin_service.h`: the service that lists
//! the plugins.
//!
//! The header is `#error` unless plugins are enabled, and the Linux and
//! ChromeOS builds enable them, so it is ported. `WebPluginInfo` and
//! `PluginServiceFilter` are in other slices, so they are associated types.
//! `GetInstance` and `PurgePluginListCache` are process-wide functions of
//! another slice, so they are not ported here.

use std::path::Path;
use std::rc::Rc;

use content_public_s2::browser_context::BrowserContext;
use url_s2::gurl::GURL;

/// `content::PluginService`.
pub trait PluginService {
    /// `WebPluginInfo`.
    type PluginInfo: Clone;
    /// `PluginServiceFilter`.
    type Filter: ?Sized;
    /// `content::BrowserContext` of the calls that take one.
    type Context: BrowserContext;

    /// `Init`.
    fn init(&self);

    /// `GetPluginInfoArray`: appends to `info` and `actual_mime_types`.
    fn get_plugin_info_array(
        &self,
        url: &GURL,
        mime_type: &str,
        info: &mut Vec<Self::PluginInfo>,
        actual_mime_types: &mut Vec<String>,
    );

    /// `HasPlugin`.
    fn has_plugin(&self, browser_context: &Self::Context, url: &GURL, mime_type: &str) -> bool;

    /// `GetPluginInfoByPathForTesting`.
    fn get_plugin_info_by_path_for_testing(&self, plugin_path: &Path) -> Option<Self::PluginInfo>;

    /// `GetPlugins`.
    fn get_plugins(&self) -> &[Self::PluginInfo];

    /// `SetFilter`.
    fn set_filter(&self, filter: Option<Rc<Self::Filter>>);

    /// `GetFilter`.
    fn get_filter(&self) -> Option<Rc<Self::Filter>>;

    /// `RegisterInternalPlugin`.
    fn register_internal_plugin(&self, info: Self::PluginInfo);

    /// `UnregisterInternalPlugin`.
    fn unregister_internal_plugin(&self, path: &Path);

    /// `GetInternalPluginsForTesting`.
    fn get_internal_plugins_for_testing(&self) -> Vec<Self::PluginInfo>;
}
