// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/security/opaque_origin_trustworthiness.h`
//! and `third_party/blink/common/security/opaque_origin_trustworthiness.cc`.
//!
//! The C++ `base::FeatureList::IsEnabled(features::kDataUrlSubframeSecureContext)`
//! is not in the source tree: the feature is generated from a list that is not
//! there. The caller gives its value as `feature_list_enabled`, which is used
//! when the context has no override.

use net_base_s6::is_potentially_trustworthy::{
    is_origin_potentially_trustworthy, is_url_potentially_trustworthy, TrustworthyDeps,
};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// The origin and the trustworthiness of the frame that may own a document.
#[derive(Clone, Debug)]
pub struct OwnerOriginInfo {
    /// `origin`.
    pub origin: Origin,
    /// `is_potentially_trustworthy`.
    pub is_potentially_trustworthy: bool,
}

/// `blink::OpaqueOriginTrustworthinessContext`.
#[derive(Clone, Debug, Default)]
pub struct OpaqueOriginTrustworthinessContext {
    /// Whether `network::mojom::WebSandboxFlags::kOrigin` applies to the
    /// document.
    pub is_origin_sandboxed: bool,
    /// Whether this is the initial empty document of a newly created frame.
    pub is_initial_empty_document: bool,
    /// Whether the document is in a subframe (i.e. has a parent frame).
    pub is_subframe: bool,
    /// Origin and potential trustworthiness of the candidate owner frame
    /// (`parent` if `is_subframe`, else `opener`), if any.
    pub candidate_owner: Option<OwnerOriginInfo>,
    /// Navigation initiator origin, if any.
    pub initiator_origin: Option<Origin>,
    /// Optional override for `features::kDataUrlSubframeSecureContext`. If
    /// unset, `feature_list_enabled` of the call is used.
    pub data_url_subframe_secure_context_enabled: Option<bool>,
}

/// `blink::IsOriginOpaqueAndPotentiallyTrustworthy`.
///
/// `are_ancestors_secure` is the C++ `std::optional<base::FunctionRef<bool()>>`:
/// `None` where C++ passes `std::nullopt`.
pub fn is_origin_opaque_and_potentially_trustworthy<D: TrustworthyDeps>(
    deps: &D,
    url: &GURL,
    origin: &Origin,
    context: &OpaqueOriginTrustworthinessContext,
    are_ancestors_secure: Option<&dyn Fn() -> bool>,
    feature_list_enabled: bool,
) -> bool {
    if !origin.opaque() {
        return false;
    }

    // `data:` URLs are potentially trustworthy URLs, but have opaque origins.
    // Per the HTML Standard's secure context algorithm, a `data:` document is
    // a secure context iff it is a subframe whose ancestors are all secure (so
    // a top-level `data:` document is never secure).
    if url.scheme_is(b"data") {
        let feature_enabled = context
            .data_url_subframe_secure_context_enabled
            .unwrap_or(feature_list_enabled);
        return context.is_subframe
            && feature_enabled
            && are_ancestors_secure.is_some_and(|ancestors_secure| ancestors_secure());
    }

    if url.is_about_srcdoc() {
        if !context.is_subframe {
            return false;
        }
        if let Some(owner) = &context.candidate_owner {
            return owner.is_potentially_trustworthy;
        }
        if context.is_origin_sandboxed {
            let precursor = origin.get_tuple_or_precursor_tuple_if_opaque();
            return precursor.is_valid()
                && is_url_potentially_trustworthy(deps, &precursor.get_url(deps));
        }
        return false;
    }

    if url.is_empty() || url.scheme_is(b"about") {
        let Some(owner) = &context.candidate_owner else {
            return false;
        };
        if context.is_initial_empty_document {
            return owner.is_potentially_trustworthy;
        }
        return match &context.initiator_origin {
            Some(initiator) => {
                owner.origin.is_same_origin_with(initiator) && owner.is_potentially_trustworthy
            }
            None => false,
        };
    }

    // Other opaque origins (e.g. CSP-sandboxed `https://` or `blob:https://`
    // documents) derive potential trustworthiness from `url`'s parsed origin,
    // not from `origin`'s precursor tuple. `blob:null/...` parses to an opaque
    // origin and is not potentially trustworthy even if it carries a
    // trustworthy precursor tuple.
    is_origin_potentially_trustworthy(deps, &Origin::create(deps, url))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_url_deps::{gurl, TestDeps};

    /// `url::Origin::Create(GURL(spec))`.
    fn origin_of(spec: &str) -> Origin {
        Origin::create(&TestDeps, &gurl(spec))
    }

    fn check(
        url: &GURL,
        origin: &Origin,
        context: &OpaqueOriginTrustworthinessContext,
        are_ancestors_secure: Option<&dyn Fn() -> bool>,
        feature_list_enabled: bool,
    ) -> bool {
        is_origin_opaque_and_potentially_trustworthy(
            &TestDeps,
            url,
            origin,
            context,
            are_ancestors_secure,
            feature_list_enabled,
        )
    }

    /// `{.is_subframe = ..., ...}` with the rest unset.
    fn context() -> OpaqueOriginTrustworthinessContext {
        OpaqueOriginTrustworthinessContext::default()
    }

    #[test]
    fn non_opaque_origin_returns_false() {
        let https_origin = origin_of("https://example.test/");
        let ctx = OpaqueOriginTrustworthinessContext {
            is_subframe: true,
            candidate_owner: Some(OwnerOriginInfo {
                origin: https_origin.clone(),
                is_potentially_trustworthy: true,
            }),
            initiator_origin: Some(https_origin.clone()),
            ..context()
        };
        let always_true = || true;
        assert!(!check(
            &gurl("https://example.test/"),
            &https_origin,
            &ctx,
            Some(&always_true),
            false,
        ));
    }

    #[test]
    fn sandboxed_https_and_http_urls() {
        let https_origin = origin_of("https://example.test/");
        let opaque_from_https = https_origin.derive_new_opaque_origin();
        let sandboxed = OpaqueOriginTrustworthinessContext {
            is_origin_sandboxed: true,
            ..context()
        };
        assert!(check(
            &gurl("https://example.test/page"),
            &opaque_from_https,
            &sandboxed,
            None,
            false,
        ));

        let http_origin = origin_of("http://example.test/");
        let opaque_from_http = http_origin.derive_new_opaque_origin();
        assert!(!check(
            &gurl("http://example.test/page"),
            &opaque_from_http,
            &sandboxed,
            None,
            false,
        ));
        assert!(check(
            &gurl("http://localhost:8000/page"),
            &origin_of("http://localhost:8000/").derive_new_opaque_origin(),
            &sandboxed,
            None,
            false,
        ));

        // Other potentially trustworthy fallback schemes (e.g. `file://`) are
        // handled via `IsOriginPotentiallyTrustworthy(Origin::Create(url))`.
        assert!(check(
            &gurl("file:///tmp/test.html"),
            &Origin::default(),
            &sandboxed,
            None,
            false,
        ));
    }

    #[test]
    fn blob_urls() {
        let https_origin = origin_of("https://example.test/");
        let opaque_from_https = https_origin.derive_new_opaque_origin();
        let sandboxed = OpaqueOriginTrustworthinessContext {
            is_origin_sandboxed: true,
            ..context()
        };

        // Sandboxed `blob:https://...` parses to an `https://` origin.
        assert!(check(
            &gurl("blob:https://example.test/550e8400-e29b-41d4-a716-446655440000"),
            &opaque_from_https,
            &sandboxed,
            None,
            false,
        ));
        // `blob:http://...` parses to a non-trustworthy `http://` origin even if
        // the opaque origin carries an HTTPS precursor.
        assert!(!check(
            &gurl("blob:http://example.test/550e8400-e29b-41d4-a716-446655440000"),
            &opaque_from_https,
            &sandboxed,
            None,
            false,
        ));
        // `blob:null/...` is untrustworthy even when carrying an HTTPS precursor.
        assert!(!check(
            &gurl("blob:null/550e8400-e29b-41d4-a716-446655440000"),
            &opaque_from_https,
            &context(),
            None,
            false,
        ));
    }

    #[test]
    fn data_urls() {
        // `ScopedFeatureList` enables `kDataUrlSubframeSecureContext` here.
        let feature_enabled = true;
        let data_url = gurl("data:text/html,hello");
        let opaque_with_https_precursor =
            origin_of("https://example.test/").derive_new_opaque_origin();
        let opaque_no_precursor = Origin::default();
        let always_true = || true;
        let always_false = || false;

        // Top-level `data:` is never potentially trustworthy, even with an
        // HTTPS precursor.
        assert!(!check(
            &data_url,
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_subframe: false,
                ..context()
            },
            Some(&always_true),
            feature_enabled,
        ));

        // Subframe `data:` under insecure ancestors is never potentially
        // trustworthy.
        let subframe = OpaqueOriginTrustworthinessContext {
            is_subframe: true,
            ..context()
        };
        assert!(!check(
            &data_url,
            &opaque_with_https_precursor,
            &subframe,
            Some(&always_false),
            feature_enabled,
        ));

        // Subframe `data:` under secure ancestors is potentially trustworthy,
        // even without a precursor (e.g. browser-initiated navigation).
        assert!(check(
            &data_url,
            &opaque_no_precursor,
            &subframe,
            Some(&always_true),
            feature_enabled,
        ));

        // Subframe `data:` without an ancestor-security callback is false.
        assert!(!check(
            &data_url,
            &opaque_with_https_precursor,
            &subframe,
            None,
            feature_enabled,
        ));

        // The `DataUrlSubframeSecureContext` killswitch: the explicit override
        // wins over the feature list.
        assert!(!check(
            &data_url,
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_subframe: true,
                data_url_subframe_secure_context_enabled: Some(false),
                ..context()
            },
            Some(&always_true),
            feature_enabled,
        ));

        // The feature list, with the feature disabled (`InitAndDisableFeature`).
        assert!(!check(
            &data_url,
            &opaque_with_https_precursor,
            &subframe,
            Some(&always_true),
            false,
        ));
    }

    #[test]
    fn about_srcdoc() {
        let srcdoc_url = gurl("about:srcdoc");
        let https_origin = origin_of("https://example.test/");
        let opaque_with_https_precursor = https_origin.derive_new_opaque_origin();
        let opaque_with_http_precursor =
            origin_of("http://example.test/").derive_new_opaque_origin();
        let opaque_no_precursor = Origin::default();

        // Inherits parent trustworthiness when parent is known (including
        // overriding a trustworthy precursor when the parent is an untrustworthy
        // `data:` subframe, or trusting a precursor-less trustworthy `data:`
        // parent).
        assert!(check(
            &srcdoc_url,
            &opaque_no_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_origin_sandboxed: true,
                is_subframe: true,
                candidate_owner: Some(OwnerOriginInfo {
                    origin: opaque_no_precursor.clone(),
                    is_potentially_trustworthy: true,
                }),
                ..context()
            },
            None,
            false,
        ));
        assert!(!check(
            &srcdoc_url,
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_origin_sandboxed: true,
                is_subframe: true,
                candidate_owner: Some(OwnerOriginInfo {
                    origin: opaque_with_https_precursor.clone(),
                    is_potentially_trustworthy: false,
                }),
                ..context()
            },
            None,
            false,
        ));
        assert!(check(
            &srcdoc_url,
            &opaque_no_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_origin_sandboxed: false,
                is_subframe: true,
                candidate_owner: Some(OwnerOriginInfo {
                    origin: opaque_no_precursor.clone(),
                    is_potentially_trustworthy: true,
                }),
                ..context()
            },
            None,
            false,
        ));

        // Main-frame `about:srcdoc` ignores opener as owner and never falls back
        // to precursor, even when sandboxed.
        assert!(!check(
            &srcdoc_url,
            &opaque_no_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_origin_sandboxed: false,
                is_subframe: false,
                candidate_owner: Some(OwnerOriginInfo {
                    origin: https_origin.clone(),
                    is_potentially_trustworthy: true,
                }),
                ..context()
            },
            None,
            false,
        ));
        assert!(!check(
            &srcdoc_url,
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_origin_sandboxed: true,
                is_subframe: false,
                candidate_owner: Some(OwnerOriginInfo {
                    origin: https_origin.clone(),
                    is_potentially_trustworthy: true,
                }),
                ..context()
            },
            None,
            false,
        ));

        // Falls back to precursor for sandboxed `about:srcdoc` when no parent is
        // available.
        assert!(check(
            &srcdoc_url,
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_origin_sandboxed: true,
                is_subframe: true,
                ..context()
            },
            None,
            false,
        ));
        assert!(!check(
            &srcdoc_url,
            &opaque_with_http_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_origin_sandboxed: true,
                is_subframe: true,
                ..context()
            },
            None,
            false,
        ));
        assert!(!check(
            &srcdoc_url,
            &opaque_no_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_origin_sandboxed: true,
                is_subframe: true,
                ..context()
            },
            None,
            false,
        ));
        assert!(!check(
            &srcdoc_url,
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_origin_sandboxed: false,
                is_subframe: true,
                ..context()
            },
            None,
            false,
        ));
    }

    #[test]
    fn about_blank_and_initial_empty_document() {
        let https_origin = origin_of("https://example.test/");
        let other_https_origin = origin_of("https://other.test/");
        let opaque_with_https_precursor = https_origin.derive_new_opaque_origin();
        let owner = |origin: &Origin, trustworthy: bool| OwnerOriginInfo {
            origin: origin.clone(),
            is_potentially_trustworthy: trustworthy,
        };

        // Initial empty document inherits unconditionally from creator/owner
        // without requiring an initiator origin.
        assert!(check(
            &GURL::default(),
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_initial_empty_document: true,
                candidate_owner: Some(owner(&https_origin, true)),
                ..context()
            },
            None,
            false,
        ));
        assert!(!check(
            &GURL::default(),
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_initial_empty_document: true,
                candidate_owner: Some(owner(&https_origin, false)),
                ..context()
            },
            None,
            false,
        ));
        assert!(!check(
            &GURL::default(),
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                is_initial_empty_document: true,
                ..context()
            },
            None,
            false,
        ));

        // Non-initial `about:blank` requires an initiator origin matching a
        // trustworthy candidate owner's origin.
        let about_blank = gurl("about:blank");
        assert!(check(
            &about_blank,
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                candidate_owner: Some(owner(&https_origin, true)),
                initiator_origin: Some(https_origin.clone()),
                ..context()
            },
            None,
            false,
        ));
        assert!(!check(
            &about_blank,
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                candidate_owner: Some(owner(&https_origin, false)),
                initiator_origin: Some(https_origin.clone()),
                ..context()
            },
            None,
            false,
        ));
        assert!(!check(
            &about_blank,
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                candidate_owner: Some(owner(&https_origin, true)),
                initiator_origin: Some(other_https_origin.clone()),
                ..context()
            },
            None,
            false,
        ));

        // Browser-initiated `about:blank` (no initiator) is untrustworthy even
        // with a trustworthy candidate owner and precursor.
        assert!(!check(
            &about_blank,
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                candidate_owner: Some(owner(&https_origin, true)),
                ..context()
            },
            None,
            false,
        ));
        assert!(!check(
            &gurl("about:blank#blocked"),
            &opaque_with_https_precursor,
            &context(),
            None,
            false,
        ));

        // Other `about:` URLs (such as `about:blank#blocked` and `about:mumble`)
        // also inherit from a matching trustworthy owner.
        assert!(check(
            &gurl("about:blank#blocked"),
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                candidate_owner: Some(owner(&https_origin, true)),
                initiator_origin: Some(https_origin.clone()),
                ..context()
            },
            None,
            false,
        ));
        assert!(check(
            &gurl("about:mumble"),
            &opaque_with_https_precursor,
            &OpaqueOriginTrustworthinessContext {
                candidate_owner: Some(owner(&https_origin, true)),
                initiator_origin: Some(https_origin.clone()),
                ..context()
            },
            None,
            false,
        ));
    }
}
