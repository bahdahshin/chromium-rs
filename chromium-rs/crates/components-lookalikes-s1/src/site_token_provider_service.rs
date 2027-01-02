// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/site_token_provider/site_token_provider_service.{h,cc}`.
//!
//! The service caches the site tokens of the signed-in account, and refreshes
//! them on a timer. It is a keyed service, so the caller owns it, and calls
//! [`SiteTokenProviderService::shutdown`] where the C++ calls `Shutdown()`.
//!
//! The C++ service observes the `IdentityManager` itself. Here the caller
//! passes each primary account change to
//! [`SiteTokenProviderService::on_primary_account_changed`].
//!
//! The timer is a task of a [`TaskQueue`], so the refresh runs when the queue
//! runs it, and tests can advance it.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use components_endpoint_fetcher_s1::endpoint_fetcher::AccessTokenSource;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s9::primary_account_change_event::{
    PrimaryAccountChangeEvent, Type as PrimaryAccountChangeType,
};

use crate::features::{SITE_TOKEN_ALLOWLIST, SITE_TOKEN_REFRESH_INTERVAL};
use crate::site_token_provider::{
    normalize_domain, parse_allowlisted_domains, SiteTokenProvider, TokenMap,
};

/// The state that the timer and the provider callbacks use.
struct State {
    /// The tokens of the signed-in account, by normalized domain.
    token_cache: TokenMap,
    /// The refresh timer, while it is armed.
    refresh_timer: Option<TaskId>,
}

struct Inner<A: AccessTokenSource + 'static> {
    /// A weak reference to this object, for the timer.
    weak_self: Weak<Inner<A>>,
    provider: Box<dyn SiteTokenProvider>,
    /// `identity_manager_`. Null after [`SiteTokenProviderService::shutdown`].
    identity: RefCell<Option<Rc<A>>>,
    features: FeatureList,
    queue: TaskQueue,
    allowed_domains: BTreeSet<String>,
    state: RefCell<State>,
}

/// `SiteTokenProviderService`.
pub struct SiteTokenProviderService<A: AccessTokenSource + 'static> {
    inner: Rc<Inner<A>>,
}

/// `base::WeakPtr<SiteTokenProviderService>`.
pub struct WeakSiteTokenProviderService<A: AccessTokenSource + 'static> {
    inner: Weak<Inner<A>>,
}

impl<A: AccessTokenSource + 'static> Clone for WeakSiteTokenProviderService<A> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<A: AccessTokenSource + 'static> WeakSiteTokenProviderService<A> {
    /// The service, if it still exists.
    pub fn upgrade(&self) -> Option<SiteTokenProviderService<A>> {
        self.inner
            .upgrade()
            .map(|inner| SiteTokenProviderService { inner })
    }
}

impl<A: AccessTokenSource + 'static> SiteTokenProviderService<A> {
    /// Creates the service. It registers its callback with `provider` and
    /// fetches the tokens if an account is signed in.
    ///
    /// The allowed domains are read from `features` once, as the C++ constructor
    /// reads them.
    ///
    /// # Panics
    ///
    /// Panics if `identity` is not set, which the C++ `CHECK`s.
    pub fn new(
        identity: Rc<A>,
        provider: Box<dyn SiteTokenProvider>,
        features: FeatureList,
        queue: TaskQueue,
    ) -> Self {
        let allowed_domains =
            parse_allowlisted_domains(&SITE_TOKEN_ALLOWLIST.get_string(&features));
        let inner = Rc::new_cyclic(|weak_self: &Weak<Inner<A>>| Inner {
            weak_self: weak_self.clone(),
            provider,
            identity: RefCell::new(Some(identity)),
            features,
            queue,
            allowed_domains,
            state: RefCell::new(State {
                token_cache: TokenMap::new(),
                refresh_timer: None,
            }),
        });

        let weak = Rc::downgrade(&inner);
        inner
            .provider
            .set_token_update_callback(Rc::new(move |tokens| {
                if let Some(inner) = weak.upgrade() {
                    inner.on_tokens_updated(tokens);
                }
            }));

        let service = Self { inner };
        service.update_state();
        service
    }

    /// `Shutdown`: stops the timer, clears the cache, and forgets the identity.
    /// Later token updates and refreshes do nothing.
    pub fn shutdown(&self) {
        self.inner.cancel_refresh_timer();
        // The identity is released after the borrow ends, since dropping it may
        // run code.
        let identity = self.inner.identity.borrow_mut().take();
        drop(identity);
        self.inner.state.borrow_mut().token_cache.clear();
    }

    /// `UpdateState`: fetches fresh tokens and arms the next background refresh
    /// if signed in. Otherwise clears the cache and cancels the pending refresh.
    pub fn update_state(&self) {
        self.inner.update_state();
    }

    /// `GetTokenForDomain`: the token for `domain`, or "" if there is none.
    pub fn get_token_for_domain(&self, domain: &str) -> String {
        self.inner
            .state
            .borrow()
            .token_cache
            .get(&normalize_domain(domain))
            .cloned()
            .unwrap_or_default()
    }

    /// `IsDomainAllowlisted`: whether `domain` is in the allowlist for header
    /// injection.
    pub fn is_domain_allowlisted(&self, domain: &str) -> bool {
        self.inner
            .allowed_domains
            .contains(&normalize_domain(domain))
    }

    /// `HasAllowlistedDomains`: whether any domain is allowlisted.
    pub fn has_allowlisted_domains(&self) -> bool {
        !self.inner.allowed_domains.is_empty()
    }

    /// `SetTokenForTesting`: puts a token into the cache.
    pub fn set_token_for_testing(&self, domain: &str, token: String) {
        self.inner
            .state
            .borrow_mut()
            .token_cache
            .insert(normalize_domain(domain), token);
    }

    /// `GetWeakPtr`.
    pub fn get_weak_ptr(&self) -> WeakSiteTokenProviderService<A> {
        WeakSiteTokenProviderService {
            inner: Rc::downgrade(&self.inner),
        }
    }

    /// `OnPrimaryAccountChanged`: called with each change of the primary account
    /// of the identity.
    pub fn on_primary_account_changed(&self, event_details: &PrimaryAccountChangeEvent) {
        match event_details.get_event_type_for(ConsentLevel::Signin) {
            PrimaryAccountChangeType::Set => {
                // Don't serve the old account's tokens while the new ones are
                // fetched.
                self.inner.state.borrow_mut().token_cache.clear();
                self.update_state();
            }
            PrimaryAccountChangeType::Cleared => {
                // Stops the refresh timer and clears the cache.
                self.update_state();
            }
            PrimaryAccountChangeType::None => {}
        }
    }
}

impl<A: AccessTokenSource + 'static> Inner<A> {
    /// Returns the identity while it is set and an account is signed in.
    fn signed_in_identity(&self) -> Option<Rc<A>> {
        let identity = self.identity.borrow().clone()?;
        identity
            .has_primary_account(ConsentLevel::Signin)
            .then_some(identity)
    }

    fn update_state(&self) {
        self.cancel_refresh_timer();

        if self.signed_in_identity().is_none() {
            self.state.borrow_mut().token_cache.clear();
            return;
        }

        // No borrow is held here: the provider may call back synchronously.
        self.provider.update_state();
        self.schedule_next_refresh();
    }

    /// `OnTokensUpdated`.
    fn on_tokens_updated(&self, tokens: Option<TokenMap>) {
        let Some(tokens) = tokens else {
            return;
        };
        if self.signed_in_identity().is_none() {
            return;
        }

        let mut state = self.state.borrow_mut();
        state.token_cache.clear();
        for (domain, token) in tokens {
            state.token_cache.insert(normalize_domain(&domain), token);
        }
    }

    /// `ScheduleNextRefresh`.
    fn schedule_next_refresh(&self) {
        let interval = SITE_TOKEN_REFRESH_INTERVAL.get(&self.features);
        if interval <= TimeDelta::ZERO {
            return;
        }
        let weak = self.weak_self.clone();
        let id = self.queue.post_delayed(interval, move || {
            if let Some(inner) = weak.upgrade() {
                inner.refresh_from_timer();
            }
        });
        self.state.borrow_mut().refresh_timer = Some(id);
    }

    /// The refresh that the timer runs. The timer is not armed by it, which
    /// the next [`Inner::update_state`] does.
    fn refresh_from_timer(&self) {
        self.state.borrow_mut().refresh_timer = None;
        self.update_state();
    }

    fn cancel_refresh_timer(&self) {
        let timer = self.state.borrow_mut().refresh_timer.take();
        if let Some(id) = timer {
            self.queue.cancel(id);
        }
    }
}

#[cfg(test)]
mod tests;
