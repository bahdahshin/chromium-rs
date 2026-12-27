// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cookies/cookie_monster_change_dispatcher.{h,cc}`: the
//! `CookieChangeDispatcher` that the cookie monster uses. It keeps the
//! subscriptions in two levels of maps, by the domain key and then by the name
//! key, and calls each interested callback when a cookie changes.
//!
//! The C++ class reads the cookie access delegate from the `CookieMonster`, and
//! the registry and request filter of `CookieMonster` and `cookie_util`. Those
//! are in no crate, so they are taken through [`DispatchContext`]. The
//! dispatcher holds it in place of the `CookieMonster` pointer.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::observers::CallbackList;
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use net_disk_cache_s2::cookie_access_delegate::CookieAccessDelegate;
use net_disk_cache_s2::cookie_partition_key_collection::CookiePartitionKeyCollection;
use net_disk_cache_s3::cookies::cookie_change_dispatcher::{
    CookieChangeCallback, CookieChangeDispatcher, CookieChangeInfo, CookieChangeSubscription,
};
use url_s2::gurl::GURL;

/// `kGlobalDomainKey` and `kGlobalNameKey`: a key that means "no filtering". The
/// C++ uses a string that holds one NUL byte, and so does this port. Real domain
/// and cookie name keys never hold it.
const GLOBAL_KEY: &str = "\0";

/// `CookieMonsterChangeDispatcher::CookieChangeCallbackList`:
/// `base::RepeatingCallbackList<void(const CookieChangeInfo&)>`.
pub type CookieChangeCallbackList = CallbackList<CookieChangeInfo>;

/// The services that the C++ dispatcher gets from its `CookieMonster` and from
/// the cookie code.
pub trait DispatchContext {
    /// `DomainKey(const std::string&)`: the eTLD+1 of `domain`, with private
    /// registries included. Returns the empty string if there is none.
    fn domain_key_for_domain(&self, domain: &str) -> String;

    /// `DomainKey(const GURL&)`: the eTLD+1 of the host of `url`, with private
    /// registries included.
    fn domain_key_for_url(&self, url: &GURL) -> String;

    /// `CookieMonster::cookie_access_delegate()`.
    fn cookie_access_delegate(&self) -> Option<&dyn CookieAccessDelegate>;

    /// `cookie.IncludeForRequestURL(url, CookieOptions::MakeAllInclusive(),
    /// CookieAccessParams{...})` for the cookie of `change`, with the access and
    /// scope semantics of `change`. Returns true if the status is an inclusion.
    fn includes_for_request_url(
        &self,
        change: &CookieChangeInfo,
        url: &GURL,
        delegate_treats_url_as_trustworthy: bool,
    ) -> bool;
}

/// `NameKey(std::string)`: the key in a name map for a cookie name.
///
/// # Panics
///
/// Debug builds panic if `name` is the global key (`DCHECK_NE`).
pub fn name_key(name: &str) -> String {
    debug_assert_ne!(name, GLOBAL_KEY);
    name.to_owned()
}

/// The state that subscriptions are linked in. It is shared with each
/// subscription through a weak pointer, so that a subscription can unlink itself.
#[derive(Default)]
struct State {
    /// Buckets subscriptions by domain key, then by name key.
    ///
    /// The map keys are the eTLD+1 of cookie domains. Cookies are either
    /// host-locked, or visible to all the subdomains of a domain. A cookie's scope
    /// cannot exceed eTLD+1, so the lookup stops there.
    cookie_domain_map: BTreeMap<String, BTreeMap<String, Vec<Rc<SubscriptionCore>>>>,
}

/// The state of one subscription that the maps hold. The [`Subscription`] that the
/// caller owns holds the same `Rc`.
struct SubscriptionCore {
    /// The lookup key in the domain map. [`GLOBAL_KEY`] means no domain filtering.
    domain_key: String,
    /// The lookup key in the name map. [`GLOBAL_KEY`] means no name filtering.
    name_key: String,
    /// Empty means no URL-based filtering.
    url: GURL,
    cookie_partition_key_collection: CookiePartitionKeyCollection,
    callback: CookieChangeCallback,
}

impl SubscriptionCore {
    /// `Subscription::DispatchChange`. Calls the callback if the listener is
    /// interested in the change.
    fn dispatch_change(
        &self,
        change: &CookieChangeInfo,
        cookie_access_delegate: Option<&dyn CookieAccessDelegate>,
        context: &dyn DispatchContext,
    ) {
        let cookie = &change.cookie;

        // The CookieOptions are hard-coded for now. Future APIs may set other
        // options. For example, JavaScript observers will not see HTTP-only
        // changes.
        if !self.url.is_empty() {
            let delegate_treats_url_as_trustworthy = cookie_access_delegate
                .is_some_and(|delegate| delegate.should_treat_url_as_trustworthy(&self.url));
            if !context.includes_for_request_url(
                change,
                &self.url,
                delegate_treats_url_as_trustworthy,
            ) {
                return;
            }
        }

        let collection = &self.cookie_partition_key_collection;
        if !collection.contains_all_keys() {
            if collection.partition_keys().is_empty() {
                if cookie.is_partitioned() {
                    return;
                }
            } else {
                debug_assert_eq!(1, collection.partition_keys().len());
                let key: Option<&CookiePartitionKey> = collection.partition_keys().iter().next();
                if CookiePartitionKey::has_nonce(key) && !cookie.is_partitioned() {
                    return;
                }
                if cookie.is_partitioned() && key != cookie.partition_key() {
                    return;
                }
            }
        }

        self.do_dispatch_change(change);
    }

    /// `DoDispatchChange`: `callback_.Run(change)`.
    fn do_dispatch_change(&self, change: &CookieChangeInfo) {
        (self.callback)(change);
    }
}

/// A subscription to cookie changes. It is returned by the `AddCallback*`
/// functions. Dropping it ends the subscription.
pub struct Subscription {
    change_dispatcher: Weak<RefCell<State>>,
    core: Rc<SubscriptionCore>,
}

impl Subscription {
    /// `Subscription::domain_key`: the lookup key in the domain map. The global
    /// key means no domain filtering.
    pub fn domain_key(&self) -> &str {
        &self.core.domain_key
    }

    /// `Subscription::name_key`: the lookup key in the name map. The global key
    /// means no name filtering.
    pub fn name_key(&self) -> &str {
        &self.core.name_key
    }
}

impl CookieChangeSubscription for Subscription {}

impl Drop for Subscription {
    /// `~Subscription`: unlinks the subscription from its dispatcher, if the
    /// dispatcher still exists.
    ///
    /// # Panics
    ///
    /// Panics if the subscription is not in the maps (`CHECK`).
    fn drop(&mut self) {
        let Some(state) = self.change_dispatcher.upgrade() else {
            return;
        };
        let mut state = state.borrow_mut();
        unlink_subscription(&mut state, &self.core);
    }
}

/// `UnlinkSubscription`. Removes the subscription from the maps, and removes its
/// name and domain buckets when they are empty.
///
/// # Panics
///
/// Panics if the subscription's buckets are not in the maps (`CHECK`).
fn unlink_subscription(state: &mut State, core: &Rc<SubscriptionCore>) {
    let domain_key = core.domain_key.as_str();
    let name_key = core.name_key.as_str();

    let name_map = state
        .cookie_domain_map
        .get_mut(domain_key)
        .expect("subscription domain bucket must exist");
    let subscription_list = name_map
        .get_mut(name_key)
        .expect("subscription name bucket must exist");
    if let Some(position) = subscription_list.iter().position(|c| Rc::ptr_eq(c, core)) {
        subscription_list.remove(position);
    }
    if !subscription_list.is_empty() {
        return;
    }

    name_map.remove(name_key);
    if !name_map.is_empty() {
        return;
    }

    state.cookie_domain_map.remove(domain_key);
}

/// `CookieMonsterChangeDispatcher`.
pub struct CookieMonsterChangeDispatcher {
    context: Rc<dyn DispatchContext>,
    state: Rc<RefCell<State>>,
}

impl CookieMonsterChangeDispatcher {
    /// `CookieMonsterChangeDispatcher(const CookieMonster*)`. The `context` stands
    /// in for the cookie monster, and must outlive the dispatcher's use of it.
    pub fn new(context: Rc<dyn DispatchContext>) -> Self {
        Self {
            context,
            state: Rc::new(RefCell::new(State::default())),
        }
    }

    /// `CookieMonsterChangeDispatcher::DomainKey(const std::string&)`.
    pub fn domain_key(&self, domain: &str) -> String {
        let domain_key = self.context.domain_key_for_domain(domain);
        debug_assert_ne!(domain_key, GLOBAL_KEY);
        domain_key
    }

    /// `CookieMonsterChangeDispatcher::DomainKey(const GURL&)`.
    pub fn domain_key_for_url(&self, url: &GURL) -> String {
        let domain_key = self.context.domain_key_for_url(url);
        debug_assert_ne!(domain_key, GLOBAL_KEY);
        domain_key
    }

    /// `DispatchChange`. Calls the interested callbacks for `change`. If
    /// `notify_global_hooks` is true, also calls the subscriptions to all changes.
    ///
    /// The callbacks run with no borrow of the maps held, so a callback may add or
    /// remove subscriptions.
    pub fn dispatch_change(&self, change: &CookieChangeInfo, notify_global_hooks: bool) {
        self.dispatch_change_to_domain_key(change, &self.domain_key(change.cookie.domain()));
        if notify_global_hooks {
            self.dispatch_change_to_domain_key(change, GLOBAL_KEY);
        }
    }

    /// `DispatchChangeToDomainKey`.
    fn dispatch_change_to_domain_key(&self, change: &CookieChangeInfo, domain_key: &str) {
        let has_domain = self
            .state
            .borrow()
            .cookie_domain_map
            .contains_key(domain_key);
        if !has_domain {
            return;
        }

        let name_key = name_key(change.cookie.name());
        self.dispatch_change_to_name_key(change, domain_key, &name_key);
        self.dispatch_change_to_name_key(change, domain_key, GLOBAL_KEY);
    }

    /// `DispatchChangeToNameKey`. Calls each subscription in the bucket, in the
    /// order that they were added.
    ///
    /// The map is borrowed only to read the next subscription. A callback that
    /// adds a subscription to this bucket is therefore called too, as with the
    /// C++ linked list. If a callback removes its own subscription, the walk goes
    /// on with the one that followed it.
    fn dispatch_change_to_name_key(
        &self,
        change: &CookieChangeInfo,
        domain_key: &str,
        name_key: &str,
    ) {
        let cookie_access_delegate = self.context.cookie_access_delegate();
        let mut index = 0;
        loop {
            let core = {
                let state = self.state.borrow();
                let Some(list) = state
                    .cookie_domain_map
                    .get(domain_key)
                    .and_then(|name_map| name_map.get(name_key))
                else {
                    return;
                };
                match list.get(index) {
                    Some(core) => Rc::clone(core),
                    None => return,
                }
            };

            core.dispatch_change(change, cookie_access_delegate, self.context.as_ref());

            // Continue after this subscription. If it was removed, the one that
            // followed it is now at the same index.
            let state = self.state.borrow();
            let Some(list) = state
                .cookie_domain_map
                .get(domain_key)
                .and_then(|name_map| name_map.get(name_key))
            else {
                return;
            };
            if list.get(index).is_some_and(|c| Rc::ptr_eq(c, &core)) {
                index += 1;
            } else if let Some(position) = list.iter().position(|c| Rc::ptr_eq(c, &core)) {
                index = position + 1;
            }
        }
    }

    /// `LinkSubscription`. Inserts the subscription into the maps. Subscriptions
    /// are appended, so they are called in the order they were added.
    fn link_subscription(&self, core: &Rc<SubscriptionCore>) {
        let mut state = self.state.borrow_mut();
        state
            .cookie_domain_map
            .entry(core.domain_key.clone())
            .or_default()
            .entry(core.name_key.clone())
            .or_default()
            .push(Rc::clone(core));
    }

    /// Makes a subscription, linked into the maps, and returns it as a trait
    /// object.
    fn make_subscription(&self, core: SubscriptionCore) -> Box<dyn CookieChangeSubscription> {
        let core = Rc::new(core);
        self.link_subscription(&core);
        Box::new(Subscription {
            change_dispatcher: Rc::downgrade(&self.state),
            core,
        })
    }
}

impl CookieChangeDispatcher for CookieMonsterChangeDispatcher {
    /// `AddCallbackForCookie`: observes the changes to the cookies named `name`
    /// that would be sent with a request to `url`.
    fn add_callback_for_cookie(
        &mut self,
        url: &GURL,
        name: &str,
        cookie_partition_key: Option<&CookiePartitionKey>,
        callback: CookieChangeCallback,
    ) -> Box<dyn CookieChangeSubscription> {
        self.make_subscription(SubscriptionCore {
            domain_key: self.domain_key_for_url(url),
            name_key: name_key(name),
            url: url.clone(),
            cookie_partition_key_collection: CookiePartitionKeyCollection::from_optional_key(
                cookie_partition_key.cloned(),
            ),
            callback,
        })
    }

    /// `AddCallbackForUrl`: observes the changes to the cookies that would be sent
    /// with a request to `url`, for any name.
    fn add_callback_for_url(
        &mut self,
        url: &GURL,
        cookie_partition_key: Option<&CookiePartitionKey>,
        callback: CookieChangeCallback,
    ) -> Box<dyn CookieChangeSubscription> {
        self.make_subscription(SubscriptionCore {
            domain_key: self.domain_key_for_url(url),
            name_key: GLOBAL_KEY.to_owned(),
            url: url.clone(),
            cookie_partition_key_collection: CookiePartitionKeyCollection::from_optional_key(
                cookie_partition_key.cloned(),
            ),
            callback,
        })
    }

    /// `AddCallbackForAllChanges`: observes all the changes of the cookie store.
    fn add_callback_for_all_changes(
        &mut self,
        callback: CookieChangeCallback,
    ) -> Box<dyn CookieChangeSubscription> {
        self.make_subscription(SubscriptionCore {
            domain_key: GLOBAL_KEY.to_owned(),
            name_key: GLOBAL_KEY.to_owned(),
            url: GURL::default(),
            cookie_partition_key_collection: CookiePartitionKeyCollection::contains_all(),
            callback,
        })
    }
}
