// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/dbsc_request.h` and `dbsc_request.cc`.
//!
//! `DbscRequest` wraps a request so that its URLs are seen with the WebSocket
//! scheme rewritten to HTTP. The C++ class holds a `URLRequest*`. Here it holds
//! a [`DbscRequestSource`], which is the request as this file reads it. The
//! `URLRequest` class is not ported yet.

use std::any::Any;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use net_base_s1::url_util::change_web_socket_scheme_to_http_scheme;
use net_base_s4::isolation_info::IsolationInfo;
use net_cookies_s1::canonical_cookie::CookieAccessResultList;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_extras_s1::device_bound_session_mode::DeviceBoundSessionMode;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::refresh_result::RefreshResult;
use crate::session_access::SessionAccess;
use crate::session_key::SessionKey;
use crate::session_usage::SessionUsage;

/// The network delegate of a request, as far as `DbscRequest` uses it.
pub trait NetworkDelegateRef {
    /// `ShouldForceIgnoreSiteForCookies(request)`.
    fn should_force_ignore_site_for_cookies(&self, request: &dyn DbscRequestSource) -> bool;
}

/// The request that a [`DbscRequest`] wraps. It is the `URLRequest` class, as
/// far as the device bound session code reads it. Its setters take `&self`, as
/// the request keeps the session usage in a cell.
pub trait DbscRequestSource {
    #[allow(clippy::mutable_key_type)]
    /// `device_bound_session_usage()`.
    fn device_bound_session_usage(&self) -> &BTreeMap<SessionKey, SessionUsage>;
    #[allow(clippy::mutable_key_type)]
    /// `set_device_bound_session_usage(key, usage)`.
    fn set_device_bound_session_usage(&self, key: &SessionKey, usage: SessionUsage);
    #[allow(clippy::mutable_key_type)]
    /// `device_bound_session_deferrals()`.
    fn device_bound_session_deferrals(&self) -> &BTreeMap<SessionKey, RefreshResult>;
    /// `device_bound_session_access_callback()`.
    fn device_bound_session_access_callback(&self) -> Rc<dyn Fn(&SessionAccess)>;
    /// `GetWeakPtr()`. The C++ type is `WeakPtr<URLRequest>`.
    fn get_weak_ptr(&self) -> Weak<dyn Any>;
    /// `net_log()`.
    fn net_log(&self) -> NetLogWithSource<'_>;
    /// `initiator()`.
    fn initiator(&self) -> Option<&Origin>;
    /// `context()`. The C++ type is `URLRequestContext`, which is not ported.
    fn context(&self) -> Option<&dyn Any>;
    /// `network_delegate()`. `None` when the request has no delegate.
    fn network_delegate(&self) -> Option<&dyn NetworkDelegateRef>;
    /// `site_for_cookies()`.
    fn site_for_cookies(&self) -> &SiteForCookies;
    /// `isolation_info()`.
    fn isolation_info(&self) -> &IsolationInfo;
    /// `force_main_frame_for_same_site_cookies()`.
    fn force_main_frame_for_same_site_cookies(&self) -> bool;
    /// `method()`.
    fn method(&self) -> &str;
    /// `ignore_unsafe_method_for_same_site_lax()`.
    fn ignore_unsafe_method_for_same_site_lax(&self) -> bool;
    /// `maybe_sent_cookies()`.
    fn maybe_sent_cookies(&self) -> &CookieAccessResultList;
    /// `device_bound_session_mode()`.
    fn device_bound_session_mode(&self) -> DeviceBoundSessionMode;
    /// `load_flags()`.
    fn load_flags(&self) -> i32;
    /// The URL of the request, as the request has it.
    fn url(&self) -> &GURL;
    /// The URL chain of the request, as the request has it.
    fn url_chain(&self) -> &[GURL];
}

/// `NormalizeUrl`: a `ws` or `wss` URL becomes `http` or `https`. Other URLs are
/// returned as they are.
fn normalize_url(url: &GURL) -> GURL {
    if url.scheme_is_ws_or_wss() {
        change_web_socket_scheme_to_http_scheme(&url_parse_s1::Url::default(), url)
    } else {
        url.clone()
    }
}

/// `DbscRequest`: a request with its URLs normalized for device bound sessions.
/// The accessors that do not normalize return what the request returns.
#[derive(Clone)]
pub struct DbscRequest<'a> {
    request: &'a dyn DbscRequestSource,
    // These cache the result of scheme rewriting. They are filled on first use,
    // as the C++ `mutable` fields are.
    normalized_url: std::cell::OnceCell<GURL>,
    normalized_url_chain: std::cell::OnceCell<Vec<GURL>>,
}

impl<'a> DbscRequest<'a> {
    /// `DbscRequest(URLRequest* request)`. The C++ `CHECK`s that `request` is not
    /// null. A Rust reference is never null.
    pub fn new(request: &'a dyn DbscRequestSource) -> Self {
        Self {
            request,
            normalized_url: std::cell::OnceCell::new(),
            normalized_url_chain: std::cell::OnceCell::new(),
        }
    }

    #[allow(clippy::mutable_key_type)]
    /// `device_bound_session_usage()`.
    pub fn device_bound_session_usage(&self) -> &BTreeMap<SessionKey, SessionUsage> {
        self.request.device_bound_session_usage()
    }

    /// `set_device_bound_session_usage(key, usage)`.
    pub fn set_device_bound_session_usage(&self, key: &SessionKey, usage: SessionUsage) {
        self.request.set_device_bound_session_usage(key, usage);
    }

    #[allow(clippy::mutable_key_type)]
    /// `device_bound_session_deferrals()`.
    pub fn device_bound_session_deferrals(&self) -> &BTreeMap<SessionKey, RefreshResult> {
        self.request.device_bound_session_deferrals()
    }

    /// `device_bound_session_access_callback()`.
    pub fn device_bound_session_access_callback(&self) -> Rc<dyn Fn(&SessionAccess)> {
        self.request.device_bound_session_access_callback()
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> Weak<dyn Any> {
        self.request.get_weak_ptr()
    }

    /// `net_log()`.
    pub fn net_log(&self) -> NetLogWithSource<'_> {
        self.request.net_log()
    }

    /// `initiator()`.
    pub fn initiator(&self) -> Option<&Origin> {
        self.request.initiator()
    }

    /// `context()`.
    pub fn context(&self) -> Option<&dyn Any> {
        self.request.context()
    }

    /// `network_delegate()`: `None` when the request has no delegate.
    pub fn network_delegate(&self) -> Option<&dyn NetworkDelegateRef> {
        self.request.network_delegate()
    }

    /// `ShouldForceIgnoreSiteForCookies()`: false when there is no network
    /// delegate.
    pub fn should_force_ignore_site_for_cookies(&self) -> bool {
        self.request
            .network_delegate()
            .is_some_and(|delegate| delegate.should_force_ignore_site_for_cookies(self.request))
    }

    /// `site_for_cookies()`.
    pub fn site_for_cookies(&self) -> &SiteForCookies {
        self.request.site_for_cookies()
    }

    /// `isolation_info()`.
    pub fn isolation_info(&self) -> &IsolationInfo {
        self.request.isolation_info()
    }

    /// `force_main_frame_for_same_site_cookies()`.
    pub fn force_main_frame_for_same_site_cookies(&self) -> bool {
        self.request.force_main_frame_for_same_site_cookies()
    }

    /// `method()`.
    pub fn method(&self) -> &str {
        self.request.method()
    }

    /// `ignore_unsafe_method_for_same_site_lax()`.
    pub fn ignore_unsafe_method_for_same_site_lax(&self) -> bool {
        self.request.ignore_unsafe_method_for_same_site_lax()
    }

    /// `maybe_sent_cookies()`.
    pub fn maybe_sent_cookies(&self) -> &CookieAccessResultList {
        self.request.maybe_sent_cookies()
    }

    /// `device_bound_session_mode()`.
    pub fn device_bound_session_mode(&self) -> DeviceBoundSessionMode {
        self.request.device_bound_session_mode()
    }

    /// `load_flags()`.
    pub fn load_flags(&self) -> i32 {
        self.request.load_flags()
    }

    /// `url()`: the URL with a WebSocket scheme rewritten to HTTP.
    pub fn url(&self) -> &GURL {
        self.normalized_url
            .get_or_init(|| normalize_url(self.request.url()))
    }

    /// `url_chain()`: each URL of the chain, normalized.
    pub fn url_chain(&self) -> &[GURL] {
        self.normalized_url_chain
            .get_or_init(|| self.request.url_chain().iter().map(normalize_url).collect())
    }

    /// `unnormalized_request()`: the request, with its URLs as they are. The C++
    /// returns the mutable pointer. Use the accessors where possible.
    pub fn unnormalized_request(&self) -> &'a dyn DbscRequestSource {
        self.request
    }
}
