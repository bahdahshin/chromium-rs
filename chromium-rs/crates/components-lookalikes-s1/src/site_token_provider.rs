// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/site_token_provider/site_token_provider.{h,cc}`.
//!
//! The provider fetches the site tokens of the signed-in account from the
//! endpoint of the feature parameter `site_token_endpoint_url`.
//!
//! The C++ reads the feature parameters from the global feature list at each
//! fetch. Here the provider keeps the [`FeatureList`] it was created with.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::time::TimeDelta;
use chromium_proto::wire::Message;
use components_endpoint_fetcher_s1::endpoint_fetcher::{
    AccessTokenSource, AuthType, EndpointFetcher, EndpointResponse, HttpMethod, RequestLoader,
    RequestParamsBuilder,
};
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use url_parse_s1::gurl;

use crate::features::SITE_TOKEN_ENDPOINT_URL;
use crate::site_token_data::{
    GeneratePlatformSiteTokensRequest, GeneratePlatformSiteTokensResponse,
};
use net_http_s1::http_status_code::HttpStatusCode;

/// The tokens by domain, as `std::map<std::string, std::string>`.
pub type TokenMap = BTreeMap<String, String>;

/// `SiteTokenProvider::TokenUpdateCallback`. Called with the fetched tokens
/// (possibly empty), or with `None` if the fetch failed and the cached tokens
/// should be kept.
pub type TokenUpdateCallback = Rc<dyn Fn(Option<TokenMap>)>;

/// `site_token_provider::NormalizeDomain`: lowercases `domain` and removes a
/// leading `www.`.
pub fn normalize_domain(domain: &str) -> String {
    let normalized = domain.to_ascii_lowercase();
    match normalized.strip_prefix("www.") {
        Some(rest) => rest.to_owned(),
        None => normalized,
    }
}

/// `site_token_provider::ParseAllowlistedDomains`: splits `allowlist` at commas
/// and normalizes each non-empty, trimmed entry.
pub fn parse_allowlisted_domains(allowlist: &str) -> BTreeSet<String> {
    allowlist
        .split(',')
        .map(trim_ascii_whitespace)
        .filter(|domain| !domain.is_empty())
        .map(normalize_domain)
        .collect()
}

/// `kUsersMeResourceName`.
const USERS_ME_RESOURCE_NAME: &str = "users/me";

/// `kFetchTimeout`.
const FETCH_TIMEOUT: TimeDelta = TimeDelta::from_secs(30);

/// `kTrafficAnnotation`.
fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("site_token_fetcher"),
        r#"
      semantics {
        sender: "Site Token Provider"
        description:
          "Fetches site-specific tokens to enable feature functionality on"
          " participating domains."
        trigger:
          "On startup, when the primary account changes, and periodically "
          "(by default every 2 weeks) while signed in."
        data:
          "No user identifier is sent directly in the body. The request is "
          "authenticated with the user's Google OAuth credentials."
        destination: GOOGLE_OWNED_SERVICE
        internal {
          contacts {
            owners: "//components/site_token_provider/OWNERS"
          }
        }
        user_data {
          type: ACCESS_TOKEN
        }
        last_reviewed: "2026-08-10"
      }
      policy {
        cookies_allowed: NO
        setting:
          "This feature is disabled by default and can be controlled via Finch "
          "or the kSiteTokenProviderEnabled feature flag."
        policy_exception_justification:
          "This feature is disabled by default and configured via Finch. "
          "No enterprise policy is planned as the feature is flag-gated and "
          "only active for authenticated signed-in users."
      }
    "#,
    )
}

/// `site_token_provider::SiteTokenProvider`.
pub trait SiteTokenProvider {
    /// Registers the callback to receive site token updates.
    fn set_token_update_callback(&self, callback: TokenUpdateCallback);

    /// Fetches fresh tokens and reports the result through the callback.
    fn update_state(&self);
}

/// `SiteTokenProvider::Create`: a provider that fetches with `identity` and
/// `loader`, and reads its feature parameters from `features`.
pub fn create<A, L>(
    identity: Rc<A>,
    loader: Rc<L>,
    features: FeatureList,
) -> Box<dyn SiteTokenProvider>
where
    A: AccessTokenSource + 'static,
    L: RequestLoader + 'static,
{
    Box::new(Rc::new(SiteTokenProviderImpl {
        identity,
        loader,
        features,
        state: RefCell::new(ImplState::default()),
    }))
}

struct ImplState<A: AccessTokenSource, L: RequestLoader> {
    callback: Option<TokenUpdateCallback>,
    /// Set while the request is in flight.
    endpoint_fetcher: Option<Rc<EndpointFetcher<A, L>>>,
}

impl<A: AccessTokenSource, L: RequestLoader> Default for ImplState<A, L> {
    fn default() -> Self {
        Self {
            callback: None,
            endpoint_fetcher: None,
        }
    }
}

/// `SiteTokenProviderImpl`. It is always held in an `Rc`, so that the fetch
/// callback can refer to it weakly, as the C++ `WeakPtr` does.
struct SiteTokenProviderImpl<A: AccessTokenSource, L: RequestLoader> {
    identity: Rc<A>,
    loader: Rc<L>,
    features: FeatureList,
    state: RefCell<ImplState<A, L>>,
}

impl<A, L> SiteTokenProviderImpl<A, L>
where
    A: AccessTokenSource + 'static,
    L: RequestLoader + 'static,
{
    /// `OnFetchComplete`.
    fn on_fetch_complete(&self, response: EndpointResponse) {
        // The callback is taken out of the state before it runs, so that it
        // may call back into the provider.
        // The fetcher is released after the borrow ends, since dropping it may
        // run code.
        let (callback, finished_fetcher) = {
            let mut state = self.state.borrow_mut();
            (state.callback.clone(), state.endpoint_fetcher.take())
        };
        drop(finished_fetcher);
        let Some(callback) = callback else {
            panic!("the token update callback must be set before a fetch completes");
        };

        // The C++ does not retry a transient failure yet, so neither does this
        // port.
        if response.http_status_code != HttpStatusCode::HTTP_OK.0 {
            callback(None);
            return;
        }
        let Ok(response_proto) = GeneratePlatformSiteTokensResponse::decode(&response.response)
        else {
            callback(None);
            return;
        };

        let mut tokens = TokenMap::new();
        for token_data in &response_proto.site_tokens {
            tokens.insert(token_data.domain.clone(), token_data.token.clone());
        }
        callback(Some(tokens));
    }
}

impl<A, L> SiteTokenProvider for Rc<SiteTokenProviderImpl<A, L>>
where
    A: AccessTokenSource + 'static,
    L: RequestLoader + 'static,
{
    fn set_token_update_callback(&self, callback: TokenUpdateCallback) {
        self.state.borrow_mut().callback = Some(callback);
    }

    fn update_state(&self) {
        let callback = self.state.borrow().callback.clone();
        let Some(callback) = callback else {
            panic!("the token update callback must be set before UpdateState");
        };

        let mut request = GeneratePlatformSiteTokensRequest::default();
        request.name = USERS_ME_RESOURCE_NAME.to_owned();
        // The request holds only ASCII, so its bytes are always valid UTF-8.
        let post_data = match String::from_utf8(request.encode()) {
            Ok(post_data) => post_data,
            Err(_) => {
                callback(None);
                return;
            }
        };

        let endpoint_url = SITE_TOKEN_ENDPOINT_URL.get_string(&self.features);
        let url = gurl(&endpoint_url);
        if !url.is_valid() || url.is_empty() {
            callback(None);
            return;
        }

        let params = RequestParamsBuilder::new(HttpMethod::Post, traffic_annotation())
            .set_url(url)
            .set_content_type("application/x-protobuf")
            .set_timeout(FETCH_TIMEOUT)
            .set_post_data(&post_data)
            .set_auth_type(AuthType::OAuth)
            .set_oauth_consumer_id(OAuthConsumerId::SiteTokenProvider)
            .set_consent_level(ConsentLevel::Signin)
            .build();

        let fetcher = EndpointFetcher::new(
            Some(Rc::clone(&self.identity)),
            Rc::clone(&self.loader),
            params,
        );
        // The previous fetcher is released after the borrow ends, as the C++
        // assignment releases it.
        let previous = self
            .state
            .borrow_mut()
            .endpoint_fetcher
            .replace(Rc::clone(&fetcher));
        drop(previous);

        let weak: Weak<SiteTokenProviderImpl<A, L>> = Rc::downgrade(self);
        fetcher.fetch(Box::new(move |response| {
            if let Some(provider) = weak.upgrade() {
                provider.on_fetch_complete(*response);
            }
        }));
    }
}

#[cfg(test)]
mod tests;
