// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `geic_url_allowlist`: `geic_url_allowlist_unittest.cc`.

use url_parse_s1::gurl;
use url_s3::origin::Origin;

use crate::geic_url_allowlist::*;

fn origin_of(spec: &str) -> Origin {
    Origin::create(&url_parse_s1::Url::default(), &gurl(spec))
}

/// `GeicUrlAllowlistTest.AllowedHosts`
#[test]
fn allowed_hosts() {
    // Representative production hosts.
    assert!(is_allowed_gemini_enterprise_host(&gurl(
        "https://business.gemini.google/home"
    )));
    assert!(is_allowed_gemini_enterprise_host(&gurl(
        "https://enterprise.gemini.google.com/cid/123"
    )));
    assert!(is_allowed_gemini_enterprise_host(&gurl(
        "https://enterprise.gemini.cloud.google/cid/123"
    )));
    assert!(is_allowed_gemini_enterprise_host(&gurl(
        "https://vertexaisearch.cloud.google.com/home"
    )));
    // Gemini Enterprise for Googlers.
    assert!(is_allowed_gemini_enterprise_host(&gurl(
        "https://ucs-widget.corp.google.com/home"
    )));
    // It intentionally also matches the pre-production `ucs-` pattern, so it can
    // be set from policy, Finch or the command line.
    assert!(is_allowed_gemini_enterprise_pre_production_host(&gurl(
        "https://ucs-widget.corp.google.com/home"
    )));
}

/// `GeicUrlAllowlistTest.PreProductionHostsAreNotPolicyHosts`
#[test]
fn pre_production_hosts_are_not_policy_hosts() {
    let hosts = [
        "https://business-staging.gemini.google/home",
        "https://ucs-widget-staging.corp.google.com/home",
        "https://ucs-app-autopush.corp.google.com/home",
        "https://ucs-widget.corp.cloud.google/home",
        "https://gemini-autopush.corp.google.com/work/cid/123",
        "https://gemini-staging.corp.google.com/work/cid/123",
        "https://gemini-preprod.corp.google.com/work/cid/123",
        "https://gemini-autopush.corp.cloud.google/work/cid/123",
        "https://gemini-staging.corp.cloud.google/work/cid/123",
        "https://gemini-preprod.corp.cloud.google/work/cid/123",
    ];
    for host in hosts {
        assert!(!is_allowed_gemini_enterprise_host(&gurl(host)), "{host}");
    }
}

/// `GeicUrlAllowlistTest.PreProductionHosts`
#[test]
fn pre_production_hosts() {
    let allowed = [
        "https://business-staging.gemini.google/home",
        "https://enterprise-autopush.gemini.google.com/home",
        "https://vertexaisearch-staging.gemini-us.google/home",
        "https://ucs-widget-autopush.corp.google.com/home",
        "https://ucs-app-autopush.corp.cloud.google/home",
        "https://gemini-autopush.corp.google.com/work/cid/123",
        "https://gemini-staging.corp.google.com/work/cid/123",
        "https://gemini-preprod.corp.google.com/work/cid/123",
        "https://gemini-autopush.corp.cloud.google/work/cid/123",
        "https://gemini-staging.corp.cloud.google/work/cid/123",
        "https://gemini-preprod.corp.cloud.google/work/cid/123",
        // A new environment label needs no code change.
        "https://business-preprod.gemini.google/home",
    ];
    for url in allowed {
        assert!(
            is_allowed_gemini_enterprise_pre_production_host(&gurl(url)),
            "{url}"
        );
    }
}

/// `GeicUrlAllowlistTest.DisallowedPreProductionHosts`
#[test]
fn disallowed_pre_production_hosts() {
    let disallowed = [
        // Production hosts are not pre-production hosts.
        "https://business.gemini.google/home",
        "https://enterprise.gemini.google.com/home",
        "https://enterprise.gemini.cloud.google/cid/123",
        // Other products on the same parent domains.
        "https://gemini.google.com/home",
        "https://gemini.corp.google.com/work",
        "https://gemini-other.corp.google.com/work",
        "https://gemini-other.corp.cloud.google/work",
        "https://foo.gemini.google.com/home",
        "https://foo.corp.google.com/home",
        // Internal Gemini Enterprise `/work` host intentionally excluded from
        // the pre-production allowlist until needed.
        "https://gemini.corp.cloud.google/work",
        // Prefix without an environment label.
        "https://business-.gemini.google/home",
        "https://gemini-.corp.google.com/work",
        "https://ucs-.corp.google.com/home",
        // Nested labels.
        "https://a.business-staging.gemini.google/home",
        "https://a.gemini-staging.corp.google.com/work",
        "https://business-a.b.gemini.google/home",
        // Product prefix on the wrong parent domain.
        "https://business-staging.gemini.google.com/home",
        "https://gemini-staging.google.com/work",
        "https://ucs-widget.google.com/home",
        // Lookalike suffixes.
        "https://business-staging.gemini.google.evil.com/home",
        "https://ucs-widget.corp.google.com.evil.com/home",
        "https://localhost/home",
    ];
    for url in disallowed {
        assert!(
            !is_allowed_gemini_enterprise_pre_production_host(&gurl(url)),
            "{url}"
        );
    }
}

/// `GeicUrlAllowlistTest.DisallowedHosts`
#[test]
fn disallowed_hosts() {
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://example.com"
    )));
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://gemini.google.com/home"
    )));
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://localhost"
    )));
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://gemini.google/home"
    )));
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://sub.gemini.google/home"
    )));
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://sub.business.gemini.google/home"
    )));
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://sub.gemini.google.com/home"
    )));
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://cloud.google.com/home"
    )));
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://console.cloud.google.com/home"
    )));
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://foo.corp.google.com/"
    )));
}

/// `GeicUrlAllowlistTest.FinchGuestUrlDoesNotExpandAllowlist`. The C++ test sets
/// the `kGeicGuestURL` parameter first. The host checks read no feature, so the
/// port checks the same hosts without that setup.
#[test]
fn finch_guest_url_does_not_expand_allowlist() {
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://custom-host.corp.google.com/side-panel"
    )));
    assert!(!is_allowed_gemini_enterprise_pre_production_host(&gurl(
        "https://custom-host.corp.google.com/side-panel"
    )));
}

/// `GeicUrlAllowlistTest.BeforeFeatureListInit`. The C++ test makes any feature
/// read fail. The functions read no feature, so the port checks the results only.
#[test]
fn before_feature_list_init() {
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://example.com/home"
    )));
    assert!(is_allowed_gemini_enterprise_host(&gurl(
        "https://business.gemini.google/home"
    )));
    assert!(is_allowed_gemini_enterprise_pre_production_host(&gurl(
        "https://business-staging.gemini.google/home"
    )));
    assert!(parse_workforce_auth_portal_url(&gurl(
        "https://auth.cloud.google/signin/locations/global/\
         workforcePools/my-pool/providers/my-provider?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fhome%2Fcid%2F123"
    ))
    .is_ok());
}

/// `GeicUrlAllowlistTest.WorkforceAuthPortalHostsAreNeverDirectGeHosts`
#[test]
fn workforce_auth_portal_hosts_are_never_direct_ge_hosts() {
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://auth.cloud.google/signin"
    )));
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://auth.business.gemini.google/signin"
    )));
    assert!(!is_allowed_gemini_enterprise_host(&gurl(
        "https://auth.gemini-us.google/signin"
    )));
    assert!(!is_allowed_gemini_enterprise_pre_production_host(&gurl(
        "https://auth-staging.cloud.google/signin"
    )));
    assert!(!is_allowed_gemini_enterprise_pre_production_host(&gurl(
        "https://auth.corp.cloud.google/signin"
    )));
    assert!(!is_allowed_gemini_enterprise_pre_production_host(&gurl(
        "https://auth-staging.business-staging.gemini.google/signin"
    )));
}

/// `GeicUrlAllowlistTest.ParseWorkforceAuthPortalUrlValid`
#[test]
fn parse_workforce_auth_portal_url_valid() {
    let classic = parse_workforce_auth_portal_url(&gurl(
        "https://auth.cloud.google/signin/locations/global/\
         workforcePools/my-pool-1/providers/okta-saml?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fhome%2Fcid%2Fcfg-1&hl=en",
    ))
    .expect("classic");
    assert_eq!(
        classic.inner_url,
        gurl("https://vertexaisearch.cloud.google/home/cid/cfg-1")
    );
    assert_eq!(
        classic.workforce_provider,
        "locations/global/workforcePools/my-pool-1/providers/okta-saml"
    );

    // Optional trailing slash on the provider path is normalized.
    let trailing_slash = parse_workforce_auth_portal_url(&gurl(
        "https://auth.cloud.google/signin/locations/global/\
         workforcePools/my-pool-1/providers/okta-saml/?continueUrl=\
         https%3A%2F%2Fenterprise.gemini.cloud.google%2Fhome%2Fcid%2F\
         cfg-1&hl=en_US",
    ))
    .expect("trailing slash");
    assert_eq!(
        trailing_slash.inner_url,
        gurl("https://enterprise.gemini.cloud.google/home/cid/cfg-1")
    );
    assert_eq!(
        trailing_slash.workforce_provider,
        "locations/global/workforcePools/my-pool-1/providers/okta-saml"
    );

    let multi_provider = parse_workforce_auth_portal_url(&gurl(
        "https://auth.cloud.google/signin/?continueUrl=\
         https%3A%2F%2Fgemini.cloud.google%2Fhome%2Fcid%2Fcfg-1\
         %3Fidp%3Dstale-idp",
    ))
    .expect("multi provider");
    assert_eq!(
        multi_provider.inner_url,
        gurl("https://gemini.cloud.google/home/cid/cfg-1")
    );
    assert!(multi_provider.workforce_provider.is_empty());

    let enterprise_cid = parse_workforce_auth_portal_url(&gurl(
        "https://auth.cloud.google/signin/locations/global/\
         workforcePools/my-pool-1/providers/okta-saml?continueUrl=\
         https%3A%2F%2Fenterprise.gemini.cloud.google%2Fcid%2Fcfg-1",
    ))
    .expect("enterprise cid");
    assert_eq!(
        enterprise_cid.inner_url,
        gurl("https://enterprise.gemini.cloud.google/cid/cfg-1")
    );
    assert_eq!(
        enterprise_cid.workforce_provider,
        "locations/global/workforcePools/my-pool-1/providers/okta-saml"
    );

    let business = parse_workforce_auth_portal_url(&gurl(
        "https://auth.business.gemini.google/signin/locations/global/\
         workforcePools/biz-pool/providers/biz-idp?continueUrl=\
         https%3A%2F%2Fbusiness.gemini.google%2Fhome%2Fcid%2Fcfg-1",
    ))
    .expect("business");
    assert_eq!(
        business.inner_url,
        gurl("https://business.gemini.google/home/cid/cfg-1")
    );
    assert_eq!(
        business.workforce_provider,
        "locations/global/workforcePools/biz-pool/providers/biz-idp"
    );

    let il5 = parse_workforce_auth_portal_url(&gurl(
        "https://auth.gemini-us.google/signin/locations/global/\
         workforcePools/il5-pool/providers/il5-idp?continueUrl=\
         https%3A%2F%2Fvertexaisearch.gemini-us.google%2Fhome%2Fcid%2F\
         cfg-1",
    ))
    .expect("il5");
    assert_eq!(
        il5.inner_url,
        gurl("https://vertexaisearch.gemini-us.google/home/cid/cfg-1")
    );
    assert_eq!(
        il5.workforce_provider,
        "locations/global/workforcePools/il5-pool/providers/il5-idp"
    );
}

/// `GeicUrlAllowlistTest.ParsePreProductionWorkforceAuthPortalUrl`
#[test]
fn parse_pre_production_portal_url() {
    let corp_cloud = gurl(
        "https://auth-autopush.corp.cloud.google/signin/locations/global/\
         workforcePools/my-pool-1/providers/my-idp?continueUrl=\
         https%3A%2F%2Fucs-app-autopush.corp.cloud.google%2Fhome%2Fcid%2Fcfg-1",
    );
    let gemini_autopush = gurl(
        "https://auth-autopush.corp.cloud.google/signin/locations/global/\
         workforcePools/my-pool-1/providers/my-idp?continueUrl=\
         https%3A%2F%2Fgemini-autopush.corp.cloud.google%2Fwork%2Fcid%2Fcfg-1",
    );
    let gemini_staging = gurl(
        "https://auth-staging.corp.cloud.google/signin/locations/global/\
         workforcePools/my-pool-1/providers/my-idp?continueUrl=\
         https%3A%2F%2Fgemini-staging.corp.cloud.google%2Fwork%2Fcid%2Fcfg-1",
    );
    let gemini_preprod = gurl(
        "https://auth-staging.corp.cloud.google/signin/locations/global/\
         workforcePools/my-pool-1/providers/my-idp?continueUrl=\
         https%3A%2F%2Fgemini-preprod.corp.cloud.google%2Fwork%2Fcid%2Fcfg-1",
    );
    let staging_business = gurl(
        "https://auth-staging.business-staging.gemini.google/signin/locations/\
         global/workforcePools/my-pool-1/providers/my-idp?continueUrl=\
         https%3A%2F%2Fbusiness-staging.gemini.google%2Fside-panel",
    );
    let staging_il5 = gurl(
        "https://auth-staging.gemini-us.google/signin/locations/global/\
         workforcePools/my-pool-1/providers/my-idp?continueUrl=\
         https%3A%2F%2Fvertexaisearch-staging.gemini-us.google%2Fside-panel",
    );

    for url in [&corp_cloud, &gemini_autopush, &gemini_staging] {
        assert_eq!(
            parse_workforce_auth_portal_url(url).unwrap_err(),
            WorkforceAuthPortalUrlError::NotWorkforceAuthPortal
        );
    }
    assert_eq!(
        parse_workforce_auth_portal_url(&gemini_preprod).unwrap_err(),
        WorkforceAuthPortalUrlError::NotWorkforceAuthPortal
    );
    assert_eq!(
        parse_workforce_auth_portal_url(&staging_business).unwrap_err(),
        WorkforceAuthPortalUrlError::NotWorkforceAuthPortal
    );
    assert_eq!(
        parse_workforce_auth_portal_url(&staging_il5).unwrap_err(),
        WorkforceAuthPortalUrlError::NotWorkforceAuthPortal
    );

    assert!(parse_pre_production_workforce_auth_portal_url(&corp_cloud).is_ok());
    assert!(parse_pre_production_workforce_auth_portal_url(&gemini_autopush).is_ok());
    assert!(parse_pre_production_workforce_auth_portal_url(&gemini_staging).is_ok());
    assert!(parse_pre_production_workforce_auth_portal_url(&gemini_preprod).is_ok());
    assert!(parse_pre_production_workforce_auth_portal_url(&staging_business).is_ok());
    assert!(parse_pre_production_workforce_auth_portal_url(&staging_il5).is_ok());

    // Production `auth.cloud.google` does not unwrap pre-production
    // `.corp.cloud.google` hosts.
    let prod_portal_preprod_inner = gurl(
        "https://auth.cloud.google/signin/locations/global/\
         workforcePools/my-pool-1/providers/my-idp?continueUrl=\
         https%3A%2F%2Fgemini-autopush.corp.cloud.google%2Fwork%2Fcid%2Fcfg-1",
    );
    assert_eq!(
        parse_workforce_auth_portal_url(&prod_portal_preprod_inner).unwrap_err(),
        WorkforceAuthPortalUrlError::DisallowedInnerHost
    );
    assert_eq!(
        parse_pre_production_workforce_auth_portal_url(&prod_portal_preprod_inner).unwrap_err(),
        WorkforceAuthPortalUrlError::NotWorkforceAuthPortal
    );

    // 1P `.corp.google.com` inner hosts are rejected even when wrapped in a
    // pre-production Auth Portal.
    assert_eq!(
        parse_pre_production_workforce_auth_portal_url(&gurl(
            "https://auth-autopush.corp.cloud.google/signin/locations/\
             global/workforcePools/my-pool-1/providers/my-idp?continueUrl=\
             https%3A%2F%2Fgemini-autopush.corp.google.com%2Fwork%2Fcid%2F\
             cfg-1",
        ))
        .unwrap_err(),
        WorkforceAuthPortalUrlError::DisallowedInnerHost
    );
}

/// `GeicUrlAllowlistTest.ParseWorkforceAuthPortalUrlErrors`
#[test]
fn parse_workforce_auth_portal_url_errors() {
    let not_auth_portal = [
        "https://evil.com/signin",
        "https://auth-staging.cloud.google/signin?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
    ];
    for raw_url in not_auth_portal {
        assert_eq!(
            parse_workforce_auth_portal_url(&gurl(raw_url)).unwrap_err(),
            WorkforceAuthPortalUrlError::NotWorkforceAuthPortal,
            "{raw_url}"
        );
    }

    let invalid_urls = [
        "http://auth.cloud.google/signin?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.cloud.google:8443/signin?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://user:pass@auth.cloud.google/signin?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.cloud.google/select-session?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.cloud.google/signin//?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.cloud.google/signin/locations/global/workforcePools/\
         my-pool-1/providers/my-idp//?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.cloud.google/signin/locations/us-central1/workforcePools/\
         my-pool-1/providers/my-idp?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.cloud.google/signin/locations/global/workforcePools/\
         short/providers/my-idp?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.cloud.google/signin/locations/global/workforcePools/\
         1badpool/providers/my-idp?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.cloud.google/signin/locations/global/workforcePools/\
         my-pool-1/providers/abc?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.cloud.google/signin/locations/global/workforcePools/\
         my-pool-1/providers/MyIdp?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.cloud.google/signin",
        "https://auth.cloud.google/signin?continueUrl=",
        "https://auth.cloud.google/signin?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel&continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.cloud.google/signin?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%3A8443%2Fside-panel",
        "https://auth.cloud.google/signin?continueUrl=\
         https%3A%2F%2Fuser%3Apass%40vertexaisearch.cloud.google%2Fside-panel",
    ];
    for raw_url in invalid_urls {
        assert_eq!(
            parse_workforce_auth_portal_url(&gurl(raw_url)).unwrap_err(),
            WorkforceAuthPortalUrlError::InvalidUrl,
            "{raw_url}"
        );
    }

    assert_eq!(
        parse_workforce_auth_portal_url(&gurl(
            "https://auth.cloud.google/signin?continueUrl=\
             http%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel"
        ))
        .unwrap_err(),
        WorkforceAuthPortalUrlError::InnerUrlNotHttps
    );

    let disallowed_inner = [
        "https://auth.cloud.google/signin?continueUrl=\
         https%3A%2F%2Fevil.com%2Fside-panel",
        "https://auth.cloud.google/signin?continueUrl=\
         https%3A%2F%2Fauth.cloud.google%2Fsignin",
        "https://auth.cloud.google/signin?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google.com%2Fside-panel",
        "https://auth.cloud.google/signin?continueUrl=\
         https%3A%2F%2Fbusiness.gemini.google%2Fside-panel",
        "https://auth.cloud.google/signin?continueUrl=\
         https%3A%2F%2Fvertexaisearch.gemini-us.google%2Fside-panel",
        "https://auth.business.gemini.google/signin?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.gemini-us.google/signin?continueUrl=\
         https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
        "https://auth.gemini-us.google/signin?continueUrl=\
         https%3A%2F%2Fvertexaisearch-staging.gemini-us.google%2Fside-panel",
    ];
    for raw_url in disallowed_inner {
        assert_eq!(
            parse_workforce_auth_portal_url(&gurl(raw_url)).unwrap_err(),
            WorkforceAuthPortalUrlError::DisallowedInnerHost,
            "{raw_url}"
        );
    }
}

/// `GeicUrlAllowlistTest.IsPairedWorkforceAuthPortalOriginMatchesProdPortals`
#[test]
fn is_paired_workforce_auth_portal_origin_matches_prod_portals() {
    assert!(is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.cloud.google"),
        &gurl("https://vertexaisearch.cloud.google/side-panel?configId=123")
    ));
    assert!(is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.cloud.google"),
        &gurl("https://enterprise.gemini.cloud.google/side-panel")
    ));
    assert!(is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.cloud.google"),
        &gurl("https://gemini.cloud.google/side-panel")
    ));
    assert!(is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.business.gemini.google"),
        &gurl("https://business.gemini.google/side-panel?configId=123")
    ));
    assert!(is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.gemini-us.google"),
        &gurl("https://vertexaisearch.gemini-us.google/side-panel?configId=123")
    ));
}

/// `GeicUrlAllowlistTest.IsPairedWorkforceAuthPortalOriginRejectsCrossDomainAnd1P`
#[test]
fn is_paired_workforce_auth_portal_origin_rejects_cross_domain_and_1p() {
    // Cross-domain portal mismatch.
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.cloud.google"),
        &gurl("https://business.gemini.google/side-panel")
    ));
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.business.gemini.google"),
        &gurl("https://vertexaisearch.cloud.google/side-panel")
    ));
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.gemini-us.google"),
        &gurl("https://vertexaisearch.cloud.google/side-panel")
    ));

    // 1P Gaia `.google.com` hosts do not use Workforce Identity Auth Portals.
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.cloud.google"),
        &gurl("https://vertexaisearch.cloud.google.com/side-panel")
    ));
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.cloud.google"),
        &gurl("https://enterprise.gemini.google.com/side-panel")
    ));

    // Non-HTTPS, custom ports, opaque origins, or disallowed guest hosts.
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("http://auth.cloud.google"),
        &gurl("https://vertexaisearch.cloud.google/side-panel")
    ));
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.cloud.google:8443"),
        &gurl("https://vertexaisearch.cloud.google/side-panel")
    ));
    assert!(!is_paired_workforce_auth_portal_origin(
        &Origin::default(),
        &gurl("https://vertexaisearch.cloud.google/side-panel")
    ));
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.cloud.google"),
        &gurl("https://console.cloud.google/side-panel")
    ));
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://evil.com"),
        &gurl("https://vertexaisearch.cloud.google/side-panel")
    ));
}

/// `GeicUrlAllowlistTest.IsPairedWorkforceAuthPortalOriginMatchesPreProdPortals`
#[test]
fn is_paired_workforce_auth_portal_origin_matches_pre_prod_portals() {
    assert!(is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth-autopush.corp.cloud.google"),
        &gurl("https://ucs-app-autopush.corp.cloud.google/side-panel")
    ));
    assert!(is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth-autopush.corp.cloud.google"),
        &gurl("https://gemini-autopush.corp.cloud.google/work/cid/123/side-panel")
    ));
    assert!(is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth-staging.corp.cloud.google"),
        &gurl("https://gemini-staging.corp.cloud.google/work/cid/123/side-panel")
    ));
    assert!(is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth-staging.corp.cloud.google"),
        &gurl("https://gemini-preprod.corp.cloud.google/work/cid/123/side-panel")
    ));
    // Production `auth.cloud.google` does not pair with pre-production hosts,
    // and 1P `.corp.google.com` hosts do not pair with Workforce Auth Portals.
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth.cloud.google"),
        &gurl("https://gemini-autopush.corp.cloud.google/work/cid/123/side-panel")
    ));
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth-autopush.corp.cloud.google"),
        &gurl("https://gemini-autopush.corp.google.com/work/cid/123/side-panel")
    ));
    assert!(is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth-staging.business-staging.gemini.google"),
        &gurl("https://business-staging.gemini.google/side-panel")
    ));
    assert!(is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth-staging.gemini-us.google"),
        &gurl("https://vertexaisearch-staging.gemini-us.google/side-panel")
    ));

    // Pre-prod portal does not match mismatched pre-prod environment label.
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth-staging.business-staging.gemini.google"),
        &gurl("https://business-autopush.gemini.google/side-panel")
    ));
    // Pre-prod portal does not match a production guest host on the same parent
    // domain.
    assert!(!is_paired_workforce_auth_portal_origin(
        &origin_of("https://auth-staging.gemini-us.google"),
        &gurl("https://vertexaisearch.gemini-us.google/side-panel")
    ));
}

/// `GeicUrlAllowlistTest.IsWorkforceAuthPortalInteractiveSignInPathClassifiesEndpoints`
#[test]
fn is_workforce_auth_portal_interactive_sign_in_path_classifies_endpoints() {
    assert!(is_workforce_auth_portal_interactive_sign_in_path("/signin"));
    assert!(is_workforce_auth_portal_interactive_sign_in_path(
        "/signin/"
    ));
    assert!(is_workforce_auth_portal_interactive_sign_in_path(
        "/signin/locations/global/workforcePools/p/providers/idp"
    ));
    assert!(is_workforce_auth_portal_interactive_sign_in_path("/login"));
    assert!(is_workforce_auth_portal_interactive_sign_in_path(
        "/login/federated"
    ));
    assert!(is_workforce_auth_portal_interactive_sign_in_path("/reauth"));
    assert!(is_workforce_auth_portal_interactive_sign_in_path(
        "/reauth/challenge"
    ));

    // Silent 302 session-check/cookie-refresh endpoints are not interactive
    // sign-in paths.
    assert!(!is_workforce_auth_portal_interactive_sign_in_path(
        "/select-session"
    ));
    assert!(!is_workforce_auth_portal_interactive_sign_in_path(
        "/account-chooser"
    ));
    assert!(!is_workforce_auth_portal_interactive_sign_in_path(
        "/refreshcookies"
    ));
    assert!(!is_workforce_auth_portal_interactive_sign_in_path(
        "/submit"
    ));
    assert!(!is_workforce_auth_portal_interactive_sign_in_path(
        "/signin-other"
    ));
}

/// `GeicUrlAllowlistTest.BuildWorkforceSignInTabUrlConstructsExpectedTarget`
#[test]
fn build_workforce_sign_in_tab_url_constructs_expected_target() {
    let guest_url = gurl(
        "https://vertexaisearch.cloud.google/side-panel?\
         configId=cfg-1&idp=locations%2Fglobal%2FworkforcePools%2Fpool-1%2F\
         providers%2Fprovider-1&csesidx=42&hl=en",
    );

    // When intercepted on `/select-session` on the paired Auth Portal, updates
    // `continueUrl` (stripping stale `csesidx` and adding `auth_popout=1`) and
    // injects `provider_name` from the guest URL's `idp` param.
    let intercepted_select_session = gurl(
        "https://auth.cloud.google/select-session?\
         continueUrl=https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
    );
    let built = build_workforce_sign_in_tab_url(&guest_url, &intercepted_select_session);
    assert_eq!(
        built,
        gurl(
            "https://auth.cloud.google/select-session?\
             continueUrl=https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel\
             %3FconfigId%3Dcfg-1%26idp%3Dlocations%252Fglobal%252FworkforcePools\
             %252Fpool-1%252Fproviders%252Fprovider-1%26hl%3Den\
             %26auth_popout%3D1&\
             provider_name=locations%2Fglobal%2FworkforcePools%2Fpool-1%2F\
             providers%2Fprovider-1"
        )
    );

    // When intercepted on `/submit`, also injects `provider_name`.
    let intercepted_submit = gurl(
        "https://auth.cloud.google/submit?\
         continueUrl=https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
    );
    assert_eq!(
        build_workforce_sign_in_tab_url(&guest_url, &intercepted_submit),
        gurl(
            "https://auth.cloud.google/submit?\
             continueUrl=https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel\
             %3FconfigId%3Dcfg-1%26idp%3Dlocations%252Fglobal%252FworkforcePools\
             %252Fpool-1%252Fproviders%252Fprovider-1%26hl%3Den\
             %26auth_popout%3D1&\
             provider_name=locations%2Fglobal%2FworkforcePools%2Fpool-1%2F\
             providers%2Fprovider-1"
        )
    );

    // When intercepted on `/signin` or `/signin/`, rewrites the path to
    // `/signin/<workforce_provider>`.
    let intercepted_signin = gurl(
        "https://auth.cloud.google/signin?\
         continueUrl=https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel",
    );
    assert_eq!(
        build_workforce_sign_in_tab_url(&guest_url, &intercepted_signin),
        gurl(
            "https://auth.cloud.google/signin/locations/global/workforcePools/\
             pool-1/providers/provider-1?\
             continueUrl=https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel\
             %3FconfigId%3Dcfg-1%26idp%3Dlocations%252Fglobal%252FworkforcePools\
             %252Fpool-1%252Fproviders%252Fprovider-1%26hl%3Den\
             %26auth_popout%3D1"
        )
    );

    // When intercepted on `/account-chooser` on Gemini Business, updates
    // `continueUrl` without appending `provider_name`.
    let business_guest_url = gurl(
        "https://business.gemini.google/side-panel?\
         configId=cfg-1&idp=locations%2Fglobal%2FworkforcePools%2Fpool-1%2F\
         providers%2Fprovider-1&hl=en",
    );
    let intercepted_account_chooser = gurl(
        "https://auth.business.gemini.google/account-chooser?\
         continueUrl=https%3A%2F%2Fbusiness.gemini.google%2Fside-panel",
    );
    assert_eq!(
        build_workforce_sign_in_tab_url(&business_guest_url, &intercepted_account_chooser),
        gurl(
            "https://auth.business.gemini.google/account-chooser?\
             continueUrl=https%3A%2F%2Fbusiness.gemini.google%2Fside-panel\
             %3FconfigId%3Dcfg-1%26idp%3Dlocations%252Fglobal%252FworkforcePools\
             %252Fpool-1%252Fproviders%252Fprovider-1%26hl%3Den\
             %26auth_popout%3D1"
        )
    );

    // When `provider_name=` is present with an empty value, replaces it with
    // `workforce_provider`.
    let intercepted_empty_provider = gurl(
        "https://auth.cloud.google/select-session?\
         provider_name=&continueUrl=https%3A%2F%2Fvertexaisearch.cloud.google\
         %2Fside-panel",
    );
    assert_eq!(
        build_workforce_sign_in_tab_url(&guest_url, &intercepted_empty_provider),
        gurl(
            "https://auth.cloud.google/select-session?\
             provider_name=locations%2Fglobal%2FworkforcePools%2Fpool-1%2F\
             providers%2Fprovider-1&\
             continueUrl=https%3A%2F%2Fvertexaisearch.cloud.google%2Fside-panel\
             %3FconfigId%3Dcfg-1%26idp%3Dlocations%252Fglobal%252FworkforcePools\
             %252Fpool-1%252Fproviders%252Fprovider-1%26hl%3Den\
             %26auth_popout%3D1"
        )
    );

    // Nested non-HTTPS URLs (e.g. `blob:https://auth.cloud.google/...`) do not
    // match the Workforce Auth Portal and fall back to the guest URL.
    assert_eq!(
        build_workforce_sign_in_tab_url(
            &guest_url,
            &gurl("blob:https://auth.cloud.google/1234-5678")
        ),
        gurl(
            "https://vertexaisearch.cloud.google/side-panel?\
             configId=cfg-1&idp=locations%2Fglobal%2FworkforcePools%2F\
             pool-1%2Fproviders%2Fprovider-1&hl=en&auth_popout=1"
        )
    );

    // When no intercepted URL (or an external 3P IdP URL) is present, falls back
    // to the guest URL with `auth_popout=1` and `csesidx` stripped.
    let fallback = build_workforce_sign_in_tab_url(
        &guest_url,
        &gurl("https://login.microsoftonline.com/common/oauth2"),
    );
    assert_eq!(
        fallback,
        gurl(
            "https://vertexaisearch.cloud.google/side-panel?\
             configId=cfg-1&idp=locations%2Fglobal%2FworkforcePools%2F\
             pool-1%2Fproviders%2Fprovider-1&hl=en&auth_popout=1"
        )
    );
}
