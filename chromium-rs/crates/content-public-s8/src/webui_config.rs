// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/webui_config.{h,cc}`: the configuration of
//! one WebUI scheme and host.
//!
//! The C++ class has virtual methods with default bodies and one pure virtual
//! method. Here the data is `WebUIConfig`, the virtual methods are
//! `WebUIConfigBehavior` with the same default bodies, and `DefaultWebUIConfig`
//! is the class template of the C++ code.

use std::marker::PhantomData;

use content_public_s2::browser_context::BrowserContext;
use content_public_s3::url_constants::CHROME_UI_SCHEME;
use content_public_s7::stand_ins::WebUIController;
use content_public_s7::web_ui::WebUI;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// `content::WebUIConfig`: the scheme, host and optional process lock host of
/// a WebUI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebUIConfig {
    scheme: String,
    host: String,
    process_lock_host: Option<String>,
}

impl WebUIConfig {
    /// # Panics
    ///
    /// Panics if `process_lock_host` is given and `scheme` is not `chrome`, or
    /// if `chrome://` followed by `process_lock_host` is not a valid URL with
    /// that host.
    pub fn new(scheme: &str, host: &str, process_lock_host: Option<&str>) -> Self {
        if let Some(lock_host) = process_lock_host {
            assert_eq!(scheme, CHROME_UI_SCHEME);
            let lock_url = gurl(&format!("{CHROME_UI_SCHEME}://{lock_host}"));
            assert!(lock_url.is_valid());
            assert_eq!(lock_url.host(), lock_host.as_bytes());
        }
        Self {
            scheme: scheme.to_owned(),
            host: host.to_owned(),
            process_lock_host: process_lock_host.map(str::to_owned),
        }
    }

    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn process_lock_host(&self) -> Option<&str> {
        self.process_lock_host.as_deref()
    }
}

/// The virtual methods of `content::WebUIConfig`.
pub trait WebUIConfigBehavior {
    /// `content::BrowserContext` of the calls that take one.
    type Context: BrowserContext;

    /// The data of the configuration.
    fn config(&self) -> &WebUIConfig;

    /// `IsWebUIEnabled`: true by default.
    fn is_web_ui_enabled(&self, _browser_context: &Self::Context) -> bool {
        true
    }

    /// `ShouldHandleURL`: true by default.
    fn should_handle_url(&self, _url: &GURL) -> bool {
        true
    }

    /// `ShouldCrashOnJavascriptErrorInDevelopmentBuild`: false by default.
    fn should_crash_on_javascript_error_in_development_build(&self) -> bool {
        false
    }

    /// `SupportsInProcessResourceLoadingV2`: false by default.
    fn supports_in_process_resource_loading_v2(&self) -> bool {
        false
    }

    /// `IsInitialWebUI`: false by default.
    fn is_initial_web_ui(&self) -> bool {
        false
    }

    /// `CreateWebUIController`: the pure virtual method.
    fn create_web_ui_controller(&self, web_ui: &dyn WebUI, url: &GURL) -> Box<dyn WebUIController>;

    /// `RegisterURLDataSource`: does nothing by default.
    fn register_url_data_source(&self, _browser_context: &Self::Context) {}
}

/// The controller that `DefaultWebUIConfig<T>` creates. The C++ template
/// picks one of the constructors `T(WebUI*)` and `T(WebUI*, const GURL&)` at
/// compile time. Here the implementation of this trait makes that choice.
pub trait DefaultWebUIController: WebUIController + Sized + 'static {
    /// The `content::BrowserContext` of the configuration that makes this
    /// controller.
    type Context: BrowserContext;

    /// Creates the controller for `web_ui` at `url`.
    fn new_for(web_ui: &dyn WebUI, url: &GURL) -> Self;
}

/// `content::DefaultWebUIConfig<T>`: a configuration whose controller is a
/// `T`.
pub struct DefaultWebUIConfig<T> {
    config: WebUIConfig,
    controller: PhantomData<fn() -> T>,
}

impl<T: DefaultWebUIController> DefaultWebUIConfig<T> {
    pub fn new(scheme: &str, host: &str) -> Self {
        Self {
            config: WebUIConfig::new(scheme, host, None),
            controller: PhantomData,
        }
    }
}

impl<T: DefaultWebUIController> WebUIConfigBehavior for DefaultWebUIConfig<T> {
    type Context = T::Context;

    fn config(&self) -> &WebUIConfig {
        &self.config
    }

    fn create_web_ui_controller(&self, web_ui: &dyn WebUI, url: &GURL) -> Box<dyn WebUIController> {
        Box::new(T::new_for(web_ui, url))
    }
}
