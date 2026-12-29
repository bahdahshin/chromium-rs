// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/signin_client.{h,cc}`: the interface
//! through which signin code reaches the embedder (cookies, network, prefs and
//! so on).
//!
//! `SigninClient` is a trait. Each C++ pure virtual method that returns an
//! object of a type that no crate has becomes an associated type. Methods with
//! a default body in C++ have the same default body here. The C++ member
//! `is_clear_primary_account_allowed_for_testing_` is held by
//! [`SigninClientState`], which an implementation returns from [`SigninClient::state`].

use components_feature_engagement_s1::keyed_service::KeyedService;
use components_signin_s2::signin_metrics::ProfileSignout;
use google_apis_gaia_s1::gaia_id::GaiaId;
use std::rc::Weak;

/// `SigninClient::SignoutDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignoutDecision {
    /// `ALLOW`: sign-out may continue.
    Allow,
    /// `CLEAR_PRIMARY_ACCOUNT_DISALLOWED`: the primary account must not be
    /// cleared.
    ClearPrimaryAccountDisallowed,
}

/// The data member of `SigninClient`:
/// `std::optional<SignoutDecision> is_clear_primary_account_allowed_for_testing_`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SigninClientState {
    is_clear_primary_account_allowed_for_testing: Option<SignoutDecision>,
}

impl SigninClientState {
    /// `set_is_clear_primary_account_allowed_for_testing`.
    pub fn set_is_clear_primary_account_allowed_for_testing(&mut self, value: SignoutDecision) {
        self.is_clear_primary_account_allowed_for_testing = Some(value);
    }

    /// The value set for testing, or `None` when it is not set.
    pub fn is_clear_primary_account_allowed_for_testing_value(&self) -> Option<SignoutDecision> {
        self.is_clear_primary_account_allowed_for_testing
    }
}

/// `SigninClient`, the embedder interface of the signin code.
///
/// The associated types stand for the C++ types that no crate has yet:
/// preferences, the network and cookie interfaces, the Gaia auth fetcher, the
/// release channel, the OAuth consumer, the bound session multilogin delegate
/// and the primary account change event.
pub trait SigninClient: KeyedService {
    /// `PrefService`.
    type PrefService: ?Sized;
    /// `network::SharedURLLoaderFactory`.
    type UrlLoaderFactory: ?Sized;
    /// `network::mojom::CookieManager`.
    type CookieManager: ?Sized;
    /// `network::mojom::NetworkContext`.
    type NetworkContext: ?Sized;
    /// `network::mojom::DeviceBoundSessionManager`.
    type DeviceBoundSessionManager: ?Sized;
    /// `GaiaAuthFetcher`.
    type GaiaAuthFetcher: ?Sized;
    /// `version_info::Channel`.
    type Channel;
    /// `signin::OAuthConsumer`.
    type OAuthConsumer;
    /// `signin::BoundSessionOAuthMultiLoginDelegate`.
    type BoundSessionOAuthMultiLoginDelegate: ?Sized;
    /// `signin::PrimaryAccountChangeEvent`.
    type PrimaryAccountChangeEvent;
    /// `GaiaAuthConsumer`.
    type GaiaAuthConsumer: ?Sized;
    /// `gaia::GaiaSource`: the source that the Gaia auth fetcher reports.
    type GaiaSource;
    /// `content_settings::Observer`. The client keeps a weak reference, since
    /// the C++ keeps a raw pointer that the observer's owner removes.
    type ContentSettingsObserver: ?Sized;
    /// `signin::OAuthConsumerId`.
    type OAuthConsumerId: Copy;

    /// The state of the base class, held by the implementation.
    fn state(&self) -> &SigninClientState;

    /// `SigninClient::DoFinalInit`.
    fn do_final_init(&mut self);

    /// `SigninClient::GetPrefs`.
    fn get_prefs(&self) -> &Self::PrefService;

    /// `SigninClient::GetURLLoaderFactory`.
    fn get_url_loader_factory(&self) -> &Self::UrlLoaderFactory;

    /// `SigninClient::GetCookieManager`.
    fn get_cookie_manager(&self) -> &Self::CookieManager;

    /// `SigninClient::GetDeviceBoundSessionManager`. C++ returns `nullptr` by
    /// default.
    fn get_device_bound_session_manager(&self) -> Option<&Self::DeviceBoundSessionManager> {
        None
    }

    /// `SigninClient::GetNetworkContext`.
    fn get_network_context(&self) -> &Self::NetworkContext;

    /// `SigninClient::IsClearPrimaryAccountAllowed`: true unless the testing
    /// value disallows it. The default is to allow.
    fn is_clear_primary_account_allowed(&self) -> bool {
        self.state()
            .is_clear_primary_account_allowed_for_testing_value()
            .unwrap_or(SignoutDecision::Allow)
            == SignoutDecision::Allow
    }

    /// `SigninClient::is_clear_primary_account_allowed_for_testing`.
    fn is_clear_primary_account_allowed_for_testing(&self) -> bool {
        self.state()
            .is_clear_primary_account_allowed_for_testing_value()
            == Some(SignoutDecision::Allow)
    }

    /// `SigninClient::PreSignOut`. The default allows sign-out, or gives the
    /// testing value, and runs the callback at once.
    fn pre_sign_out(
        &self,
        on_signout_decision_reached: Box<dyn FnOnce(SignoutDecision) + '_>,
        signout_source_metric: ProfileSignout,
    ) {
        let _ = signout_source_metric;
        on_signout_decision_reached(
            self.state()
                .is_clear_primary_account_allowed_for_testing_value()
                .unwrap_or(SignoutDecision::Allow),
        );
    }

    /// `SigninClient::AreSigninCookiesAllowed`.
    fn are_signin_cookies_allowed(&self) -> bool;

    /// `SigninClient::AreSigninCookiesDeletedOnExit`.
    fn are_signin_cookies_deleted_on_exit(&self) -> bool;

    /// `SigninClient::AreNetworkCallsDelayed`.
    fn are_network_calls_delayed(&self) -> bool;

    /// `SigninClient::DelayNetworkCall`.
    fn delay_network_call(&mut self, callback: Box<dyn FnOnce()>);

    /// `SigninClient::CreateGaiaAuthFetcher`.
    fn create_gaia_auth_fetcher(
        &self,
        consumer: &Self::GaiaAuthConsumer,
        source: Self::GaiaSource,
    ) -> Box<Self::GaiaAuthFetcher>;

    /// `SigninClient::AddContentSettingsObserver`.
    fn add_content_settings_observer(&mut self, observer: Weak<Self::ContentSettingsObserver>);

    /// `SigninClient::RemoveContentSettingsObserver`.
    fn remove_content_settings_observer(&mut self, observer: &Weak<Self::ContentSettingsObserver>);

    /// `SigninClient::GetClientChannel`.
    fn get_client_channel(&self) -> Self::Channel;

    /// `SigninClient::OnPrimaryAccountChanged`.
    fn on_primary_account_changed(&mut self, event_details: Self::PrimaryAccountChangeEvent);

    /// `SigninClient::CreateBoundSessionOAuthMultiloginDelegate`. C++ returns
    /// `nullptr` by default.
    fn create_bound_session_oauth_multilogin_delegate(
        &self,
    ) -> Option<Box<Self::BoundSessionOAuthMultiLoginDelegate>> {
        None
    }

    /// `SigninClient::GetOAuthConsumerFromId`.
    fn get_oauth_consumer_from_id(
        &self,
        oauth_consumer_id: Self::OAuthConsumerId,
    ) -> Self::OAuthConsumer;

    /// `SigninClient::IsAccountSignedInOnOtherProfile`. The default is false.
    fn is_account_signed_in_on_other_profile(&self, gaia_id: &GaiaId) -> bool {
        let _ = gaia_id;
        false
    }
}

/// `base::ScopedObservationTraits<SigninClient, content_settings::Observer>::AddObserver`.
pub fn scoped_observation_add_observer<C: SigninClient + ?Sized>(
    source: &mut C,
    observer: Weak<C::ContentSettingsObserver>,
) {
    source.add_content_settings_observer(observer);
}

/// `base::ScopedObservationTraits<SigninClient, content_settings::Observer>::RemoveObserver`.
pub fn scoped_observation_remove_observer<C: SigninClient + ?Sized>(
    source: &mut C,
    observer: &Weak<C::ContentSettingsObserver>,
) {
    source.remove_content_settings_observer(observer);
}
