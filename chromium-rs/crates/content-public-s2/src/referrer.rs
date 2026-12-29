// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/common/referrer.h` and `referrer.cc`: the referrer of a
//! navigation, and how it is trimmed before it is sent.
//!
//! The C++ uses three things that are not in the crates of this port:
//! `blink::ReferrerUtils` (the default policy and the conversion from the net
//! policy), `network::ReferrerPolicyForUrlRequest`, and the `Referrer` mojom
//! conversion from `GURL`. They are the trait [`ReferrerPolicyDefaults`],
//! which the caller supplies, and the function [`Referrer::from_blink`].

use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy as MojoReferrerPolicy;
use chromium_mojom::third_party::blink::public::mojom::loader::referrer::Referrer as BlinkReferrer;
use net_extras_s1::referrer_policy::ReferrerPolicy as NetReferrerPolicy;
use net_url_request_s3::url_request_job::compute_referrer_for_policy;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// The functions that C++ takes from `blink::ReferrerUtils` and
/// `network::ReferrerPolicyForUrlRequest`, which the caller supplies.
pub trait ReferrerPolicyDefaults {
    /// `blink::ReferrerUtils::GetDefaultNetReferrerPolicy()`: the net policy
    /// used when the mojo policy is `kDefault`.
    fn default_net_referrer_policy(&self) -> NetReferrerPolicy;

    /// `blink::ReferrerUtils::NetToMojoReferrerPolicy()`.
    fn net_to_mojo_referrer_policy(&self, policy: NetReferrerPolicy) -> MojoReferrerPolicy;

    /// `network::ReferrerPolicyForUrlRequest()`, for a mojo policy other than
    /// `kDefault`.
    fn network_referrer_policy_for_url_request(
        &self,
        policy: MojoReferrerPolicy,
    ) -> NetReferrerPolicy;
}

/// The dependencies that the functions of this file need.
pub trait ReferrerDeps: UrlFunctions + ReferrerPolicyDefaults {}

impl<D: UrlFunctions + ReferrerPolicyDefaults> ReferrerDeps for D {}

/// `content::Referrer`: a URL and the policy that says how much of it may be
/// sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Referrer {
    /// The URL of the referrer.
    pub url: GURL,
    /// The mojo policy.
    pub policy: MojoReferrerPolicy,
}

impl Default for Referrer {
    /// `Referrer() : policy(network::mojom::ReferrerPolicy::kDefault)`: an
    /// empty URL and the default policy.
    fn default() -> Self {
        Self {
            url: GURL::default(),
            policy: MojoReferrerPolicy::kDefault,
        }
    }
}

impl Referrer {
    /// `Referrer(const GURL& url, network::mojom::ReferrerPolicy policy)`.
    pub fn new(url: GURL, policy: MojoReferrerPolicy) -> Self {
        Self { url, policy }
    }

    /// `explicit Referrer(const blink::mojom::Referrer&)`. The URL is parsed
    /// from the spec that the mojom holds.
    pub fn from_blink<D: UrlFunctions>(deps: &D, referrer: &BlinkReferrer) -> Self {
        Self {
            url: GURL::from_bytes(deps, referrer.url.url.as_bytes()),
            policy: referrer.policy,
        }
    }

    /// `Referrer::SanitizeForRequest(const GURL&, const Referrer&)`.
    pub fn sanitize_for_request<D: ReferrerDeps>(
        deps: &D,
        request: &GURL,
        referrer: &Referrer,
    ) -> Referrer {
        let sanitized = sanitize_blink_for_request(
            deps,
            request,
            &BlinkReferrer {
                url: blink_url_of(&referrer.url),
                policy: referrer.policy,
            },
        );
        Referrer {
            url: GURL::from_bytes(deps, sanitized.url.url.as_bytes()),
            policy: sanitized.policy,
        }
    }

    /// `Referrer::SanitizeOriginForRequest`.
    pub fn sanitize_origin_for_request<D: ReferrerDeps>(
        deps: &D,
        request: &GURL,
        initiator: &Origin,
        policy: MojoReferrerPolicy,
    ) -> Origin {
        let fake_referrer = Referrer::new(initiator.get_url(deps), policy);
        let sanitized = Referrer::sanitize_for_request(deps, request, &fake_referrer);
        Origin::create(deps, &sanitized.url)
    }

    /// `Referrer::ReferrerPolicyForUrlRequest`.
    pub fn referrer_policy_for_url_request<D: ReferrerDeps>(
        deps: &D,
        referrer_policy: MojoReferrerPolicy,
    ) -> NetReferrerPolicy {
        referrer_policy_for_url_request(deps, referrer_policy)
    }

    /// `Referrer::ConvertToPolicy(int32_t)`: an unknown number gives
    /// `kDefault`.
    pub fn convert_to_policy(policy: i32) -> MojoReferrerPolicy {
        MojoReferrerPolicy::from_i32(policy).unwrap_or(MojoReferrerPolicy::kDefault)
    }
}

/// `Referrer::SanitizeForRequest(const GURL&, const blink::mojom::Referrer&)`.
/// The C++ returns a `blink::mojom::ReferrerPtr`, which is returned here as the
/// value.
pub fn sanitize_blink_for_request<D: ReferrerDeps>(
    deps: &D,
    request: &GURL,
    referrer: &BlinkReferrer,
) -> BlinkReferrer {
    let mut effective_policy = referrer.policy;
    if effective_policy == MojoReferrerPolicy::kDefault {
        effective_policy = deps.net_to_mojo_referrer_policy(deps.default_net_referrer_policy());
    }
    // DCHECK_NE(effective_policy, kDefault): the check is `debug_assert!`.
    debug_assert_ne!(effective_policy, MojoReferrerPolicy::kDefault);
    let original = GURL::from_bytes(deps, referrer.url.url.as_bytes());
    let computed = compute_referrer_for_policy(
        deps,
        referrer_policy_for_url_request(deps, effective_policy),
        &original,
        request,
        None,
    );
    BlinkReferrer {
        url: blink_url_of(&computed),
        policy: effective_policy,
    }
}

/// `Referrer::ReferrerPolicyForUrlRequest` (free function form, used by the
/// methods above).
fn referrer_policy_for_url_request<D: ReferrerDeps>(
    deps: &D,
    referrer_policy: MojoReferrerPolicy,
) -> NetReferrerPolicy {
    if referrer_policy == MojoReferrerPolicy::kDefault {
        return deps.default_net_referrer_policy();
    }
    deps.network_referrer_policy_for_url_request(referrer_policy)
}

/// The mojom `Url` that holds the spec of `url`.
fn blink_url_of(url: &GURL) -> chromium_mojom::url::mojom::url::Url {
    chromium_mojom::url::mojom::url::Url {
        url: String::from_utf8_lossy(url.spec()).into_owned(),
    }
}
