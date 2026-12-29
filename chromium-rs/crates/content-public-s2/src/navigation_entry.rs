// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/navigation_entry.h`: one entry of the history of a
//! tab.
//!
//! Strings that are `std::u16string` in C++ are `Vec<u16>` here, which keeps
//! unpaired surrogates. The entries that hold a `FaviconStatus`, an `SSLStatus`,
//! a `PageState`, a `ResourceRequestBody` or a `ReplacedNavigationEntryData`
//! are not here, because those types are not in the crates of this port.
//! `Create()` is not here either, since the implementation is in the browser.

use crate::referrer::Referrer;
use chromium_base::time::Time;
use content_public_s1::page_type::PageType;
use ui_base_s1::page_transition_types::PageTransition;
use url_s2::gurl::GURL;

/// `content::NavigationEntry`. Setters take `&mut self`, because getters return
/// references to the stored values.
pub trait NavigationEntry {
    /// `IsInitialEntry()`.
    fn is_initial_entry(&self) -> bool;
    /// `GetUniqueID()`.
    fn get_unique_id(&self) -> i32;
    /// `GetPageType()`.
    fn get_page_type(&self) -> PageType;
    /// `SetURL(const GURL&)`.
    fn set_url(&mut self, url: GURL);
    /// `GetURL()`.
    fn get_url(&self) -> &GURL;
    /// `SetBaseURLForDataURL(const GURL&)`.
    fn set_base_url_for_data_url(&mut self, url: GURL);
    /// `GetBaseURLForDataURL()`.
    fn get_base_url_for_data_url(&self) -> &GURL;
    /// `SetReferrer(const content::Referrer&)`.
    fn set_referrer(&mut self, referrer: Referrer);
    /// `GetReferrer()`.
    fn get_referrer(&self) -> &Referrer;
    /// `SetVirtualURL(const GURL&)`.
    fn set_virtual_url(&mut self, url: GURL);
    /// `GetVirtualURL()`.
    fn get_virtual_url(&self) -> &GURL;
    /// `SetTitle(std::u16string)`.
    fn set_title(&mut self, title: Vec<u16>);
    /// `GetTitle()`.
    fn get_title(&self) -> &[u16];
    /// `SetApplicationTitle(const std::u16string&)`.
    fn set_application_title(&mut self, application_title: Vec<u16>);
    /// `GetApplicationTitle()`: `None` for the empty optional.
    fn get_application_title(&self) -> Option<&[u16]>;
    /// `GetTitleForDisplay()`.
    fn get_title_for_display(&self) -> &[u16];
    /// `IsViewSourceMode()`.
    fn is_view_source_mode(&self) -> bool;
    /// `SetTransitionType(ui::PageTransition)`.
    fn set_transition_type(&mut self, transition_type: PageTransition);
    /// `GetTransitionType()`.
    fn get_transition_type(&self) -> PageTransition;
    /// `GetUserTypedURL()`.
    fn get_user_typed_url(&self) -> &GURL;
    /// `SetHasPostData(bool)`.
    fn set_has_post_data(&mut self, has_post_data: bool);
    /// `GetHasPostData()`.
    fn get_has_post_data(&self) -> bool;
    /// `SetPostID(int64_t)`.
    fn set_post_id(&mut self, post_id: i64);
    /// `GetPostID()`.
    fn get_post_id(&self) -> i64;
    /// `SetOriginalRequestURL(const GURL&)`.
    fn set_original_request_url(&mut self, original_url: GURL);
    /// `GetOriginalRequestURL()`.
    fn get_original_request_url(&self) -> &GURL;
    /// `SetIsOverridingUserAgent(bool)`.
    fn set_is_overriding_user_agent(&mut self, override_ua: bool);
    /// `GetIsOverridingUserAgent()`.
    fn get_is_overriding_user_agent(&self) -> bool;
    /// `SetTimestamp(base::Time)`.
    fn set_timestamp(&mut self, timestamp: Time);
    /// `GetTimestamp()`.
    fn get_timestamp(&self) -> Time;
    /// `SetCanLoadLocalResources(bool)`.
    fn set_can_load_local_resources(&mut self, allow: bool);
    /// `GetCanLoadLocalResources()`.
    fn get_can_load_local_resources(&self) -> bool;
    /// `SetHttpStatusCode(int)`.
    fn set_http_status_code(&mut self, http_status_code: i32);
    /// `GetHttpStatusCode()`.
    fn get_http_status_code(&self) -> i32;
    /// `SetRedirectChain(const std::vector<GURL>&)`.
    fn set_redirect_chain(&mut self, redirects: Vec<GURL>);
    /// `GetRedirectChain()`.
    fn get_redirect_chain(&self) -> &[GURL];
    /// `IsRestored()`.
    fn is_restored(&self) -> bool;
    /// `GetExtraHeaders()`.
    fn get_extra_headers(&self) -> String;
    /// `AddExtraHeaders(const std::string&)`.
    fn add_extra_headers(&mut self, extra_headers: &str);
    /// `GetRemoveExtraHeadersOnCrossOriginRedirect()`.
    fn get_remove_extra_headers_on_cross_origin_redirect(&self) -> bool;
    /// `SetRemoveExtraHeadersOnCrossOriginRedirect(bool)`.
    fn set_remove_extra_headers_on_cross_origin_redirect(&mut self, value: bool);
    /// `GetMainFrameDocumentSequenceNumber()`.
    fn get_main_frame_document_sequence_number(&self) -> i64;
}
