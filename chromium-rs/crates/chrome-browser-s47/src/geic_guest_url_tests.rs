// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `geic_guest_url`: `geic_guest_url_unittest.cc`.

use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::geic_guest_url::*;

fn skills_url_for_spec(spec: &str) -> GURL {
    let guest_url = GeicGuestUrl::from_switch(spec, true).expect("valid switch URL");
    guest_url.skills_url()
}

/// `GeicGuestUrlTest.ConfigIdQuery`
#[test]
fn config_id_query() {
    // Extracts `configId` into `/home/cid/<configId>/r/skills`, strips
    // `configId`, `location`, `hl`, and `idp`, and preserves other query
    // parameters.
    assert_eq!(
        skills_url_for_spec(
            "https://business.gemini.google/side-panel?\
             configId=abc123&location=global&hl=en&mods=widget_staging_api_mod"
        ),
        gurl(
            "https://business.gemini.google/home/cid/abc123/r/skills?\
             mods=widget_staging_api_mod"
        )
    );
    assert_eq!(
        skills_url_for_spec(
            "https://vertexaisearch.cloud.google/side-panel?\
             configId=abc123&idp=locations%2Fglobal%2FworkforcePools\
             %2Fmy-pool-1%2Fproviders%2Fmy-idp"
        ),
        gurl("https://vertexaisearch.cloud.google/home/cid/abc123/r/skills")
    );
}

/// `GeicGuestUrlTest.CidInPath`
#[test]
fn cid_in_path() {
    // Gemini at Work URLs carry the cid in the path: keep everything up to
    // `/cid/<configId>` and append `/customize/skills`.
    assert_eq!(
        skills_url_for_spec("https://gemini.google.com/work/cid/abc123/side-panel"),
        gurl("https://gemini.google.com/work/cid/abc123/customize/skills")
    );
    assert_eq!(
        skills_url_for_spec("https://gemini.google.com/work/u/1/cid/abc123"),
        gurl("https://gemini.google.com/work/u/1/cid/abc123/customize/skills")
    );
    assert_eq!(
        skills_url_for_spec("https://gemini.cloud.google/cid/abc123/side-panel?hl=en"),
        gurl("https://gemini.cloud.google/cid/abc123/customize/skills")
    );
    assert_eq!(
        skills_url_for_spec(
            "https://gemini.cloud.google/work/us/cid/abc123/side-panel?\
             mods=x"
        ),
        gurl(
            "https://gemini.cloud.google/work/us/cid/abc123/customize/\
             skills?mods=x"
        )
    );
    // Repeated `/cid/` segments match the first `/cid/` segment.
    assert_eq!(
        skills_url_for_spec("https://gemini.cloud.google/work/cid/first/cid/second/side-panel"),
        gurl("https://gemini.cloud.google/work/cid/first/customize/skills")
    );
}

/// `GeicGuestUrlTest.MountRootWithoutCid`
#[test]
fn mount_root_without_cid() {
    // Gemini at Work paths without a cid resolve to the mount root (the server
    // redirects it to the user's instance).
    assert_eq!(
        skills_url_for_spec("https://gemini.google.com/work"),
        gurl("https://gemini.google.com/work")
    );
    assert_eq!(
        skills_url_for_spec("https://gemini.google.com/work/side-panel"),
        gurl("https://gemini.google.com/work")
    );
    assert_eq!(
        skills_url_for_spec("https://gemini.google.com/work/u/2/side-panel"),
        gurl("https://gemini.google.com/work/u/2")
    );
    assert_eq!(
        skills_url_for_spec("https://gemini.cloud.google/side-panel"),
        gurl("https://gemini.cloud.google/")
    );
    assert_eq!(
        skills_url_for_spec("https://gemini.cloud.google/work/side-panel"),
        gurl("https://gemini.cloud.google/work")
    );
    assert_eq!(
        skills_url_for_spec("https://gemini.cloud.google/u/1/side-panel"),
        gurl("https://gemini.cloud.google/u/1")
    );
    assert_eq!(
        skills_url_for_spec("https://enterprise.gemini.google.com/side-panel"),
        gurl("https://enterprise.gemini.google.com/")
    );
    assert_eq!(
        skills_url_for_spec("https://enterprise.gemini.cloud.google/side-panel"),
        gurl("https://enterprise.gemini.cloud.google/")
    );
}

/// `GeicGuestUrlTest.OtherUrls`
#[test]
fn other_urls() {
    // Other URLs without `configId` fall back to `/r/skills`.
    assert_eq!(
        skills_url_for_spec("https://business.gemini.google/side-panel?location=us&hl=fr"),
        gurl("https://business.gemini.google/r/skills")
    );
    assert_eq!(
        skills_url_for_spec("https://enterprise.gemini.cloud.google.com/side-panel"),
        gurl("https://enterprise.gemini.cloud.google.com/r/skills")
    );
}

/// `GeicGuestUrlTest.EmptySpecReturnsUnset`
#[test]
fn empty_spec_returns_unset() {
    assert_eq!(GeicGuestUrl::from_policy(""), Err(GuestUrlError::Unset));
    assert_eq!(GeicGuestUrl::from_finch(""), Err(GuestUrlError::Unset));
    assert_eq!(
        GeicGuestUrl::from_switch("", false),
        Err(GuestUrlError::Unset)
    );
    assert_eq!(
        GeicGuestUrl::from_switch("", true),
        Err(GuestUrlError::Unset)
    );
}

/// `GeicGuestUrlTest.PolicyAcceptsOnlyProductionHosts`
#[test]
fn policy_accepts_only_production_hosts() {
    let prod = GeicGuestUrl::from_policy("https://business.gemini.google/side-panel")
        .expect("production host");
    assert_eq!(
        prod.url(),
        &gurl("https://business.gemini.google/side-panel")
    );
    assert_eq!(prod.source(), GuestUrlSource::Policy);

    let allowed = [
        (
            "https://business.gemini.google/",
            "https://business.gemini.google/",
        ),
        (
            "https://enterprise.gemini.google.com/",
            "https://enterprise.gemini.google.com/side-panel",
        ),
        (
            "https://enterprise.gemini.cloud.google/",
            "https://enterprise.gemini.cloud.google/side-panel",
        ),
        (
            "https://enterprise.gemini.cloud.google.com/",
            "https://enterprise.gemini.cloud.google.com/",
        ),
        (
            "https://gemini.cloud.google/",
            "https://gemini.cloud.google/",
        ),
        (
            "https://vertexaisearch.cloud.google/",
            "https://vertexaisearch.cloud.google/",
        ),
        (
            "https://vertexaisearch.cloud.google.com/",
            "https://vertexaisearch.cloud.google.com/",
        ),
        (
            "https://vertexaisearch.gemini-us.google/",
            "https://vertexaisearch.gemini-us.google/",
        ),
        (
            "https://ucs-widget.corp.google.com/side-panel",
            "https://ucs-widget.corp.google.com/side-panel",
        ),
    ];
    for (input, expected) in allowed {
        let result = GeicGuestUrl::from_policy(input);
        let result = result.unwrap_or_else(|_| panic!("{input}"));
        assert_eq!(result.url(), &gurl(expected), "{input}");
    }

    let disallowed = [
        "not a url",
        "https://evil.com/side-panel",
        "https://ucs-widget-staging.corp.google.com/",
        "https://ucs-app-autopush.corp.google.com/side-panel",
        "https://gemini-autopush.corp.google.com/work/cid/123",
        "https://gemini-staging.corp.google.com/work/cid/123",
        "https://gemini-preprod.corp.google.com/work/cid/123",
        "https://gemini-autopush.corp.cloud.google/work/cid/123",
        "https://gemini-staging.corp.cloud.google/work/cid/123",
        "https://gemini-preprod.corp.cloud.google/work/cid/123",
        "https://business-staging.gemini.google/side-panel",
        "https://gemini.google.com/",
        "https://gemini.google.com/work/cid/123",
        "https://cloud.google.com.evil.com/",
        "https://vertexaisearch.cloud.google.evil.com/",
        "https://notcloud.google/",
        "https://notgemini.google.com/",
        "https://console.cloud.google.com/home",
        "https://storage.cloud.google/",
        "https://foo.corp.google.com/",
        "https://custom-host.corp.google.com/side-panel",
        "https://sub.business.gemini.google/",
        "https://sub.gemini.google.com/",
        "https://gemini.google/",
        "http://localhost:8080/side-panel",
        "https://localhost:8443/side-panel",
        "https://localhost.corp.google.com:10443/side-panel",
    ];
    for spec in disallowed {
        assert_eq!(
            GeicGuestUrl::from_policy(spec),
            Err(GuestUrlError::Invalid),
            "{spec}"
        );
    }
}

/// `GeicGuestUrlTest.FinchAcceptsPreProductionHosts`
#[test]
fn finch_accepts_pre_production_hosts() {
    let preprod = GeicGuestUrl::from_finch("https://ucs-widget-staging.corp.google.com/")
        .expect("pre-production host");
    assert_eq!(
        preprod.url(),
        &gurl("https://ucs-widget-staging.corp.google.com/")
    );
    assert_eq!(preprod.source(), GuestUrlSource::Finch);

    let autopush = GeicGuestUrl::from_finch("https://ucs-app-autopush.corp.google.com/side-panel")
        .expect("autopush host");
    assert_eq!(
        autopush.url(),
        &gurl("https://ucs-app-autopush.corp.google.com/side-panel")
    );

    let prod = GeicGuestUrl::from_finch("https://business.gemini.google/side-panel")
        .expect("production host");
    assert_eq!(prod.source(), GuestUrlSource::Finch);

    let disallowed = [
        "https://evil.com/side-panel",
        "https://gemini.google.com/work/cid/123",
        "https://foo.corp.google.com/side-panel",
        "https://custom-host.corp.google.com/side-panel",
        "https://a.business-staging.gemini.google/side-panel",
        "http://business-staging.gemini.google/side-panel",
        "https://user:pass@business-staging.gemini.google/side-panel",
        "https://localhost.corp.google.com:10443/side-panel",
    ];
    for spec in disallowed {
        assert_eq!(
            GeicGuestUrl::from_finch(spec),
            Err(GuestUrlError::Invalid),
            "{spec}"
        );
    }
}

/// `GeicGuestUrlTest.RejectsEmbeddedCredentialsAndInsecureSchemes`
#[test]
fn rejects_embedded_credentials_and_insecure_schemes() {
    let with_creds = [
        "https://user:pw@business.gemini.google/",
        "https://user@business.gemini.google/side-panel",
        "https://:pass@business.gemini.google/side-panel",
    ];
    for spec in with_creds {
        assert_eq!(
            GeicGuestUrl::from_policy(spec),
            Err(GuestUrlError::Invalid),
            "{spec}"
        );
        assert_eq!(
            GeicGuestUrl::from_finch(spec),
            Err(GuestUrlError::Invalid),
            "{spec}"
        );
        assert_eq!(
            GeicGuestUrl::from_switch(spec, false),
            Err(GuestUrlError::Invalid),
            "{spec}"
        );
        assert_eq!(
            GeicGuestUrl::from_switch(spec, true),
            Err(GuestUrlError::Invalid),
            "{spec}"
        );
    }

    let http = "http://business.gemini.google/side-panel";
    assert_eq!(GeicGuestUrl::from_policy(http), Err(GuestUrlError::Invalid));
    assert_eq!(GeicGuestUrl::from_finch(http), Err(GuestUrlError::Invalid));
    assert_eq!(
        GeicGuestUrl::from_switch(http, false),
        Err(GuestUrlError::Invalid)
    );
}

/// `GeicGuestUrlTest.SwitchAllowAnyHttpUrl`
#[test]
fn switch_allow_any_http_url() {
    let non_allowlisted = [
        "http://localhost:8001/",
        "http://127.0.0.1:8080/side-panel",
        "https://localhost:8443/side-panel",
        "https://localhost.corp.google.com:10443/side-panel",
        "https://custom-dev-host.internal:8443/side-panel",
    ];
    for spec in non_allowlisted {
        assert_eq!(
            GeicGuestUrl::from_switch(spec, false),
            Err(GuestUrlError::Invalid),
            "{spec}"
        );
    }

    let local = GeicGuestUrl::from_switch("http://localhost:8001/", true).expect("local");
    assert_eq!(local.url(), &gurl("http://localhost:8001/"));
    assert_eq!(local.source(), GuestUrlSource::Switch);

    let prod = GeicGuestUrl::from_switch("https://business.gemini.google/side-panel", false)
        .expect("production");
    assert_eq!(
        prod.url(),
        &gurl("https://business.gemini.google/side-panel")
    );
    assert_eq!(prod.source(), GuestUrlSource::Switch);

    let preprod = GeicGuestUrl::from_switch("https://ucs-widget-staging.corp.google.com/", false)
        .expect("pre-production");
    assert_eq!(preprod.source(), GuestUrlSource::Switch);

    let staging =
        GeicGuestUrl::from_switch("https://business-staging.gemini.google/side-panel", false)
            .expect("staging");
    assert_eq!(
        staging.url(),
        &gurl("https://business-staging.gemini.google/side-panel")
    );
    assert_eq!(staging.source(), GuestUrlSource::Switch);

    assert_eq!(
        GeicGuestUrl::from_switch("not a url", true),
        Err(GuestUrlError::Invalid)
    );
    assert_eq!(
        GeicGuestUrl::from_switch("ftp://localhost:8001/", true),
        Err(GuestUrlError::Invalid)
    );
    assert_eq!(
        GeicGuestUrl::from_switch("http://user:pw@localhost:8001/", true),
        Err(GuestUrlError::Invalid)
    );
}

/// `GeicGuestUrlTest.GetGuestUrlKey`
#[test]
fn get_guest_url_key() {
    let guest_url =
        GeicGuestUrl::from_policy("https://business.gemini.google/side-panel?configId=abc&hl=en")
            .expect("valid");
    assert_eq!(
        guest_url.get_guest_url_key(),
        "https://business.gemini.google/side-panel?configId=abc"
    );

    let guest_url =
        GeicGuestUrl::from_policy("https://business.gemini.google/side-panel").expect("valid");
    assert_eq!(
        guest_url.get_guest_url_key(),
        "https://business.gemini.google/side-panel"
    );
}

/// `GeicGuestUrlTest.GetGuestUrlKeyIgnoresJsMode`
#[test]
fn get_guest_url_key_ignores_js_mode() {
    let guest_url = GeicGuestUrl::from_finch(
        "https://ucs-widget-autopush.corp.google.com/side-panel?configId=abc&\
         location=global&mods=widget_staging_api_mod&jsmode=o",
    )
    .expect("valid");
    assert_eq!(
        guest_url.get_guest_url_key(),
        "https://ucs-widget-autopush.corp.google.com/side-panel?\
         configId=abc&location=global&mods=widget_staging_api_mod"
    );

    let guest_url =
        GeicGuestUrl::from_policy("https://business.gemini.google/side-panel?jsmode=du")
            .expect("valid");
    assert_eq!(
        guest_url.get_guest_url_key(),
        "https://business.gemini.google/side-panel"
    );
}

/// `GeicGuestUrlTest.CanonicalizesHomeCidAndDerivesSkillsUrl`
#[test]
fn canonicalizes_home_cid_and_derives_skills_url() {
    let url =
        GeicGuestUrl::from_policy("https://business.gemini.google/home/cid/123").expect("valid");
    assert_eq!(
        url.url(),
        &gurl("https://business.gemini.google/side-panel?configId=123")
    );
    assert_eq!(
        url.skills_url(),
        gurl("https://business.gemini.google/home/cid/123/r/skills")
    );

    let regional = GeicGuestUrl::from_policy("https://vertexaisearch.cloud.google/us/home/cid/123")
        .expect("valid");
    assert_eq!(
        regional.url(),
        &gurl(
            "https://vertexaisearch.cloud.google/side-panel?\
             configId=123&location=us"
        )
    );
    assert_eq!(
        regional.skills_url(),
        gurl("https://vertexaisearch.cloud.google/home/cid/123/r/skills")
    );

    let cases = [
        (
            "https://business.gemini.google/home/cid/abc123/",
            "https://business.gemini.google/side-panel?configId=abc123",
        ),
        (
            "https://business.gemini.google/home/cid/abc?foo=bar",
            "https://business.gemini.google/side-panel?foo=bar&configId=abc",
        ),
        (
            "https://business.gemini.google/home/cid/abc?configId=other",
            "https://business.gemini.google/side-panel?configId=abc",
        ),
        (
            "https://business.gemini.google/home/cid/abc&foo=bar",
            "https://business.gemini.google/side-panel?configId=abc%26foo%3Dbar",
        ),
        (
            "https://business.gemini.google/home/cid/abc#section",
            "https://business.gemini.google/side-panel?configId=abc#section",
        ),
        (
            "https://vertexaisearch.cloud.google/eu/home/cid/abc123/",
            "https://vertexaisearch.cloud.google/side-panel?\
             configId=abc123&location=eu",
        ),
        (
            "https://vertexaisearch.cloud.google/eu/home/cid/abc?foo=bar",
            "https://vertexaisearch.cloud.google/side-panel?\
             foo=bar&configId=abc&location=eu",
        ),
        (
            "https://vertexaisearch.cloud.google/eu/home/cid/abc#section",
            "https://vertexaisearch.cloud.google/side-panel?\
             configId=abc&location=eu#section",
        ),
    ];
    for (input, expected) in cases {
        let canonical = GeicGuestUrl::from_policy(input);
        let canonical = canonical.unwrap_or_else(|_| panic!("{input}"));
        assert_eq!(canonical.url(), &gurl(expected), "{input}");
    }
}

/// `GeicGuestUrlTest.LeavesNonHomeCidPathsAlone`
#[test]
fn leaves_non_home_cid_paths_alone() {
    let unchanged = [
        "https://business.gemini.google/side-panel?configId=abc",
        "https://business.gemini.google/home/cid/",
        "https://business.gemini.google/home/other/abc",
        "https://vertexaisearch.cloud.google/us/home/cid/",
        "https://vertexaisearch.cloud.google/us/home/other/abc",
        "https://vertexaisearch.cloud.google/a/b/home/cid/abc",
    ];
    for spec in unchanged {
        let result = GeicGuestUrl::from_policy(spec);
        let result = result.unwrap_or_else(|_| panic!("{spec}"));
        assert_eq!(result.url(), &gurl(spec), "{spec}");
    }
}

/// `GeicGuestUrlTest.UnwrapsWorkforceAuthPortalUrls`
#[test]
fn unwraps_workforce_auth_portal_urls() {
    let prod_portal = GeicGuestUrl::from_policy(
        "https://auth.cloud.google/signin/locations/global/workforcePools/\
         my-pool-1/providers/my-idp?continueUrl=https%3A%2F%2F\
         vertexaisearch.cloud.google%2Fhome%2Fcid%2F12345",
    )
    .expect("valid");
    assert_eq!(
        prod_portal.url(),
        &gurl(
            "https://vertexaisearch.cloud.google/side-panel?configId=12345\
             &idp=locations%2Fglobal%2FworkforcePools%2Fmy-pool-1%2F\
             providers%2Fmy-idp"
        )
    );
    assert_eq!(
        prod_portal.skills_url(),
        gurl("https://vertexaisearch.cloud.google/home/cid/12345/r/skills")
    );

    let portal_cases = [
        (
            "https://auth.cloud.google/signin/locations/global/workforcePools/\
             my-pool-1/providers/my-idp?continueUrl=https%3A%2F%2F\
             vertexaisearch.cloud.google%2Fus%2Fhome%2Fcid%2F12345",
            "https://vertexaisearch.cloud.google/side-panel?configId=12345&\
             location=us&idp=locations%2Fglobal%2FworkforcePools%2Fmy-pool-1%2F\
             providers%2Fmy-idp",
        ),
        (
            "https://auth.cloud.google/signin/?continueUrl=https%3A%2F%2F\
             vertexaisearch.cloud.google%2Fhome%2Fcid%2F12345%3Fidp%3Dstale-idp",
            "https://vertexaisearch.cloud.google/side-panel?configId=12345",
        ),
        (
            "https://auth.business.gemini.google/signin/locations/global/\
             workforcePools/biz-pool/providers/biz-idp/?continueUrl=https%3A%2F%2F\
             business.gemini.google%2Fhome%2Fcid%2F12345",
            "https://business.gemini.google/side-panel?configId=12345&\
             idp=locations%2Fglobal%2FworkforcePools%2Fbiz-pool%2Fproviders%2F\
             biz-idp",
        ),
        (
            "https://auth.gemini-us.google/signin/locations/global/workforcePools/\
             il5-pool/providers/il5-idp?continueUrl=https%3A%2F%2F\
             vertexaisearch.gemini-us.google%2Fhome%2Fcid%2F12345",
            "https://vertexaisearch.gemini-us.google/side-panel?configId=12345&\
             idp=locations%2Fglobal%2FworkforcePools%2Fil5-pool%2Fproviders%2F\
             il5-idp",
        ),
        (
            "https://auth.cloud.google/signin/locations/global/workforcePools/\
             my-pool-1/providers/new-idp?continueUrl=https%3A%2F%2F\
             vertexaisearch.cloud.google%2Fside-panel%3FconfigId%3D123%26\
             idp%3Dold-idp",
            "https://vertexaisearch.cloud.google/side-panel?configId=123&\
             idp=locations%2Fglobal%2FworkforcePools%2Fmy-pool-1%2Fproviders%2F\
             new-idp",
        ),
        (
            "https://auth.cloud.google/signin/locations/global/workforcePools/\
             my-pool-1/providers/my-idp?continueUrl=https%3A%2F%2F\
             enterprise.gemini.cloud.google%2Fcid%2F12345",
            "https://enterprise.gemini.cloud.google/cid/12345/side-panel?\
             idp=locations%2Fglobal%2FworkforcePools%2Fmy-pool-1%2Fproviders%2F\
             my-idp",
        ),
        (
            "https://auth.cloud.google/signin/locations/global/workforcePools/\
             my-pool-1/providers/my-idp?continueUrl=https%3A%2F%2F\
             enterprise.gemini.cloud.google%2Fhome%2Fcid%2F12345",
            "https://enterprise.gemini.cloud.google/side-panel?configId=12345&\
             idp=locations%2Fglobal%2FworkforcePools%2Fmy-pool-1%2Fproviders%2F\
             my-idp",
        ),
    ];
    for (input, expected) in portal_cases {
        let unwrapped = GeicGuestUrl::from_policy(input);
        let unwrapped = unwrapped.unwrap_or_else(|_| panic!("{input}"));
        assert_eq!(unwrapped.url(), &gurl(expected), "{input}");
    }

    let pre_prod_portal = "https://auth-autopush.corp.cloud.google/signin/locations/global/\
         workforcePools/my-pool-1/providers/my-idp?continueUrl=https%3A%2F%2F\
         ucs-app-autopush.corp.cloud.google%2Fhome%2Fcid%2F12345";
    let expected_pre_prod_url = "https://ucs-app-autopush.corp.cloud.google/side-panel?\
         configId=12345&idp=locations%2Fglobal%2FworkforcePools%2F\
         my-pool-1%2Fproviders%2Fmy-idp";
    assert_eq!(
        GeicGuestUrl::from_policy(pre_prod_portal),
        Err(GuestUrlError::Invalid)
    );

    let finch_portal = GeicGuestUrl::from_finch(pre_prod_portal).expect("finch");
    assert_eq!(finch_portal.url(), &gurl(expected_pre_prod_url));

    let switch_portal = GeicGuestUrl::from_switch(pre_prod_portal, false).expect("switch");
    assert_eq!(switch_portal.url(), &gurl(expected_pre_prod_url));
}

/// `GeicGuestUrlTest.EnterpriseAndPreProdCidUrlsCanonicalizeAndDeriveSkillsUrl`
#[test]
fn enterprise_and_pre_prod_cid_urls_canonicalize_and_derive_skills_url() {
    // Prod 1P: enterprise.gemini.google.com/cid/<cid>.
    let prod_1p = GeicGuestUrl::from_policy("https://enterprise.gemini.google.com/cid/cfg-1?hl=en")
        .expect("valid");
    assert_eq!(
        prod_1p.url(),
        &gurl(
            "https://enterprise.gemini.google.com/cid/cfg-1/side-panel?\
             hl=en"
        )
    );
    assert_eq!(
        prod_1p.skills_url(),
        gurl("https://enterprise.gemini.google.com/cid/cfg-1/customize/skills")
    );

    // Legacy /home/cid/<cid> on enterprise.gemini.google.com is preserved.
    let legacy_1p =
        GeicGuestUrl::from_policy("https://enterprise.gemini.google.com/home/cid/cfg-1")
            .expect("valid");
    assert_eq!(
        legacy_1p.url(),
        &gurl("https://enterprise.gemini.google.com/side-panel?configId=cfg-1")
    );
    assert_eq!(
        legacy_1p.skills_url(),
        gurl("https://enterprise.gemini.google.com/home/cid/cfg-1/r/skills")
    );

    // Prod 3P (BYOID): unwrapped from auth.cloud.google, rewritten to
    // /cid/<cid>/side-panel with ?idp=<provider>.
    let prod_3p = GeicGuestUrl::from_policy(
        "https://auth.cloud.google/signin/locations/global/workforcePools/\
         my-pool/providers/my-idp?continueUrl=https%3A%2F%2F\
         enterprise.gemini.cloud.google%2Fcid%2Fcfg-1",
    )
    .expect("valid");
    assert_eq!(
        prod_3p.url(),
        &gurl(
            "https://enterprise.gemini.cloud.google/cid/cfg-1/side-panel?\
             idp=locations%2Fglobal%2FworkforcePools%2Fmy-pool%2Fproviders%2F\
             my-idp"
        )
    );
    assert_eq!(
        prod_3p.skills_url(),
        gurl("https://enterprise.gemini.cloud.google/cid/cfg-1/customize/skills")
    );

    // Pre-prod 1P and 3P (autopush, staging, preprod) are rejected by Policy
    // and accepted by Finch and Switch.
    let pre_prod_cases = [
        (
            "https://gemini-autopush.corp.google.com/work/cid/cfg-1",
            "https://gemini-autopush.corp.google.com/work/cid/cfg-1/side-panel",
            "https://gemini-autopush.corp.google.com/work/cid/cfg-1/customize/skills",
        ),
        (
            "https://gemini-staging.corp.google.com/work/cid/cfg-1?hl=en_US&apiEnv=staging",
            "https://gemini-staging.corp.google.com/work/cid/cfg-1/side-panel?\
             hl=en_US&apiEnv=staging",
            "https://gemini-staging.corp.google.com/work/cid/cfg-1/customize/\
             skills?apiEnv=staging",
        ),
        (
            "https://gemini-preprod.corp.google.com/work/cid/cfg-1",
            "https://gemini-preprod.corp.google.com/work/cid/cfg-1/side-panel",
            "https://gemini-preprod.corp.google.com/work/cid/cfg-1/customize/skills",
        ),
        (
            "https://auth-autopush.corp.cloud.google/signin/locations/global/\
             workforcePools/my-pool/providers/my-idp?continueUrl=https%3A%2F%2F\
             gemini-autopush.corp.cloud.google%2Fwork%2Fcid%2Fcfg-1",
            "https://gemini-autopush.corp.cloud.google/work/cid/cfg-1/side-panel?\
             idp=locations%2Fglobal%2FworkforcePools%2Fmy-pool%2Fproviders%2F\
             my-idp",
            "https://gemini-autopush.corp.cloud.google/work/cid/cfg-1/customize/skills",
        ),
        (
            "https://auth-staging.corp.cloud.google/signin/locations/global/\
             workforcePools/my-pool/providers/my-idp?continueUrl=https%3A%2F%2F\
             gemini-staging.corp.cloud.google%2Fwork%2Fcid%2Fcfg-1",
            "https://gemini-staging.corp.cloud.google/work/cid/cfg-1/side-panel?\
             idp=locations%2Fglobal%2FworkforcePools%2Fmy-pool%2Fproviders%2F\
             my-idp",
            "https://gemini-staging.corp.cloud.google/work/cid/cfg-1/customize/skills",
        ),
        (
            "https://auth-staging.corp.cloud.google/signin/locations/global/\
             workforcePools/my-pool/providers/my-idp?continueUrl=https%3A%2F%2F\
             gemini-preprod.corp.cloud.google%2Fwork%2Fcid%2Fcfg-1",
            "https://gemini-preprod.corp.cloud.google/work/cid/cfg-1/side-panel?\
             idp=locations%2Fglobal%2FworkforcePools%2Fmy-pool%2Fproviders%2F\
             my-idp",
            "https://gemini-preprod.corp.cloud.google/work/cid/cfg-1/customize/skills",
        ),
    ];
    for (input, expected_url, expected_skills_url) in pre_prod_cases {
        assert_eq!(
            GeicGuestUrl::from_policy(input),
            Err(GuestUrlError::Invalid),
            "{input}"
        );

        let finch = GeicGuestUrl::from_finch(input);
        let finch = finch.unwrap_or_else(|_| panic!("{input}"));
        assert_eq!(finch.url(), &gurl(expected_url), "{input}");
        assert_eq!(finch.skills_url(), gurl(expected_skills_url), "{input}");

        let from_switch = GeicGuestUrl::from_switch(input, false);
        let from_switch = from_switch.unwrap_or_else(|_| panic!("{input}"));
        assert_eq!(from_switch.url(), &gurl(expected_url), "{input}");
    }
}

/// `GeicGuestUrlTest.Equality`
#[test]
fn equality() {
    let spec = "https://business.gemini.google/side-panel";
    let policy = GeicGuestUrl::from_policy(spec);
    let finch = GeicGuestUrl::from_finch(spec);
    let policy = policy.expect("policy");
    let finch = finch.expect("finch");

    let copy = policy.clone();
    assert_eq!(copy, policy);
    assert_eq!(policy, GeicGuestUrl::from_policy(spec).expect("policy"));
    // Same URL from a different source compares unequal.
    assert_eq!(policy.url(), finch.url());
    assert_ne!(policy, finch);
}

/// `GeicGuestUrlTest.CanonicalizeGuestUrlRewritesStandaloneLandingPaths`
#[test]
fn canonicalize_guest_url_rewrites_standalone_landing_paths() {
    let cases = [
        // Classic UCS paths.
        (
            "https://business.gemini.google/home/cid/abc123?csesidx=7&mods=",
            "https://business.gemini.google/side-panel?csesidx=7&mods=&configId=abc123",
        ),
        (
            "https://business.gemini.google/eu/home/cid/abc123/?csesidx=7",
            "https://business.gemini.google/side-panel?\
             csesidx=7&configId=abc123&location=eu",
        ),
        // Sobi / Gemini Enterprise UI paths.
        (
            "https://business.gemini.google/work/cid/abc123?csesidx=7&mods=&apiEnv=prod",
            "https://business.gemini.google/work/cid/abc123/side-panel?\
             csesidx=7&mods=&apiEnv=prod",
        ),
        (
            "https://business.gemini.google/work/eu/cid/abc123/?csesidx=1",
            "https://business.gemini.google/work/eu/cid/abc123/side-panel?csesidx=1",
        ),
        (
            "https://business.gemini.google/work/u/1/cid/abc123",
            "https://business.gemini.google/work/u/1/cid/abc123/side-panel",
        ),
        (
            "https://business.gemini.google/work/u/1/us/cid/abc123/#frag",
            "https://business.gemini.google/work/u/1/us/cid/abc123/side-panel#frag",
        ),
        (
            "https://business.gemini.google/gemini-enterprise/cid/abc123",
            "https://business.gemini.google/gemini-enterprise/cid/abc123/side-panel",
        ),
        (
            "https://gemini.cloud.google/cid/abc123",
            "https://gemini.cloud.google/cid/abc123/side-panel",
        ),
        (
            "https://gemini.cloud.google/u/1/cid/abc123/",
            "https://gemini.cloud.google/u/1/cid/abc123/side-panel",
        ),
        (
            "https://gemini.cloud.google/us/cid/abc123",
            "https://gemini.cloud.google/us/cid/abc123/side-panel",
        ),
        (
            "https://enterprise.gemini.google.com/cid/abc123",
            "https://enterprise.gemini.google.com/cid/abc123/side-panel",
        ),
        (
            "https://enterprise.gemini.google.com/cid/abc123/",
            "https://enterprise.gemini.google.com/cid/abc123/side-panel",
        ),
        (
            "https://enterprise.gemini.google.com/cid/abc123/side-panel/",
            "https://enterprise.gemini.google.com/cid/abc123/side-panel",
        ),
        (
            "https://enterprise.gemini.google.com/side-panel/",
            "https://enterprise.gemini.google.com/side-panel",
        ),
        (
            "https://enterprise.gemini.cloud.google/cid/abc123/side-panel/",
            "https://enterprise.gemini.cloud.google/cid/abc123/side-panel",
        ),
        (
            "https://business.gemini.google/work/cid/abc123/side-panel/?hl=en",
            "https://business.gemini.google/work/cid/abc123/side-panel?hl=en",
        ),
        (
            "https://business.gemini.google/side-panel/?configId=abc123",
            "https://business.gemini.google/side-panel?configId=abc123",
        ),
        // Bare mount roots on identity-routed enterprise hosts.
        (
            "https://enterprise.gemini.google.com",
            "https://enterprise.gemini.google.com/side-panel",
        ),
        (
            "https://enterprise.gemini.google.com/",
            "https://enterprise.gemini.google.com/side-panel",
        ),
        (
            "https://enterprise.gemini.google.com/u/1",
            "https://enterprise.gemini.google.com/u/1/side-panel",
        ),
        (
            "https://enterprise.gemini.google.com/u/1/?hl=en",
            "https://enterprise.gemini.google.com/u/1/side-panel?hl=en",
        ),
        (
            "https://enterprise.gemini.google.com/work",
            "https://enterprise.gemini.google.com/work/side-panel",
        ),
        (
            "https://enterprise.gemini.google.com/work/",
            "https://enterprise.gemini.google.com/work/side-panel",
        ),
        (
            "https://enterprise.gemini.google.com/work/u/2/",
            "https://enterprise.gemini.google.com/work/u/2/side-panel",
        ),
        (
            "https://enterprise.gemini.cloud.google/",
            "https://enterprise.gemini.cloud.google/side-panel",
        ),
        (
            "https://enterprise.gemini.cloud.google/?idp=my-idp#frag",
            "https://enterprise.gemini.cloud.google/side-panel?idp=my-idp#frag",
        ),
        (
            "https://enterprise-autopush.gemini.google.com/",
            "https://enterprise-autopush.gemini.google.com/side-panel",
        ),
        (
            "https://gemini.cloud.google/work",
            "https://gemini.cloud.google/work/side-panel",
        ),
        (
            "https://gemini.cloud.google/work/",
            "https://gemini.cloud.google/work/side-panel",
        ),
        (
            "https://gemini.cloud.google/work/u/1/",
            "https://gemini.cloud.google/work/u/1/side-panel",
        ),
        (
            "https://gemini.google.com/work",
            "https://gemini.google.com/work/side-panel",
        ),
        (
            "https://gemini-autopush.corp.google.com/work",
            "https://gemini-autopush.corp.google.com/work/side-panel",
        ),
        (
            "https://gemini-autopush.corp.cloud.google/work/?hl=en",
            "https://gemini-autopush.corp.cloud.google/work/side-panel?hl=en",
        ),
        (
            "https://enterprise.gemini.google.com/us/cid/abc123/",
            "https://enterprise.gemini.google.com/us/cid/abc123/side-panel",
        ),
        (
            "https://enterprise.gemini.cloud.google/cid/abc123",
            "https://enterprise.gemini.cloud.google/cid/abc123/side-panel",
        ),
        (
            "https://gemini-autopush.corp.google.com/work/cid/abc123",
            "https://gemini-autopush.corp.google.com/work/cid/abc123/side-panel",
        ),
        (
            "https://gemini-staging.corp.google.com/work/cid/abc123?hl=en&apiEnv=staging",
            "https://gemini-staging.corp.google.com/work/cid/abc123/side-panel?\
             hl=en&apiEnv=staging",
        ),
        (
            "https://gemini-preprod.corp.cloud.google/work/cid/abc123/",
            "https://gemini-preprod.corp.cloud.google/work/cid/abc123/side-panel",
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(
            canonicalize_guest_url(&gurl(input)),
            gurl(expected),
            "{input}"
        );
    }
}

/// `GeicGuestUrlTest.CanonicalizeGuestUrlLeavesSubpathsAndCanonicalUrlsAlone`
#[test]
fn canonicalize_guest_url_leaves_subpaths_and_canonical_urls_alone() {
    assert_eq!(canonicalize_guest_url(&gurl("not a url")), GURL::default());

    let unchanged = [
        "https://business.gemini.google/",
        "https://business.gemini.google/admin/",
        "https://business.gemini.google/side-panel?configId=abc123&hl=en",
        "https://business.gemini.google/home/cid/abc123/r/skills",
        "https://business.gemini.google/eu/home/cid/abc123/r/agent/ag1/session/-",
        "https://business.gemini.google/home/cid/abc123//",
        "https://business.gemini.google/work/cid/abc123/side-panel",
        "https://business.gemini.google/work/cid/abc123/customize/skills",
        "https://business.gemini.google/work/cid/abc123/sessions/s1",
        "https://business.gemini.google/work/cid/",
        "https://business.gemini.google/a/b/cid/abc123",
        "https://business.gemini.google/a/b/home/cid/abc123",
        "https://enterprise.gemini.google.com/side-panel",
        "https://enterprise.gemini.google.com/cid/abc123/side-panel",
        "https://enterprise.gemini.google.com/cid/abc123/side-panel//",
        "https://enterprise.gemini.google.com/admin/",
        "https://enterprise.gemini.cloud.google.com/",
        "https://enterprise-a.b.gemini.google.com/",
        "https://business.gemini.google/foo-side-panel/",
        // Consumer Gemini bare roots and unrelated subpaths must not be
        // rewritten.
        "https://gemini.cloud.google/",
        "https://gemini.cloud.google/u/1",
        "https://gemini.google.com/",
        "https://gemini.google.com/u/1",
        "https://gemini-autopush.corp.google.com/",
        "https://gemini-autopush.corp.cloud.google/",
        "https://ucs-widget.corp.google.com/",
        "https://ucs-widget.corp.google.com/work",
    ];
    for spec in unchanged {
        assert_eq!(canonicalize_guest_url(&gurl(spec)), gurl(spec), "{spec}");
    }
}

/// `GeicGuestUrlTest.GetClientTypeClassicUrls`
#[test]
fn get_client_type_classic_urls() {
    assert_eq!(GeicGuestClientType::Unspecified as i32, 0);
    assert_eq!(GeicGuestClientType::Classic as i32, 1);
    assert_eq!(GeicGuestClientType::GeminiAgent as i32, 2);
    assert_eq!(GeicGuestClientType::Unrecognized as i32, 3);

    // (spec, use_finch)
    let cases: [(&str, bool); 10] = [
        ("https://business.gemini.google/side-panel", false),
        ("https://business.gemini.google/side-panel/", false),
        (
            "https://business.gemini.google/side-panel?configId=abc123&location=global&hl=en",
            false,
        ),
        (
            "https://enterprise.gemini.cloud.google.com/side-panel",
            false,
        ),
        (
            "https://ucs-widget.corp.google.com/side-panel?configId=test&hl=en",
            false,
        ),
        (
            "https://ucs-widget.corp.google.com/side-panel#section",
            false,
        ),
        // Canonicalized from `/home/cid/<cid>` and `/<location>/home/cid/<cid>`.
        ("https://business.gemini.google/home/cid/123", false),
        ("https://vertexaisearch.cloud.google/us/home/cid/123", false),
        (
            "https://auth.cloud.google/signin/locations/global/workforcePools/\
             my-pool-1/providers/my-idp?continueUrl=https%3A%2F%2F\
             vertexaisearch.cloud.google%2Fhome%2Fcid%2F12345",
            false,
        ),
        ("https://ucs-app-autopush.corp.google.com/side-panel", true),
    ];
    for (spec, use_finch) in cases {
        let guest_url = if use_finch {
            GeicGuestUrl::from_finch(spec)
        } else {
            GeicGuestUrl::from_policy(spec)
        };
        let guest_url = guest_url.unwrap_or_else(|_| panic!("{spec}"));
        assert_ne!(
            guest_url.get_client_type(),
            GeicGuestClientType::Unspecified,
            "{spec}"
        );
        assert_eq!(
            guest_url.get_client_type(),
            GeicGuestClientType::Classic,
            "{spec}"
        );
    }
}

/// `GeicGuestUrlTest.GetClientTypeGeminiAgentCidUrls`
#[test]
fn get_client_type_gemini_agent_cid_urls() {
    let policy_urls = [
        "https://business.gemini.google/gemini-enterprise/cid/abc123/side-panel",
        "https://business.gemini.google/gemini-enterprise/cid/abc123/side-panel/",
        "https://business.gemini.google/gemini-enterprise/eu/cid/abc-123/side-panel?hl=en",
        "https://gemini.cloud.google/work/cid/abc123/side-panel",
        "https://gemini.cloud.google/work/cid/abc123/side-panel/",
        "https://gemini.cloud.google/work/us/cid/abc123/side-panel?mods=x",
        "https://gemini.cloud.google/work/u/1/cid/abc123/side-panel",
        "https://gemini.cloud.google/cid/abc123/side-panel?hl=en",
        // Canonicalized from standalone Gemini Agent landing paths.
        "https://gemini.cloud.google/cid/abc123",
        "https://business.gemini.google/gemini-enterprise/cid/abc123/",
        "https://gemini.cloud.google/work/u/1/us/cid/abc123",
    ];
    for spec in policy_urls {
        let guest_url = GeicGuestUrl::from_policy(spec);
        let guest_url = guest_url.unwrap_or_else(|_| panic!("{spec}"));
        assert_ne!(
            guest_url.get_client_type(),
            GeicGuestClientType::Unspecified,
            "{spec}"
        );
        assert_eq!(
            guest_url.get_client_type(),
            GeicGuestClientType::GeminiAgent,
            "{spec}"
        );
    }

    let finch_url = GeicGuestUrl::from_finch(
        "https://ucs-widget-autopush.corp.google.com/work/cid/abc123/side-panel",
    )
    .expect("finch");
    assert_eq!(
        finch_url.get_client_type(),
        GeicGuestClientType::GeminiAgent
    );

    let finch_trailing_slash = GeicGuestUrl::from_finch(
        "https://ucs-widget-autopush.corp.google.com/work/cid/abc123/side-panel/",
    )
    .expect("finch trailing slash");
    assert_eq!(
        finch_trailing_slash.get_client_type(),
        GeicGuestClientType::GeminiAgent
    );

    let switch_url =
        GeicGuestUrl::from_switch("https://gemini.google.com/work/cid/abc123/side-panel", true)
            .expect("switch");
    assert_eq!(
        switch_url.get_client_type(),
        GeicGuestClientType::GeminiAgent
    );
}

/// `GeicGuestUrlTest.GetClientTypeGeminiAgentMountUrlsWithoutCid`
#[test]
fn get_client_type_gemini_agent_mount_urls_without_cid() {
    let policy_urls = [
        "https://gemini.cloud.google/work/u/0/side-panel",
        "https://gemini.cloud.google/work/u/0/side-panel/",
        "https://gemini.cloud.google/work/u/12/side-panel?hl=en",
        "https://gemini.cloud.google/work/side-panel",
        "https://gemini.cloud.google/work/side-panel/",
        "https://gemini.cloud.google/u/1/side-panel",
        "https://business.gemini.google/gemini-enterprise/side-panel",
        "https://business.gemini.google/gemini-enterprise/side-panel/",
        "https://business.gemini.google/gemini-enterprise/u/2/side-panel",
        // Hosts whose root catch-all serves Gemini Agent at bare `/side-panel`.
        "https://enterprise.gemini.google.com/",
        "https://enterprise.gemini.google.com/side-panel",
        "https://enterprise.gemini.google.com/side-panel/",
        "https://enterprise.gemini.google.com/home/cid/123",
        "https://enterprise.gemini.cloud.google/",
        "https://enterprise.gemini.cloud.google/side-panel",
        "https://enterprise.gemini.cloud.google/side-panel/",
        "https://gemini.cloud.google/side-panel",
        "https://gemini.cloud.google/side-panel/",
    ];
    for spec in policy_urls {
        let guest_url = GeicGuestUrl::from_policy(spec);
        let guest_url = guest_url.unwrap_or_else(|_| panic!("{spec}"));
        assert_ne!(
            guest_url.get_client_type(),
            GeicGuestClientType::Unspecified,
            "{spec}"
        );
        assert_eq!(
            guest_url.get_client_type(),
            GeicGuestClientType::GeminiAgent,
            "{spec}"
        );
    }

    let preprod_root =
        GeicGuestUrl::from_finch("https://enterprise-autopush.gemini.google.com/").expect("root");
    assert_eq!(
        preprod_root.url(),
        &gurl("https://enterprise-autopush.gemini.google.com/side-panel")
    );
    assert_eq!(
        preprod_root.get_client_type(),
        GeicGuestClientType::GeminiAgent
    );

    let switch_url =
        GeicGuestUrl::from_switch("https://gemini.google.com/work/u/0/side-panel", true)
            .expect("switch");
    assert_eq!(
        switch_url.get_client_type(),
        GeicGuestClientType::GeminiAgent
    );
}

/// `GeicGuestUrlTest.GetClientTypeUnrecognizedUrls`
#[test]
fn get_client_type_unrecognized_urls() {
    let policy_urls = [
        // Bare root and non-side-panel routes.
        "https://business.gemini.google/",
        "https://business.gemini.google/home/cid/",
        "https://vertexaisearch.cloud.google/a/b/home/cid/abc",
        "https://business.gemini.google/work/cid/",
        "https://business.gemini.google/gemini-enterprise/cid/abc123/sessions/42",
        // Double trailing slashes, extra segments, and malformed/unrecognized
        // prefixes.
        "https://business.gemini.google/side-panel//",
        "https://business.gemini.google/side-panel/settings",
        "https://gemini.cloud.google/work/cid/abc123/side-panel//",
        "https://gemini.cloud.google/work/cid/abc123//side-panel",
        "https://business.gemini.google//side-panel",
        "https://gemini.cloud.google/work//side-panel",
        "https://gemini.cloud.google/work/u/side-panel",
        "https://gemini.cloud.google/work/u/0/extra/side-panel",
        "https://gemini.cloud.google/work/cid/abc/extra/side-panel",
        "https://gemini.cloud.google/a/b/cid/abc123/side-panel",
        "https://gemini.cloud.google/cid//side-panel",
        "https://gemini.cloud.google//cid/abc123/side-panel",
        "https://gemini.cloud.google/work/cid/abc/side-panel/extra",
        "https://gemini.cloud.google/work/u//side-panel",
        "https://gemini.cloud.google/work/u/abc/side-panel",
        "https://business.gemini.google/unknown/side-panel",
        "https://business.gemini.google/not-side-panel",
    ];
    for spec in policy_urls {
        let guest_url = GeicGuestUrl::from_policy(spec);
        let guest_url = guest_url.unwrap_or_else(|_| panic!("{spec}"));
        assert_ne!(
            guest_url.get_client_type(),
            GeicGuestClientType::Unspecified,
            "{spec}"
        );
        assert_eq!(
            guest_url.get_client_type(),
            GeicGuestClientType::Unrecognized,
            "{spec}"
        );
        assert_eq!(guest_url.get_client_type() as i32, 3, "{spec}");
    }

    let finch_root =
        GeicGuestUrl::from_finch("https://ucs-widget-staging.corp.google.com/").expect("root");
    assert_eq!(
        finch_root.get_client_type(),
        GeicGuestClientType::Unrecognized
    );
    assert_eq!(finch_root.get_client_type() as i32, 3);

    let dev_urls = [
        "http://localhost:8001/",
        "https://localhost.corp.google.com:10443/custom",
        // `gemini.google.com` defaults to `/work`, not bare `/side-panel`.
        "https://gemini.google.com/side-panel",
    ];
    for spec in dev_urls {
        let switch_url = GeicGuestUrl::from_switch(spec, true);
        let switch_url = switch_url.unwrap_or_else(|_| panic!("{spec}"));
        assert_ne!(
            switch_url.get_client_type(),
            GeicGuestClientType::Unspecified,
            "{spec}"
        );
        assert_eq!(
            switch_url.get_client_type(),
            GeicGuestClientType::Unrecognized,
            "{spec}"
        );
        assert_eq!(switch_url.get_client_type() as i32, 3, "{spec}");
    }
}

/// `GeicGuestUrlTest.GetClientTypeForNavigationUsesCommittedUrlOnlyForBareRoot`
#[test]
fn get_client_type_for_navigation_uses_committed_url_only_for_bare_root() {
    let bare_roots = [
        "https://business.gemini.google",
        "https://business.gemini.google/",
        "https://business.gemini.google/?hl=en",
        "https://gemini.cloud.google/",
    ];
    for root_spec in bare_roots {
        let bare_root = GeicGuestUrl::from_policy(root_spec);
        let bare_root = bare_root.unwrap_or_else(|_| panic!("{root_spec}"));
        assert!(bare_root.is_bare_root(), "{root_spec}");
        assert_eq!(
            bare_root.get_client_type(),
            GeicGuestClientType::Unrecognized
        );

        assert_eq!(
            bare_root.get_client_type_for_navigation(&gurl(
                "https://business.gemini.google/side-panel?configId=1"
            )),
            GeicGuestClientType::Classic,
            "{root_spec}"
        );
        assert_eq!(
            bare_root.get_client_type_for_navigation(&gurl(
                "https://business.gemini.google/work/cid/abc123/side-panel?csesidx=5"
            )),
            GeicGuestClientType::GeminiAgent,
            "{root_spec}"
        );
        assert_eq!(
            bare_root.get_client_type_for_navigation(&gurl(
                "https://enterprise.gemini.google.com/side-panel"
            )),
            GeicGuestClientType::GeminiAgent,
            "{root_spec}"
        );

        // Gemini Agent's router strips `/side-panel` client-side, so reloads may
        // commit `/work/.../cid/<id>/` or `/sessions/<id>`, which the stateless
        // committed-URL classifier treats as unrecognized. Invalid and non-HTTP(S)
        // URLs (such as `file://` or `chrome://` under `--glic-dev`) also return
        // `Unrecognized`.
        let unclassifiable_committed = [
            "",
            "http://[invalid",
            "file:///side-panel",
            "chrome://glic/side-panel",
            "https://business.gemini.google/",
            "https://business.gemini.google/work/cid/abc123/",
            "https://business.gemini.google/work/u/0/cid/abc123/",
            "https://business.gemini.google/sessions/42",
        ];
        for committed in unclassifiable_committed {
            assert_eq!(
                bare_root.get_client_type_for_navigation(&gurl(committed)),
                GeicGuestClientType::Unrecognized,
                "{root_spec} -> {committed}"
            );
        }
    }

    // Non-root configured URLs ignore the committed URL.
    let classic =
        GeicGuestUrl::from_policy("https://business.gemini.google/side-panel").expect("classic");
    assert!(!classic.is_bare_root());
    assert_eq!(
        classic.get_client_type_for_navigation(&gurl(
            "https://business.gemini.google/work/cid/abc/side-panel"
        )),
        GeicGuestClientType::Classic
    );
    assert_eq!(
        classic.get_client_type_for_navigation(&gurl("https://business.gemini.google/sessions/42")),
        GeicGuestClientType::Classic
    );

    let gemini_agent =
        GeicGuestUrl::from_policy("https://business.gemini.google/work/cid/abc123/side-panel")
            .expect("gemini agent");
    assert!(!gemini_agent.is_bare_root());
    assert_eq!(
        gemini_agent.get_client_type_for_navigation(&gurl(
            "https://business.gemini.google/work/cid/abc123/"
        )),
        GeicGuestClientType::GeminiAgent
    );
    assert_eq!(
        gemini_agent
            .get_client_type_for_navigation(&gurl("https://business.gemini.google/sessions/42")),
        GeicGuestClientType::GeminiAgent
    );

    let non_root_unrecognized =
        GeicGuestUrl::from_policy("https://business.gemini.google/not-side-panel")
            .expect("non-root unrecognized");
    assert!(!non_root_unrecognized.is_bare_root());
    assert_eq!(
        non_root_unrecognized
            .get_client_type_for_navigation(&gurl("https://business.gemini.google/side-panel")),
        GeicGuestClientType::Unrecognized
    );
}

/// `GeicGuestUrlTest.EnterpriseBareRootPolicyAndAuthPortalUrlsCanonicalizeAndDeriveSkills`
#[test]
fn enterprise_bare_root_policy_and_auth_portal_urls_canonicalize_and_derive_skills() {
    let root = GeicGuestUrl::from_policy("https://enterprise.gemini.google.com").expect("root");
    assert_eq!(
        root.url(),
        &gurl("https://enterprise.gemini.google.com/side-panel")
    );
    assert!(!root.is_bare_root());
    assert_eq!(root.get_client_type(), GeicGuestClientType::GeminiAgent);
    assert_eq!(
        root.skills_url(),
        gurl("https://enterprise.gemini.google.com/")
    );

    let byoid_portal = GeicGuestUrl::from_policy(
        "https://auth.cloud.google/signin/locations/global/workforcePools/\
         my-pool-1/providers/my-idp?continueUrl=\
         https%3A%2F%2Fenterprise.gemini.cloud.google%2F",
    )
    .expect("byoid portal");
    assert_eq!(
        byoid_portal.url(),
        &gurl(
            "https://enterprise.gemini.cloud.google/side-panel?\
             idp=locations%2Fglobal%2FworkforcePools%2Fmy-pool-1%2F\
             providers%2Fmy-idp"
        )
    );
    assert!(!byoid_portal.is_bare_root());
    assert_eq!(
        byoid_portal.get_client_type(),
        GeicGuestClientType::GeminiAgent
    );
    assert_eq!(
        byoid_portal.skills_url(),
        gurl("https://enterprise.gemini.cloud.google/")
    );
}
