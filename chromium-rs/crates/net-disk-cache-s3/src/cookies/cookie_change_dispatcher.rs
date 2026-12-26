// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cookies/cookie_change_dispatcher.{h,cc}`: the change events of
//! the cookie store, and the subscriptions that observe them.

use std::rc::Rc;

use net_cookies_s1::canonical_cookie::CanonicalCookie;
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::CookieEffectiveSameSite;
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use url_s2::gurl::GURL;

/// `CookieChangeCause`: why a cookie changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CookieChangeCause {
    /// The cookie was inserted.
    Inserted,
    /// The cookie was deleted directly by a consumer's action.
    #[default]
    Explicit,
    /// The cookie was deleted, but no more details are known.
    UnknownDeletion,
    /// The cookie was automatically removed due to an insert operation that
    /// overwrote it.
    Overwrite,
    /// The cookie was automatically removed as it expired.
    Expired,
    /// The cookie was automatically evicted during garbage collection.
    Evicted,
    /// The cookie was overwritten with an already-expired expiration date.
    ExpiredOverwrite,
    /// The newly inserted cookie overwrote a cookie but did not result in any
    /// change.
    InsertedNoChangeOverwrite,
    /// The newly inserted cookie overwrote a cookie but did not result in any
    /// value change, but it is web observable (for example, the expiry changed).
    InsertedNoValueChangeOverwrite,
}

impl CookieChangeCause {
    /// `kMaxValue`: the last value of the enum.
    pub const MAX_VALUE: CookieChangeCause = CookieChangeCause::InsertedNoValueChangeOverwrite;
}

/// `CookieChangeInfo`: a cookie that changed, and why.
#[derive(Clone, Debug, Default)]
pub struct CookieChangeInfo {
    /// The cookie that changed.
    pub cookie: CanonicalCookie,
    /// The access result of the cookie at the time of the change.
    pub access_result: CookieAccessResult,
    /// The reason for the change.
    pub cause: CookieChangeCause,
}

impl CookieChangeInfo {
    /// `CookieChangeInfo(cookie, access_result, cause)`.
    ///
    /// The access result must include the cookie, which is checked in debug
    /// builds. A deletion must have an undefined effective same-site value.
    pub fn new(
        cookie: CanonicalCookie,
        access_result: CookieAccessResult,
        cause: CookieChangeCause,
    ) -> Self {
        debug_assert!(access_result.status.is_include());
        if cookie_change_cause_is_deletion(cause) {
            debug_assert_eq!(
                access_result.effective_same_site,
                CookieEffectiveSameSite::Undefined
            );
        }
        Self {
            cookie,
            access_result,
            cause,
        }
    }
}

/// `CookieChangeCauseToString(cause)`: the name of the cause, for logs.
pub fn cookie_change_cause_to_string(cause: CookieChangeCause) -> &'static str {
    match cause {
        CookieChangeCause::Inserted => "inserted",
        CookieChangeCause::Explicit => "explicit",
        CookieChangeCause::UnknownDeletion => "unknown",
        CookieChangeCause::Overwrite => "overwrite",
        CookieChangeCause::Expired => "expired",
        CookieChangeCause::Evicted => "evicted",
        CookieChangeCause::ExpiredOverwrite => "expired_overwrite",
        CookieChangeCause::InsertedNoChangeOverwrite => "inserted_no_change_overwrite",
        CookieChangeCause::InsertedNoValueChangeOverwrite => "inserted_no_value_change_overwrite",
    }
}

/// `CookieChangeCauseIsDeletion(cause)`: true if the cause removed a cookie.
pub fn cookie_change_cause_is_deletion(cause: CookieChangeCause) -> bool {
    match cause {
        CookieChangeCause::Inserted
        | CookieChangeCause::InsertedNoChangeOverwrite
        | CookieChangeCause::InsertedNoValueChangeOverwrite => false,
        CookieChangeCause::Expired
        | CookieChangeCause::ExpiredOverwrite
        | CookieChangeCause::Explicit
        | CookieChangeCause::Evicted
        | CookieChangeCause::Overwrite
        | CookieChangeCause::UnknownDeletion => true,
    }
}

/// `CookieChangeCallback`: `base::RepeatingCallback<void(const CookieChangeInfo&)>`.
/// It can be called many times, so it is shared.
pub type CookieChangeCallback = Rc<dyn Fn(&CookieChangeInfo)>;

/// `CookieChangeSubscription`: a subscription to cookie changes. The
/// subscription stays active while the caller holds it, and dropping it ends
/// the subscription, as the C++ destructor does.
pub trait CookieChangeSubscription {}

/// `CookieChangeDispatcher`: subscribes to cookie changes.
pub trait CookieChangeDispatcher {
    /// `AddCallbackForCookie(url, name, cookie_partition_key, callback)`:
    /// observes the changes to the cookies named `name` that would be sent in a
    /// request to `url`.
    ///
    /// If `cookie_partition_key` is `None`, the changes to partitioned cookies
    /// are ignored. Otherwise only the partitioned cookies with the same key are
    /// observed. Unpartitioned cookies are not affected by the key.
    #[must_use]
    fn add_callback_for_cookie(
        &mut self,
        url: &GURL,
        name: &str,
        cookie_partition_key: Option<&CookiePartitionKey>,
        callback: CookieChangeCallback,
    ) -> Box<dyn CookieChangeSubscription>;

    /// `AddCallbackForUrl(url, cookie_partition_key, callback)`: observes the
    /// changes to the cookies that would be sent for a request to `url`. The
    /// partition key works as in [`CookieChangeDispatcher::add_callback_for_cookie`].
    #[must_use]
    fn add_callback_for_url(
        &mut self,
        url: &GURL,
        cookie_partition_key: Option<&CookiePartitionKey>,
        callback: CookieChangeCallback,
    ) -> Box<dyn CookieChangeSubscription>;

    /// `AddCallbackForAllChanges(callback)`: observes all the changes of the
    /// cookie store. The callback does not observe some bookkeeping changes.
    /// Partitioned cookies are not supported yet.
    #[must_use]
    fn add_callback_for_all_changes(
        &mut self,
        callback: CookieChangeCallback,
    ) -> Box<dyn CookieChangeSubscription>;
}
