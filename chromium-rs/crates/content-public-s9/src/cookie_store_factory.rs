// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/cookie_store_factory.h`.
//!
//! `CreateCookieStore` is implemented in `content/browser`, which is in no
//! slice. It is a trait here, and the `CreateCookieStore` of the C++ is its
//! method `create_cookie_store`.

use std::path::PathBuf;
use std::rc::Rc;

use net_disk_cache_s2::cookie_store::CookieStore;
use net_extras_s1::cookie_crypto_delegate::CookieCryptoDelegate;
use net_log_s1::net_log::NetLog;

/// `content::CookieStoreConfig`.
///
/// `client_task_runner` and `background_task_runner` are `SequencedTaskRunner`s,
/// which `chromium-base` has in `task`; the factory reads them as opaque handles.
pub struct CookieStoreConfig<T> {
    pub path: PathBuf,
    pub restore_old_session_cookies: bool,
    pub persist_session_cookies: bool,
    pub crypto_delegate: Option<Box<dyn CookieCryptoDelegate>>,
    pub client_task_runner: Option<Rc<T>>,
    pub background_task_runner: Option<Rc<T>>,
    /// The URL schemes that the store accepts, as `std::vector<std::string>`.
    pub cookieable_schemes: Vec<String>,
}

impl<T> CookieStoreConfig<T> {
    /// The C++ constructor with a path and the two session flags. The
    /// delegate and the task runners are unset, and the list of schemes is
    /// empty, as in C++.
    pub fn new(
        path: PathBuf,
        restore_old_session_cookies: bool,
        persist_session_cookies: bool,
    ) -> Self {
        Self {
            path,
            restore_old_session_cookies,
            persist_session_cookies,
            crypto_delegate: None,
            client_task_runner: None,
            background_task_runner: None,
            cookieable_schemes: Vec::new(),
        }
    }
}

impl<T> Default for CookieStoreConfig<T> {
    /// `CookieStoreConfig()`: an empty path and both flags false.
    fn default() -> Self {
        Self::new(PathBuf::new(), false, false)
    }
}

/// The function `content::CreateCookieStore`, which the embedder implements.
pub trait CookieStoreFactory<T> {
    fn create_cookie_store(
        &self,
        config: CookieStoreConfig<T>,
        net_log: Option<&NetLog>,
    ) -> Box<dyn CookieStore>;
}
