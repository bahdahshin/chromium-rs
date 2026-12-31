// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/public/ntp_feed_content_fetcher.{h,cc}`.
//!
//! Differences from the C++:
//! - The constructor takes the same arguments as the C++ one. `PrefService*`
//!   is `services.prefs`, and `url_loader_factory` is the
//!   [`FeedLoaderFactory`]. The `FeedNetworkImpl` is made from them, as in the
//!   C++ constructor.
//! - `signin::IdentityManager` is the trait [`NtpIdentityManager`], which adds
//!   `GetPrimaryAccountInfo` to the calls of [`FeedIdentityManager`].
//! - The C++ member `feed_network_delegate_` is an `Rc`, because the
//!   `FeedNetworkImpl` keeps the delegate too.
//! - The C++ class has no fetch method in these files. The member
//!   `feed_network_` is used by the fetch methods, which are in other files.

use std::rc::Rc;

use components_feed_s1::feed_network::FeedNetwork;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s3::feed_feature_list::get_consent_level_needed_for_personalized_feed;
use components_signin_s5::account_info::CoreAccountInfo;
use components_signin_s6::types::AccountInfo;
use services_network_s20::feed_network_impl::{
    Delegate, FeedIdentityManager, FeedLoaderFactory, FeedNetworkImpl, FeedNetworkServices,
};
use url_s2::gurl::GURL;

/// The calls that the fetcher makes on `signin::IdentityManager`, besides
/// those of [`FeedIdentityManager`].
pub trait NtpIdentityManager: FeedIdentityManager {
    /// `IdentityManager::GetPrimaryAccountInfo(consent_level)`.
    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo;
}

/// `NtpFeedContentFetcher::Article`: semantic article info based on
/// `PrefetchMetadata`.
#[derive(Clone, Debug, Default)]
pub struct Article {
    pub title: String,
    pub publisher: String,
    pub url: GURL,
    pub thumbnail_url: GURL,
    pub favicon_url: GURL,
}

/// `NtpFeedContentFetcher::NetworkDelegate`: the `FeedNetworkImpl::Delegate`
/// of the NTP fetcher.
struct NetworkDelegate {
    /// `identity_manager_`. The C++ comment says that it outlives the fetcher.
    identity_manager: Rc<dyn NtpIdentityManager>,
}

impl NetworkDelegate {
    /// `NetworkDelegate(identity_manager)`.
    fn new(identity_manager: Rc<dyn NtpIdentityManager>) -> Self {
        Self { identity_manager }
    }
}

impl Delegate for NetworkDelegate {
    /// `GetLanguageTag()`. The C++ returns an empty string until the final
    /// implementation (crbug.com/40842320).
    fn get_language_tag(&self) -> String {
        String::new()
    }

    /// `GetAccountInfo()`.
    fn get_account_info(&self) -> AccountInfo {
        AccountInfo::from(
            self.identity_manager
                .get_primary_account_info(get_consent_level_needed_for_personalized_feed()),
        )
    }

    /// `IsOffline()`. The C++ returns false until the final implementation
    /// (crbug.com/40842320).
    fn is_offline(&self) -> bool {
        false
    }
}

/// `NtpFeedContentFetcher`: supports fetching feed content for the desktop NTP
/// module.
pub struct NtpFeedContentFetcher {
    /// `feed_network_`: the `FeedNetworkImpl` made by the constructor, or the
    /// network that [`Self::set_feed_network_for_testing`] set.
    feed_network: Box<dyn FeedNetwork>,
}

impl NtpFeedContentFetcher {
    /// `NtpFeedContentFetcher(identity_manager, url_loader_factory, api_key,
    /// pref_service)`. `services.prefs` is the `PrefService`.
    pub fn new(
        identity_manager: Rc<dyn NtpIdentityManager>,
        url_loader_factory: Rc<dyn FeedLoaderFactory>,
        api_key: &str,
        services: FeedNetworkServices,
    ) -> Self {
        let delegate: Rc<dyn Delegate> =
            Rc::new(NetworkDelegate::new(Rc::clone(&identity_manager)));
        let feed_identity_manager: Rc<dyn FeedIdentityManager> = identity_manager;
        let feed_network = FeedNetworkImpl::new(
            delegate,
            feed_identity_manager,
            api_key,
            url_loader_factory,
            services,
        );
        Self {
            feed_network: Box::new(feed_network),
        }
    }

    /// `SetFeedNetworkForTesting(feed_network)`: replaces the network.
    pub fn set_feed_network_for_testing(&mut self, feed_network: Box<dyn FeedNetwork>) {
        self.feed_network = feed_network;
    }
}
