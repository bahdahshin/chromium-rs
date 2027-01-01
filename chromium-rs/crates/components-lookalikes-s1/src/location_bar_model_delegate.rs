// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/location_bar_model_delegate.{h,cc}`.
//!
//! The defaults are the C++ defaults. The methods that the C++ declares pure
//! virtual have no default.

use std::rc::Rc;

use components_download_s2::security_state::{SecurityLevel, VisibleSecurityState};
use net_ssl_s1::cert_status_flags::CertStatus;
use net_ssl_s1::x509_certificate::X509Certificate;
use ui_base_s1::image_model::VectorIcon;
use url_parse_s1::GURL;

/// `AutocompleteClassifier`, the classifier of the embedder. Its methods are
/// not used in this file.
pub trait AutocompleteClassifier {}

/// `TemplateURLService`, the search engine service of the embedder. Its methods
/// are not used in this file.
pub trait TemplateUrlService {}

/// `LocationBarModelDelegate`.
pub trait LocationBarModelDelegate {
    /// `FormattedStringWithEquivalentMeaning`: formats `url` with the
    /// `AutocompleteInput` of the embedder. The text is UTF-16, as in C++.
    fn formatted_string_with_equivalent_meaning(
        &self,
        url: &GURL,
        formatted_url: &[u16],
    ) -> Vec<u16>;

    /// `GetURL`: the URL of the current navigation entry, if there is one.
    fn get_url(&self) -> Option<GURL>;

    /// `ShouldPreventElision`: whether the display URL is not elided. If true,
    /// the only elisions are username, password and the trailing slash on a
    /// bare hostname.
    fn should_prevent_elision(&mut self) -> bool {
        false
    }

    /// `ShouldTrimDisplayUrlAfterHostName`: whether everything after the
    /// hostname is trimmed from the display URL.
    fn should_trim_display_url_after_host_name(&self) -> bool {
        false
    }

    /// `ShouldDisplayURL`: whether the URL of the current entry is shown in the
    /// location bar.
    fn should_display_url(&self) -> bool {
        true
    }

    /// `GetSecurityLevel`: the security level without regard to edits in
    /// progress.
    fn get_security_level(&self) -> SecurityLevel {
        SecurityLevel::None
    }

    /// `GetCertStatus`: the cert status of the page.
    fn get_cert_status(&self) -> CertStatus {
        0
    }

    /// `GetVisibleSecurityState`: never returns nothing. The default is the
    /// default value of `VisibleSecurityState`.
    fn get_visible_security_state(&self) -> Box<VisibleSecurityState> {
        Box::default()
    }

    /// `GetCertificate`: the certificate of the current entry.
    fn get_certificate(&self) -> Option<Rc<dyn X509Certificate>> {
        None
    }

    /// `GetVectorIconOverride`: the icon to show to the left of the address, or
    /// `None` if the caller selects it.
    fn get_vector_icon_override(&self) -> Option<&'static VectorIcon> {
        None
    }

    /// `IsOfflinePage`: whether the page came from the offline cache.
    fn is_offline_page(&self) -> bool {
        false
    }

    /// `IsNewTabPage`: whether the page is the default new tab page.
    fn is_new_tab_page(&self) -> bool {
        false
    }

    /// `IsNewTabPageURL`: whether `url` is the new tab page.
    fn is_new_tab_page_url(&self, _url: &GURL) -> bool {
        false
    }

    /// `IsHomePage`: whether `url` is the user's home page.
    fn is_home_page(&self, _url: &GURL) -> bool {
        false
    }

    /// `IsContextualTasksPage`: whether the page is a contextual tasks UI page.
    fn is_contextual_tasks_page(&self) -> bool {
        false
    }

    /// `GetContextualTasksInnerFrameURL`: the inner frame URL of a contextual
    /// tasks page, or an empty URL.
    fn get_contextual_tasks_inner_frame_url(&self) -> GURL {
        GURL::default()
    }

    /// `GetAutocompleteClassifier`: the classifier, if the embedder has one.
    fn get_autocomplete_classifier(&mut self) -> Option<&mut dyn AutocompleteClassifier> {
        None
    }

    /// `GetTemplateURLService`: the search engine service, if the embedder has
    /// one.
    fn get_template_url_service(&mut self) -> Option<&mut dyn TemplateUrlService> {
        None
    }
}
