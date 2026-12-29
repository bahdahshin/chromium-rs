// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/enterprise_search_aggregator_suggestions_service.{h,cc}`.
//!
//! The service asks for an access token, then sends one POST request for each
//! list of suggestion types. The variations header and its redirect rule are
//! behind [`VariationsHeaderEnv`]. The identity manager is behind
//! [`IdentityManagerForPrimaryFetcher`], and the network is the
//! `network::mojom::URLLoaderFactory` that [`SimpleURLLoader`] takes.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::Clock;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::network::public::mojom::fetch_api::RedirectMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use components_safe_browsing_s4::variations_http_headers::{
    InIncognito, SignedIn, SIGNED_IN_UNKNOWN,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::TokenCallback;
use components_signin_s6::primary_account_access_token_fetcher::{
    IdentityManagerForPrimaryFetcher, Mode as FetcherMode, PrimaryAccountAccessTokenFetcher,
};
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s2::load_flags::LOAD_DO_NOT_SAVE_COOKIES;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_extras_s1::redirect_info::RedirectInfo;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, StringLiteralToHash,
};
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::{SimpleURLLoader, SimpleURLLoaderWeakPtr};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

#[cfg(test)]
mod test_fakes;
#[cfg(test)]
mod tests;

/// `kEnterpriseSearchAggregatorExperimentId`: the identifier that the server
/// expects in the body of suggestion requests.
pub const K_ENTERPRISE_SEARCH_AGGREGATOR_EXPERIMENT_ID: &str = "103277467";

/// `CreationCallback`: gets each request before it is sent.
pub type CreationCallback = Rc<dyn Fn(&mut ResourceRequest)>;

/// `StartCallback`: gets the request index, the loader and the request body.
pub type StartCallback = Rc<dyn Fn(i32, SimpleURLLoader, &str)>;

/// `CompletionCallback`: gets the loader, the request index and the response
/// body. The body is `None` when the request failed. Its bytes are kept as
/// they arrive.
pub type CompletionCallback = Rc<dyn Fn(&SimpleURLLoaderWeakPtr, i32, Option<Vec<u8>>)>;

/// The variations header calls that this service makes:
/// `AppendVariationsHeader` and `RemoveVariationsHeaderIfNeeded`. The browser
/// implements this over the `VariationsEnv` of
/// `components_safe_browsing_s4::variations_http_headers`.
pub trait VariationsHeaderEnv {
    /// `AppendVariationsHeader(url, incognito, signed_in, request)`. Returns
    /// whether the header was appended.
    fn append_variations_header(
        &self,
        url: &GURL,
        incognito: InIncognito,
        signed_in: SignedIn,
        request: &mut ResourceRequest,
    ) -> bool;

    /// `RemoveVariationsHeaderIfNeeded(redirect_info, response_head, incognito,
    /// to_be_removed_headers)`. `new_url` is `redirect_info.new_url`.
    fn remove_variations_header_if_needed(
        &self,
        new_url: &GURL,
        incognito: InIncognito,
        to_be_removed_headers: &mut Vec<String>,
    );
}

/// The state that the token callback reaches through a `Weak` reference.
struct Shared<I: IdentityManagerForPrimaryFetcher> {
    url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
    /// `identity_manager_`: the identity manager outlives the service.
    identity_manager: Rc<I>,
    clock: Rc<dyn Clock>,
    queue: TaskQueue,
    variations: Rc<dyn VariationsHeaderEnv>,
    /// `token_fetcher_`: set while a token fetch is in progress or a token is
    /// available.
    token_fetcher: RefCell<Option<Rc<PrimaryAccountAccessTokenFetcher<I>>>>,
}

/// One request of `StartDownloadAndTransferLoader`.
struct Download {
    request: Box<ResourceRequest>,
    request_body: String,
    traffic_annotation: MutableNetworkTrafficAnnotationTag,
    request_index: i32,
}

/// The arguments of `AccessTokenAvailable` that the token callback keeps.
struct PendingRequests {
    requests: Vec<ResourceRequest>,
    query: Vec<u16>,
    callback_indexes: Vec<i32>,
    suggestion_types: Vec<Vec<i32>>,
    traffic_annotation: MutableNetworkTrafficAnnotationTag,
    start_callback: StartCallback,
    completion_callback: CompletionCallback,
}

/// `EnterpriseSearchAggregatorSuggestionsService`. The C++ class is a
/// `KeyedService`, whose `Shutdown` it does not override.
pub struct EnterpriseSearchAggregatorSuggestionsService<I: IdentityManagerForPrimaryFetcher> {
    shared: Rc<Shared<I>>,
}

impl<I: IdentityManagerForPrimaryFetcher> EnterpriseSearchAggregatorSuggestionsService<I> {
    /// The constructor. `url_loader_factory` is `None` when there is no
    /// factory, and then no loader is started. `queue` is the sequence that the
    /// loaders run on.
    pub fn new(
        identity_manager: Rc<I>,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        queue: TaskQueue,
        clock: Rc<dyn Clock>,
        variations: Rc<dyn VariationsHeaderEnv>,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                url_loader_factory,
                identity_manager,
                clock,
                queue,
                variations,
                token_fetcher: RefCell::new(None),
            }),
        }
    }

    /// `CreateEnterpriseSearchAggregatorSuggestionsRequest`. Creates one request
    /// for each list in `suggestion_types`, and starts them once the access token
    /// is available.
    ///
    /// # Panics
    ///
    /// Panics if `callback_indexes` and `suggestion_types` differ in length,
    /// which is the `CHECK_EQ` of the C++.
    // The arguments mirror the C++ signature, `this` included.
    #[allow(clippy::too_many_arguments)]
    pub fn create_enterprise_search_aggregator_suggestions_request(
        &self,
        query: &[u16],
        suggest_url: &GURL,
        callback_indexes: Vec<i32>,
        suggestion_types: Vec<Vec<i32>>,
        creation_callback: CreationCallback,
        start_callback: StartCallback,
        completion_callback: CompletionCallback,
    ) {
        debug_assert!(suggest_url.is_valid());
        assert_eq!(callback_indexes.len(), suggestion_types.len());

        let mut requests: Vec<ResourceRequest> = Vec::with_capacity(suggestion_types.len());
        for _ in &suggestion_types {
            requests.push(ResourceRequest::default());
        }
        for request in requests.iter_mut() {
            request.url = suggest_url.clone();
            request.method = b"POST".to_vec();
            request.load_flags = LOAD_DO_NOT_SAVE_COOKIES;
            // The request carries an OAuth token and the typed query, so it must
            // never leave `suggest_url`.
            request.redirect_mode = RedirectMode::kError;
            request.site_for_cookies =
                SiteForCookies::from_url(&Url::default(), &RuleList::new(&[], &[]), suggest_url);
            self.shared.variations.append_variations_header(
                suggest_url,
                InIncognito::No,
                SIGNED_IN_UNKNOWN,
                request,
            );
            creation_callback(request);
        }

        let traffic_annotation = omnibox_search_aggregator_suggest_annotation();

        let weak = Rc::downgrade(&self.shared);
        let pending = PendingRequests {
            requests,
            query: query.to_vec(),
            callback_indexes,
            suggestion_types,
            traffic_annotation,
            start_callback,
            completion_callback,
        };
        let token_callback: TokenCallback = Box::new(move |error, token_info| {
            // The C++ binds `this` unretained. If the service is gone, so is
            // its token fetcher, and with it this callback.
            if let Some(shared) = weak.upgrade() {
                access_token_available(&shared, pending, error, token_info);
            }
        });

        let fetcher = Rc::new(PrimaryAccountAccessTokenFetcher::new(
            OAuthConsumerId::EnterpriseSearchAggregator,
            Rc::clone(&self.shared.identity_manager),
            FetcherMode::WaitUntilAvailable,
            ConsentLevel::Signin,
            Rc::clone(&self.shared.clock),
        ));
        // `token_fetcher_ = make_unique(...)`: the previous fetcher is destroyed
        // here, outside of any borrow.
        let previous = self.shared.token_fetcher.replace(Some(Rc::clone(&fetcher)));
        drop(previous);
        // The fetcher is stored before it starts, so that a callback that runs
        // during `start` finds it.
        fetcher.start(token_callback);
    }

    /// `StopCreatingEnterpriseSearchAggregatorSuggestionsRequest`. Already
    /// created requests are not affected.
    pub fn stop_creating_enterprise_search_aggregator_suggestions_request(&self) {
        let fetcher = self.shared.token_fetcher.borrow_mut().take();
        drop(fetcher);
    }
}

/// The traffic annotation `omnibox_search_aggregator_suggest`.
fn omnibox_search_aggregator_suggest_annotation() -> MutableNetworkTrafficAnnotationTag {
    let tag = define_network_traffic_annotation(
        StringLiteralToHash::new("omnibox_search_aggregator_suggest"),
        r#"
        semantics {
          sender: "Omnibox"
          description:
            "Request for enterprise suggestions from the omnibox. Enterprise "
            "suggestions provide enterprise specific documents to enterprise "
            "users and are configured by enterprise admin."
          trigger: "Signed-in enterprise user enters text in the omnibox."
          user_data {
            type: ACCESS_TOKEN
            type: USER_CONTENT
            type: SENSITIVE_URL
          }
          data: "The query string from the omnibox."
          destination: GOOGLE_OWNED_SERVICE
          internal {
            contacts { email: "chrome-desktop-search@google.com" }
          }
          last_reviewed: "2025-01-07"
        }
        policy {
          cookies_allowed: YES
          cookies_store: "user"
          setting:
            "The suggest_url is set by policy through enterprise admin."
            "Signed-in enterprise users can see this configuration in"
            "chrome://settings/searchEngines."
          chrome_policy {
            SearchSuggestEnabled {
                policy_options {mode: MANDATORY}
                SearchSuggestEnabled: false
            }
        }
      })"#,
    );
    // The mojom field is unsigned, with the bits of the signed hash.
    MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// `BuildRequestBody`: `{query, suggestionTypes, experimentIds}` as JSON. The
/// query is converted from UTF-16 with invalid units replaced, as
/// `base::WriteJson` does.
fn build_request_body(query: &[u16], suggestion_types: &[i32]) -> String {
    let mut root = Dict::new();
    root.insert(
        "query".to_string(),
        Value::String(String::from_utf16_lossy(query)),
    );
    root.insert(
        "suggestionTypes".to_string(),
        Value::List(
            suggestion_types
                .iter()
                .map(|item| Value::Int(*item))
                .collect(),
        ),
    );
    root.insert(
        "experimentIds".to_string(),
        Value::List(vec![Value::String(
            K_ENTERPRISE_SEARCH_AGGREGATOR_EXPERIMENT_ID.to_string(),
        )]),
    );
    Value::Dict(root).to_json()
}

/// `AccessTokenAvailable`: the token callback. It builds the bodies and adds
/// the bearer header, when the token was obtained, then starts the loaders.
fn access_token_available<I: IdentityManagerForPrimaryFetcher>(
    shared: &Shared<I>,
    pending: PendingRequests,
    error: GoogleServiceAuthError,
    token_info: AccessTokenInfo,
) {
    let fetcher = shared.token_fetcher.borrow_mut().take();
    debug_assert!(fetcher.is_some());
    drop(fetcher);

    let PendingRequests {
        mut requests,
        query,
        callback_indexes,
        suggestion_types,
        traffic_annotation,
        start_callback,
        completion_callback,
    } = pending;

    let request_bodies: Vec<String> = suggestion_types
        .iter()
        .map(|suggestion_type| build_request_body(&query, suggestion_type))
        .collect();

    // If there was no error obtaining the access token, it is added to each
    // request as a header.
    if error.state() == State::None {
        debug_assert!(!token_info.token.is_empty());
        let authorization = format!("Bearer {}", token_info.token);
        for request in requests.iter_mut() {
            request
                .headers
                .set_header(b"Authorization", authorization.as_bytes());
        }
    }

    for ((request, request_body), request_index) in requests
        .into_iter()
        .zip(request_bodies)
        .zip(callback_indexes)
    {
        let download = Download {
            request: Box::new(request),
            request_body,
            traffic_annotation: MutableNetworkTrafficAnnotationTag {
                unique_id_hash_code: traffic_annotation.unique_id_hash_code,
            },
            request_index,
        };
        start_download_and_transfer_loader(shared, download, &start_callback, &completion_callback);
    }
}

/// `StartDownloadAndTransferLoader`. Creates the loader, starts the download and
/// then hands the loader to `start_callback`. Nothing starts when there is no
/// factory.
fn start_download_and_transfer_loader<I: IdentityManagerForPrimaryFetcher>(
    shared: &Shared<I>,
    download: Download,
    start_callback: &StartCallback,
    completion_callback: &CompletionCallback,
) {
    let Download {
        request,
        request_body,
        traffic_annotation,
        request_index,
    } = download;
    let Some(url_loader_factory) = shared.url_loader_factory.clone() else {
        return;
    };

    let loader = SimpleURLLoader::create(shared.queue.clone(), request, traffic_annotation);
    // Enterprise search aggregator suggestions are only enabled for signed-in
    // non-OTR profiles.
    set_variations_redirect_callback(&loader, Rc::clone(&shared.variations), InIncognito::No);
    if !request_body.is_empty() {
        loader
            .attach_string_for_upload(request_body.clone().into_bytes(), Some(b"application/json"));
    }
    let weak_loader = loader.get_weak_ptr();
    let completion = Rc::clone(completion_callback);
    loader.download_to_string_of_unbounded_size(
        Some(url_loader_factory),
        Box::new(move |body| completion(&weak_loader, request_index, body)),
    );

    start_callback(request_index, loader, &request_body);
}

/// `variations::SetVariationsRedirectCallback`: on a redirect, the variations
/// header is removed when the new URL does not get it.
fn set_variations_redirect_callback(
    loader: &SimpleURLLoader,
    variations: Rc<dyn VariationsHeaderEnv>,
    incognito: InIncognito,
) {
    loader.set_redirect_callback(Rc::new(
        move |_url_before_redirect: &GURL,
              redirect_info: &RedirectInfo,
              _response_head: &URLResponseHead,
              to_be_removed_headers: &mut Vec<String>| {
            variations.remove_variations_header_if_needed(
                &redirect_info.new_url,
                incognito,
                to_be_removed_headers,
            );
        },
    ));
}
