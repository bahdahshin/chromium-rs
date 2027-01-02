// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/net/variations_url_loader_throttle.{h,cc}`.
//!
//! The throttle adds the `X-Client-Data` header of the variations to requests
//! to Google web properties, and removes a header that a request should not
//! carry, when the request starts and when it is redirected. Its owner is
//! decided by the top-level frame of the request, when the throttle knows it.
//!
//! Differences from the C++: the C++ helpers read the Google domain rules, the
//! feature list, the command line and the histograms from process globals. The
//! throttle takes them through a [`VariationsEnvSource`], which lends the
//! [`VariationsEnv`] of the caller.

use std::rc::Rc;

use chromium_mojom::components::variations::variations::{
    GoogleWebVisibility as MojomGoogleWebVisibility, VariationsHeaders as MojomVariationsHeaders,
};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use components_safe_browsing_s4::variations_http_headers::{
    append_variations_header_with_custom_value, remove_variations_header_if_needed,
    should_append_variations_header, GoogleWebVisibility, InIncognito, Owner, VariationsEnv,
    VariationsHeaders, CLIENT_DATA_HEADER,
};
use components_variations_s1::variations_client::VariationsClient;
use net_extras_s1::redirect_info::RedirectInfo;
use services_network_s5::public::cpp::http_request_headers_update_params::HttpRequestHeadersUpdateParams;
use services_network_s6::resource_request::ResourceRequest;
use third_party_blink_s1::url_loader_throttle::{URLLoaderThrottle, URLLoaderThrottleBase};
use url_parse_s1::Url;
use url_s3::origin::Origin;

/// Lends the environment of the variations header functions to a throttle.
pub trait VariationsEnvSource {
    /// Calls `use_env` with the environment, and returns its result.
    fn with_env<R>(&self, use_env: impl FnOnce(&VariationsEnv<'_>) -> R) -> R;
}

/// `variations::VariationsURLLoaderThrottle`.
pub struct VariationsUrlLoaderThrottle<E: VariationsEnvSource> {
    base: URLLoaderThrottleBase,
    /// The variations headers of the client. `None` is the null pointer of C++.
    variations_headers: Option<VariationsHeaders>,
    /// Whether the top frame of the request-initiating frame is a Google-owned
    /// web property, e.g. YouTube.
    owner: Owner,
    env: Rc<E>,
}

/// Converts the mojom `VariationsHeaders` of the client into the type of the
/// variations header functions. The two have the same fields.
fn from_mojom_headers(headers: MojomVariationsHeaders) -> VariationsHeaders {
    VariationsHeaders {
        headers_map: headers
            .headers_map
            .into_iter()
            .map(|(visibility, value)| {
                let visibility = match visibility {
                    MojomGoogleWebVisibility::ANY => GoogleWebVisibility::Any,
                    MojomGoogleWebVisibility::FIRST_PARTY => GoogleWebVisibility::FirstParty,
                };
                (visibility, value)
            })
            .collect(),
    }
}

/// `GetOwner(top_frame_origin)`.
fn get_owner<E: VariationsEnvSource>(env: &E, top_frame_origin: &Origin) -> Owner {
    // The tuple or the precursor tuple of an opaque origin, so that sandboxed
    // top frames are handled too.
    let url = top_frame_origin
        .get_tuple_or_precursor_tuple_if_opaque()
        .get_url(&Url::default());
    if !url.is_valid() {
        return Owner::UnknownFromRenderer;
    }
    // Not in incognito: the throttle is never created in incognito. This only
    // checks that the URL is eligible: HTTPS and a Google-associated domain.
    let eligible = env.with_env(|env| should_append_variations_header(env, &url, InIncognito::No));
    if eligible {
        Owner::Google
    } else {
        Owner::NotGoogle
    }
}

impl<E: VariationsEnvSource> VariationsUrlLoaderThrottle<E> {
    /// The constructor for throttles created outside the render thread. The
    /// owner is `Owner::Unknown`.
    pub fn new(variations_headers: Option<MojomVariationsHeaders>, env: Rc<E>) -> Self {
        Self {
            base: URLLoaderThrottleBase::new(),
            variations_headers: variations_headers.map(from_mojom_headers),
            owner: Owner::Unknown,
            env,
        }
    }

    /// The constructor for throttles created in the render thread. The owner is
    /// decided by `top_frame_origin`.
    pub fn new_with_top_frame_origin(
        variations_headers: Option<MojomVariationsHeaders>,
        top_frame_origin: &Origin,
        env: Rc<E>,
    ) -> Self {
        let owner = get_owner(env.as_ref(), top_frame_origin);
        Self {
            base: URLLoaderThrottleBase::new(),
            variations_headers: variations_headers.map(from_mojom_headers),
            owner,
            env,
        }
    }

    /// The owner of the request, as decided at construction.
    pub fn owner(&self) -> Owner {
        self.owner
    }
}

/// `VariationsURLLoaderThrottle::AppendThrottleIfNeeded`: appends a throttle
/// when `variations_client` is set and the user is not off the record.
pub fn append_throttle_if_needed<E: VariationsEnvSource + 'static>(
    variations_client: Option<&dyn VariationsClient>,
    env: Rc<E>,
    throttles: &mut Vec<Box<dyn URLLoaderThrottle>>,
) {
    let Some(client) = variations_client else {
        return;
    };
    if client.is_off_the_record() {
        return;
    }
    throttles.push(Box::new(VariationsUrlLoaderThrottle::new(
        client.get_variations_headers(),
        env,
    )));
}

impl<E: VariationsEnvSource + 'static> URLLoaderThrottle for VariationsUrlLoaderThrottle<E> {
    fn base(&self) -> &URLLoaderThrottleBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut URLLoaderThrottleBase {
        &mut self.base
    }

    /// `DetachFromCurrentSequence()`: the throttle has no sequence to detach from.
    fn detach_from_current_sequence(&mut self) {}

    fn will_start_request(&mut self, request: &mut ResourceRequest, _defer: &mut bool) {
        // Never created in incognito mode, so `InIncognito::No` is passed.
        let url = request.url.clone();
        let appended = match self.variations_headers.as_ref() {
            None => false,
            Some(headers) => self.env.with_env(|env| {
                append_variations_header_with_custom_value(
                    env,
                    &url,
                    InIncognito::No,
                    Some(headers),
                    self.owner,
                    request,
                )
            }),
        };
        if !appended {
            request
                .cors_exempt_headers
                .remove_header(CLIENT_DATA_HEADER.as_bytes());
        }
    }

    fn will_redirect_request(
        &mut self,
        redirect_info: &mut RedirectInfo,
        _response_head: &URLResponseHead,
        _defer: &mut bool,
        headers_update_params: &mut HttpRequestHeadersUpdateParams,
    ) {
        // Never created in incognito mode, so `InIncognito::No` is passed.
        let new_url = redirect_info.new_url.clone();
        let mut removed: Vec<String> = Vec::new();
        self.env.with_env(|env| {
            remove_variations_header_if_needed(env, &new_url, InIncognito::No, &mut removed);
        });
        headers_update_params
            .removed_headers
            .extend(removed.into_iter().map(String::into_bytes));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chromium_base::command_line::CommandLine;
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use components_regional_capabilities_s1::google_util::GoogleEnv;
    use components_regional_capabilities_s1::url_env::UrlEnv;
    use components_safe_browsing_s4::variations_http_headers::VariationsIdsProvider;
    use components_url_formatter_s1::url_fixer::FixupEnv;
    use net_base_s1::registry_controlled_domain::RuleList;
    use services_network_s6::resource_request::ResourceRequest;
    use third_party_api::icu::Idna;
    use url_parse_s1::gurl;
    use url_s3::origin::Origin;

    use super::*;

    /// The IDNA support of the tests. Hosts here are ASCII.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    /// The platform calls of the URL fixer. The tests do not use them.
    struct NoFixup;

    impl FixupEnv for NoFixup {
        fn home_directory(&self) -> Option<String> {
            None
        }
        fn make_absolute_file_path(&self, _base_dir: Option<&str>, _path: &str) -> Option<String> {
            None
        }
        fn path_exists(&self, _path: &str) -> bool {
            false
        }
        fn file_path_to_url(&self, _path: &str) -> Option<String> {
            None
        }
        fn host_has_registry_controlled_domain(&self, _host: &str) -> bool {
            false
        }
    }

    /// The public suffixes of the tests.
    fn suffixes() -> RuleList {
        RuleList::new(
            &[
                "com",
                "net",
                "org",
                "edu",
                "io",
                "uk",
                "co.uk",
                "ca",
                "lexico.com",
            ],
            &["appspot.com", "googlezip.net"],
        )
    }

    /// `MakeTestVariationsHeaders()`.
    fn make_test_variations_headers() -> MojomVariationsHeaders {
        MojomVariationsHeaders {
            headers_map: BTreeMap::from([
                (
                    MojomGoogleWebVisibility::ANY,
                    "any-context-header".to_string(),
                ),
                (
                    MojomGoogleWebVisibility::FIRST_PARTY,
                    "first-party-header".to_string(),
                ),
            ]),
        }
    }

    /// The fixed IDs of the tests: the variations headers are the given ones.
    struct FixedIds;

    impl VariationsIdsProvider for FixedIds {
        fn get_client_data_headers(&self, _signed_in: bool) -> Option<VariationsHeaders> {
            None
        }
    }

    /// The environment of the throttle in the tests, owned by the fixture.
    struct TestEnv {
        suffixes: RuleList,
        features: FeatureList,
        command_line: CommandLine,
        fixup: NoFixup,
        histograms: Histograms,
        ids: FixedIds,
        idna: NoIdna,
    }

    impl TestEnv {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                suffixes: suffixes(),
                features: FeatureList::default(),
                command_line: CommandLine::from_argv(["chrome"]),
                fixup: NoFixup,
                histograms: Histograms::default(),
                ids: FixedIds,
                idna: NoIdna,
            })
        }
    }

    impl VariationsEnvSource for TestEnv {
        fn with_env<R>(&self, use_env: impl FnOnce(&VariationsEnv<'_>) -> R) -> R {
            let env = VariationsEnv {
                google: GoogleEnv {
                    url: UrlEnv::new(&self.idna, &self.suffixes),
                    features: &self.features,
                    command_line: &self.command_line,
                    fixup: &self.fixup,
                },
                histograms: &self.histograms,
                ids_provider: &self.ids,
            };
            use_env(&env)
        }
    }

    fn header_value(request: &ResourceRequest) -> Option<Vec<u8>> {
        request
            .cors_exempt_headers
            .get_header(CLIENT_DATA_HEADER.as_bytes())
    }

    #[test]
    fn will_start_request_strips_pre_existing_header_when_headers_null() {
        let mut throttle = VariationsUrlLoaderThrottle::new(None, TestEnv::new());
        let mut request = ResourceRequest {
            url: gurl("https://www.google.com/"),
            ..Default::default()
        };
        request
            .cors_exempt_headers
            .set_header(CLIENT_DATA_HEADER.as_bytes(), b"stale-header");
        let mut defer = false;

        let base_throttle: &mut dyn URLLoaderThrottle = &mut throttle;
        base_throttle.will_start_request(&mut request, &mut defer);

        assert_eq!(header_value(&request), None);
    }

    #[test]
    fn will_start_request_strips_pre_existing_header_for_ineligible_url() {
        for ineligible_url in ["https://www.example.com/", "http://www.google.com/"] {
            let mut throttle = VariationsUrlLoaderThrottle::new(
                Some(make_test_variations_headers()),
                TestEnv::new(),
            );
            let mut request = ResourceRequest {
                url: gurl(ineligible_url),
                ..Default::default()
            };
            request
                .cors_exempt_headers
                .set_header(CLIENT_DATA_HEADER.as_bytes(), b"stale-header");
            let mut defer = false;

            let base_throttle: &mut dyn URLLoaderThrottle = &mut throttle;
            base_throttle.will_start_request(&mut request, &mut defer);

            assert_eq!(header_value(&request), None, "{ineligible_url}");
        }
    }

    #[test]
    fn get_owner_requires_https_top_frame_origin() {
        // An http:// Google top-frame origin must not be treated as Owner::kGoogle,
        // so requests receive ANY headers rather than FIRST_PARTY headers.
        {
            let top_frame_origin = Origin::create(&Url::default(), &gurl("http://www.google.com/"));
            let mut throttle = VariationsUrlLoaderThrottle::new_with_top_frame_origin(
                Some(make_test_variations_headers()),
                &top_frame_origin,
                TestEnv::new(),
            );
            let mut request = ResourceRequest {
                url: gurl("https://www.google.com/"),
                request_initiator: Some(Origin::create(
                    &Url::default(),
                    &gurl("https://www.google.com/"),
                )),
                is_outermost_main_frame: false,
                ..Default::default()
            };
            let mut defer = false;

            let base_throttle: &mut dyn URLLoaderThrottle = &mut throttle;
            base_throttle.will_start_request(&mut request, &mut defer);

            assert_eq!(header_value(&request), Some(b"any-context-header".to_vec()));
        }
        // An https:// Google top-frame origin is treated as Owner::kGoogle and
        // receives FIRST_PARTY headers.
        {
            let top_frame_origin =
                Origin::create(&Url::default(), &gurl("https://www.google.com/"));
            let mut throttle = VariationsUrlLoaderThrottle::new_with_top_frame_origin(
                Some(make_test_variations_headers()),
                &top_frame_origin,
                TestEnv::new(),
            );
            let mut request = ResourceRequest {
                url: gurl("https://www.google.com/"),
                request_initiator: Some(Origin::create(
                    &Url::default(),
                    &gurl("https://www.google.com/"),
                )),
                is_outermost_main_frame: false,
                ..Default::default()
            };
            let mut defer = false;

            let base_throttle: &mut dyn URLLoaderThrottle = &mut throttle;
            base_throttle.will_start_request(&mut request, &mut defer);

            assert_eq!(header_value(&request), Some(b"first-party-header".to_vec()));
        }
    }
}
