// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/browser/installable/installable_params.{h,cc}`.

/// `webapps::InstallableCriteria`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InstallableCriteria {
    /// Fetch data only, do not check if the page satisfies install criteria.
    #[default]
    DoNotCheck,
    /// The page is installable with a valid manifest that has valid icons.
    ValidManifestWithIcons,
    /// The manifest is checked ignoring the display setting.
    ValidManifestIgnoreDisplay,
    /// The page can be installable with fields provided by meta tags, favicon
    /// and other HTML.
    ImplicitManifestFieldsHtml,
    /// A page at the root of an origin can be installable without a manifest.
    NoManifestAtRootScope,
}

/// `webapps::InstallableParams`: the work that the InstallableManager does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InstallableParams {
    /// Checks that the page is served over HTTPS and is not incognito.
    pub check_eligibility: bool,
    /// Checks for a fetchable, non-empty primary icon of the right size.
    pub valid_primary_icon: bool,
    /// Fetches web page metadata when there is no manifest.
    pub fetch_metadata: bool,
    /// Prefers an icon with purpose `maskable` for the primary icon.
    pub prefer_maskable_icon: bool,
    /// Fetches the favicon when no manifest icon is available.
    pub fetch_favicon: bool,
    /// Whether the manifest and metadata are enough to install the web app.
    pub installable_criteria: InstallableCriteria,
    /// Fetches the screenshots listed in the manifest.
    pub fetch_screenshots: bool,
    /// Continues after errors and collects all of them.
    pub is_debug_mode: bool,
}
