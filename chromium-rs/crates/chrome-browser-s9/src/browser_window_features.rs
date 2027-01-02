// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `BrowserWindowFeatures` of `chrome/browser/ui/browser_window/public/
//! browser_window_features.h`: the class that owns the controllers of one desktop
//! browser window.
//!
//! The header declares the class and its lifecycle. Its members are owned
//! controllers of many other classes, and its implementation is in
//! `browser_window_features.cc`, which is not in any slice. The lifecycle methods
//! are therefore the methods of the [`BrowserWindowFeatures`] trait. An
//! implementation holds the controllers and supplies the bodies.

/// The lifecycle of `BrowserWindowFeatures`.
///
/// `Browser` stands for `BrowserWindowInterface` and `BrowserView` for
/// `BrowserView`. Neither class is in a crate that this one can use.
pub trait BrowserWindowFeatures {
    /// `BrowserWindowInterface`.
    type Browser: ?Sized;
    /// `BrowserView`.
    type BrowserView: ?Sized;

    /// `Init`: called exactly once to initialize the features. It is called before
    /// the `BrowserView` is created, so the view hierarchy can depend on state in
    /// the features.
    fn init(&mut self, browser: &Self::Browser);

    /// `InitPostWindowConstruction`: called exactly once to initialize the features
    /// that depend on the window object being created.
    fn init_post_window_construction(&mut self, browser: &Self::Browser);

    /// `InitPostBrowserViewConstruction`: called exactly once to initialize the
    /// features that depend on the view hierarchy of `BrowserView`.
    fn init_post_browser_view_construction(&mut self, browser_view: &Self::BrowserView);

    /// `TearDownPreBrowserWindowDestruction`: called exactly once to tear down the
    /// state that depends on the window object.
    fn tear_down_pre_browser_window_destruction(&mut self);
}
