// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cookies/cookie_store.h` and `.cc`.
//!
//! `CookieStore` is a trait. Its state, the cookie access delegate, is in
//! `CookieStoreBase`, which an implementation holds and returns from
//! `base()`. The `OnceCallback` and `RepeatingCallback` of C++ are boxed closures.
//!
//! `CookieChangeDispatcher` is the class of `net/cookies/cookie_change_dispatcher.h`,
//! which no crate has. Only the reference to it is needed here, so it is a
//! marker trait.

use net_base_s1::schemeful_site::SchemefulSite;
use net_cookies_s1::canonical_cookie::{CanonicalCookie, CookieAccessResultList, CookieList};
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::CookieAccessSemantics;
use net_cookies_s2::cookie_options::CookieOptions;
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use url_s2::gurl::GURL;

use crate::cookie_access_delegate::CookieAccessDelegate;
use crate::cookie_deletion_info::{CookieDeletionInfo, TimeRange};
use crate::cookie_partition_key_collection::CookiePartitionKeyCollection;

/// `CookieStore::GetCookieListCallback`: the included and the excluded cookies.
pub type GetCookieListCallback = Box<dyn FnOnce(&CookieAccessResultList, &CookieAccessResultList)>;
/// `CookieStore::GetAllCookiesCallback`.
pub type GetAllCookiesCallback = Box<dyn FnOnce(&CookieList)>;
/// `CookieStore::GetAllCookiesWithAccessSemanticsCallback`. The list of access
/// semantics has the same length as the cookie list.
pub type GetAllCookiesWithAccessSemanticsCallback =
    Box<dyn FnOnce(&CookieList, &[CookieAccessSemantics])>;
/// `CookieStore::SetCookiesCallback`.
pub type SetCookiesCallback = Box<dyn FnOnce(CookieAccessResult)>;
/// `CookieStore::DeleteCallback`: the number of cookies deleted.
pub type DeleteCallback = Box<dyn FnOnce(u32)>;
/// `CookieStore::DeletePredicate`.
pub type DeletePredicate = Box<dyn Fn(&CanonicalCookie) -> bool>;
/// `CookieStore::SetCookieableSchemesCallback`.
pub type SetCookieableSchemesCallback = Box<dyn FnOnce(bool)>;

/// `CookieChangeDispatcher`: the interface that observes changes to a store.
/// Its methods are not in any crate, so this trait has none.
pub trait CookieChangeDispatcher {}

/// The state that every `CookieStore` has.
#[derive(Default)]
pub struct CookieStoreBase {
    /// Decides which cookies have legacy or non-legacy access semantics. May be
    /// `None` until a delegate is set.
    cookie_access_delegate: Option<Box<dyn CookieAccessDelegate>>,
}

/// `CookieStore`: a store of cookies. The C++ constructor reads a feature to
/// assign the experiment group at start-up. This port does not read the feature
/// there, since the feature list is passed in explicitly.
pub trait CookieStore {
    /// The state of the store.
    fn base(&self) -> &CookieStoreBase;

    /// The state of the store, mutable.
    fn base_mut(&mut self) -> &mut CookieStoreBase;

    /// `SetCanonicalCookieAsync`: stores `cookie`, which must be canonical.
    /// `source_url` is the URL that sets it. `options` gives the context.
    /// `cookie_access_result` is the status of the cookie, if the caller has one.
    fn set_canonical_cookie_async(
        &mut self,
        cookie: Box<CanonicalCookie>,
        source_url: &GURL,
        options: &CookieOptions,
        callback: SetCookiesCallback,
        cookie_access_result: Option<CookieAccessResult>,
    );

    /// `SetUnsafeCanonicalCookieForTestAsync`: stores `cookie` without any of the
    /// usual checks. Only for tests.
    fn set_unsafe_canonical_cookie_for_test_async(
        &mut self,
        cookie: Box<CanonicalCookie>,
        callback: SetCookiesCallback,
    );

    /// `GetCookieListWithOptionsAsync`: the cookies for `url` and `options`,
    /// ordered by longest path, then by earliest creation date.
    fn get_cookie_list_with_options_async(
        &mut self,
        url: &GURL,
        options: &CookieOptions,
        cookie_partition_key_collection: &CookiePartitionKeyCollection,
        callback: GetCookieListCallback,
    );

    /// `GetAllCookiesAsync`: all the cookies, without marking them as accessed.
    fn get_all_cookies_async(&mut self, callback: GetAllCookiesCallback);

    /// `GetAllCookiesWithAccessSemanticsAsync`. By default every cookie has
    /// `CookieAccessSemantics::UNKNOWN`.
    fn get_all_cookies_with_access_semantics_async(
        &mut self,
        callback: GetAllCookiesWithAccessSemanticsCallback,
    ) {
        self.get_all_cookies_async(Box::new(move |cookies: &CookieList| {
            let semantics = vec![CookieAccessSemantics::Unknown; cookies.len()];
            callback(cookies, &semantics);
        }));
    }

    /// `DeleteCanonicalCookieAsync`: deletes `cookie`. `callback` gets 1 if a
    /// cookie was deleted, else 0.
    fn delete_canonical_cookie_async(&mut self, cookie: &CanonicalCookie, callback: DeleteCallback);

    /// `DeleteAllCreatedInTimeRangeAsync`.
    fn delete_all_created_in_time_range_async(
        &mut self,
        creation_range: &TimeRange,
        callback: DeleteCallback,
    );

    /// `DeleteAllMatchingInfoAsync`.
    fn delete_all_matching_info_async(
        &mut self,
        delete_info: CookieDeletionInfo,
        callback: DeleteCallback,
    );

    /// `DeleteSessionCookiesAsync`: deletes the cookies without an expiry date.
    fn delete_session_cookies_async(&mut self, callback: DeleteCallback);

    /// `DeleteMatchingCookiesAsync`: deletes the cookies where `predicate` is true.
    fn delete_matching_cookies_async(
        &mut self,
        predicate: DeletePredicate,
        callback: DeleteCallback,
    );

    /// `DeleteAllAsync`: deletes all the cookies in the store.
    fn delete_all_async(&mut self, callback: DeleteCallback) {
        self.delete_all_created_in_time_range_async(&TimeRange::default(), callback);
    }

    /// `FlushStore`: writes the store to disk, then runs `callback`.
    fn flush_store(&mut self, callback: Box<dyn FnOnce()>);

    /// `SetForceKeepSessionState`: keeps session cookies on shutdown, if the
    /// store saves them. Does nothing by default.
    fn set_force_keep_session_state(&mut self) {}

    /// `GetChangeDispatcher`: the observer of the changes to the store.
    fn get_change_dispatcher(&mut self) -> &mut dyn CookieChangeDispatcher;

    /// `SetCookieableSchemes`: replaces the schemes that cookies may use. Returns
    /// the result through `callback`, which is false if the store cannot change
    /// them.
    fn set_cookieable_schemes(
        &mut self,
        schemes: Vec<String>,
        callback: SetCookieableSchemesCallback,
    );

    /// `SetCookieAccessDelegate`: takes ownership of `delegate`.
    fn set_cookie_access_delegate(&mut self, delegate: Box<dyn CookieAccessDelegate>) {
        self.base_mut().cookie_access_delegate = Some(delegate);
    }

    /// `cookie_access_delegate()`: `None` if no delegate has been set.
    fn cookie_access_delegate(&self) -> Option<&dyn CookieAccessDelegate> {
        self.base().cookie_access_delegate.as_deref()
    }

    /// `SiteHasCookieInOtherPartition`: whether `site` has a cookie in another
    /// partition than `cookie_partition_key`. `None` if the cookies are not
    /// loaded yet. The default is `None`.
    fn site_has_cookie_in_other_partition(
        &self,
        _site: &SchemefulSite,
        _cookie_partition_key: &CookiePartitionKey,
    ) -> Option<bool> {
        None
    }

    /// `OnPreconnect`: called when a preconnect to `url` starts, so that its
    /// cookies can be loaded. Does nothing by default.
    fn on_preconnect(&mut self, _url: &GURL) {}
}
