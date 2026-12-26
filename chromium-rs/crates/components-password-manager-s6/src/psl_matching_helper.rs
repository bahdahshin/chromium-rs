// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/psl_matching_helper.{h,cc}`.
//!
//! The C++ asks the global public suffix list for the registry of a host. The
//! Rust functions take the URL functions (`deps`) and the list of public
//! suffixes (`graph`), as `net_base_s1::registry_controlled_domain` does.

use components_password_manager_s4::browser::password_form::{PasswordForm, Scheme};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_for_url, PrivateRegistryFilter, SuffixSet,
};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// `MatchResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchResult {
    NoMatch,
    ExactMatch,
    PslMatch,
    FederatedMatch,
    FederatedPslMatch,
}

impl std::fmt::Display for MatchResult {
    /// `operator<<(std::ostream&, MatchResult)`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            MatchResult::NoMatch => "No Match",
            MatchResult::ExactMatch => "Exact Match",
            MatchResult::PslMatch => "PSL Match",
            MatchResult::FederatedMatch => "Federated Match",
            MatchResult::FederatedPslMatch => "Federated PSL Match",
        };
        f.write_str(text)
    }
}

/// `IsAllowedForPSLMatchedGoogleDomain`.
fn is_allowed_for_psl_matched_google_domain(url: &GURL) -> bool {
    url.domain_is(b"myaccount.google.com") || url.domain_is(b"accounts.google.com")
}

/// `IsFederatedRealm`. Whether `form_signon_realm` is a federated realm for the
/// host of `url`. The format is `federation://origin.host/federation.host`.
pub fn is_federated_realm(form_signon_realm: &str, url: &GURL) -> bool {
    let federated_realm = format!("federation://{}/", String::from_utf8_lossy(&url.get_host()));
    form_signon_realm.len() > federated_realm.len()
        && form_signon_realm
            .as_bytes()
            .get(..federated_realm.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(federated_realm.as_bytes()))
}

/// `IsFederatedPSLMatch`.
pub fn is_federated_psl_match<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    form_signon_realm: &str,
    form_url: &GURL,
    url: &GURL,
) -> bool {
    if !is_public_suffix_domain_match(
        deps,
        graph,
        &String::from_utf8_lossy(form_url.spec()),
        &String::from_utf8_lossy(url.spec()),
    ) {
        return false;
    }
    is_federated_realm(form_signon_realm, form_url)
}

/// The fields that `GetMatchResult` reads from a stored form. `PasswordForm` and
/// `StoredCredential` both have them, so both overloads of the C++ share the
/// logic below.
fn get_match_result_for_fields<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    form: MatchFields<'_>,
    form_digest: &PasswordFormDigest,
) -> MatchResult {
    if form.signon_realm == form_digest.signon_realm {
        return MatchResult::ExactMatch;
    }
    // PSL and federated matches only apply to HTML forms.
    if form_digest.scheme != Scheme::Html || form.scheme != Scheme::Html {
        return MatchResult::NoMatch;
    }
    if is_public_suffix_domain_match(deps, graph, form.signon_realm, &form_digest.signon_realm) {
        return MatchResult::PslMatch;
    }
    let allow_federated_match = form.federation_origin_valid;
    if allow_federated_match
        && is_federated_realm(form.signon_realm, &form_digest.url)
        && form.url.deprecated_get_origin_as_url(deps)
            == form_digest.url.deprecated_get_origin_as_url(deps)
    {
        return MatchResult::FederatedMatch;
    }
    if allow_federated_match
        && is_federated_psl_match(deps, graph, form.signon_realm, form.url, &form_digest.url)
    {
        return MatchResult::FederatedPslMatch;
    }
    MatchResult::NoMatch
}

/// The fields of a form that [`get_match_result`] reads.
struct MatchFields<'a> {
    signon_realm: &'a str,
    scheme: Scheme,
    url: &'a GURL,
    federation_origin_valid: bool,
}

/// `GetMatchResult(const PasswordForm& form, const PasswordFormDigest&)`.
pub fn get_match_result<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    form: &PasswordForm,
    form_digest: &PasswordFormDigest,
) -> MatchResult {
    get_match_result_for_fields(
        deps,
        graph,
        MatchFields {
            signon_realm: &form.signon_realm,
            scheme: form.scheme,
            url: &form.url,
            federation_origin_valid: form.federation_origin.is_valid(),
        },
        form_digest,
    )
}

/// `GetMatchResult(const StoredCredential&, const PasswordFormDigest&)`.
pub fn get_match_result_for_stored_credential<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    form: &StoredCredential,
    form_digest: &PasswordFormDigest,
) -> MatchResult {
    get_match_result_for_fields(
        deps,
        graph,
        MatchFields {
            signon_realm: &form.signon_realm,
            scheme: form.scheme,
            url: &form.url,
            federation_origin_valid: form.federation_origin.is_valid(),
        },
        form_digest,
    )
}

/// `IsPublicSuffixDomainMatch`. Whether two URLs, given as text, match by the
/// public suffix rules: same scheme and port, and the same registry controlled
/// domain. Google accounts are a special case.
pub fn is_public_suffix_domain_match<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    url1: &str,
    url2: &str,
) -> bool {
    let gurl1 = gurl(url1);
    let gurl2 = gurl(url2);
    if !gurl1.is_valid() || !gurl2.is_valid() {
        return false;
    }
    if gurl1 == gurl2 {
        return true;
    }
    if gurl1.domain_is(b"google.com") && gurl2.domain_is(b"google.com") {
        return gurl1.get_scheme() == gurl2.get_scheme()
            && gurl1.get_port() == gurl2.get_port()
            && is_allowed_for_psl_matched_google_domain(&gurl1)
            && is_allowed_for_psl_matched_google_domain(&gurl2);
    }
    let domain1 = get_registry_controlled_domain(deps, graph, &gurl1);
    let domain2 = get_registry_controlled_domain(deps, graph, &gurl2);
    if domain1.is_empty() || domain2.is_empty() {
        return false;
    }
    gurl1.get_scheme() == gurl2.get_scheme()
        && domain1 == domain2
        && gurl1.get_port() == gurl2.get_port()
}

/// `GetRegistryControlledDomain`. The domain and the registry, including the
/// private registries.
pub fn get_registry_controlled_domain<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    signon_realm: &GURL,
) -> String {
    get_domain_and_registry_for_url(
        deps,
        graph,
        signon_realm,
        PrivateRegistryFilter::IncludePrivateRegistries,
    )
}

/// `GetRegexForPSLMatching`. The regular expression that selects the stored
/// signon realms that may match `signon_realm` by the public suffix rules.
pub fn get_regex_for_psl_matching<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    signon_realm: &str,
) -> String {
    let signon_realm_url = gurl(signon_realm);
    let registered_domain = get_registry_controlled_domain(deps, graph, &signon_realm_url);
    debug_assert!(!registered_domain.is_empty());
    // We need to escape . in the domain. Since the domain has already been
    // sanitized using GURL, we do not need to escape any other characters.
    let registered_domain = registered_domain.replace('.', "\\.");
    // We need to escape . in the scheme. Since the scheme has already been
    // sanitized using GURL, we do not need to escape any other characters. The
    // scheme soap.beep is an example with '.'.
    let scheme = String::from_utf8_lossy(&signon_realm_url.get_scheme()).replace('.', "\\.");
    let port = String::from_utf8_lossy(&signon_realm_url.get_port()).into_owned();
    // For a signon realm such as http://foo.bar/, this regexp will match domains
    // on the form http://foo.bar/, http://www.foo.bar/, http://www.mobile.foo.bar/.
    // It will not match http://notfoo.bar/. The scheme and port has to be the
    // same as the observed form.
    format!("^({scheme}:\\/\\/)([\\w-]+\\.)*{registered_domain}(:{port})?\\/$")
}

/// `GetRegexForPSLFederatedMatching`.
pub fn get_regex_for_psl_federated_matching<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    signon_realm: &str,
) -> String {
    format!(
        "^federation://([\\w-]+\\.)*{}/.+$",
        get_registry_controlled_domain(deps, graph, &gurl(signon_realm))
    )
}

/// `GetExpressionForFederatedMatching`. The `federation://host/` expression of
/// the URL.
pub fn get_expression_for_federated_matching(url: &GURL) -> String {
    format!("federation://{}/", String::from_utf8_lossy(&url.get_host()))
}

#[cfg(test)]
mod tests {
    use components_password_manager_s4::browser::password_form::{PasswordForm, Scheme};
    use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::{gurl, Url};
    use url_s3::scheme_host_port::SchemeHostPort;

    use super::*;

    /// The public suffix list that these tests use. The C++ tests use the full
    /// list, of which these suffixes are the ones the cases need.
    fn suffixes() -> RuleList {
        RuleList::new(&["com", "org"], &[])
    }

    fn deps() -> Url<'static> {
        Url::default()
    }

    /// `GURL(url).DeprecatedGetOriginAsURL().spec()`, as text.
    fn origin_spec(url: &str) -> String {
        let origin = gurl(url).deprecated_get_origin_as_url(&deps());
        String::from_utf8_lossy(origin.spec()).into_owned()
    }

    /// A form and digest for the common cases of the C++ tests.
    fn digest_for(digest_origin: &str) -> PasswordFormDigest {
        PasswordFormDigest::new(
            Scheme::Html,
            origin_spec(digest_origin),
            gurl(digest_origin),
        )
    }

    fn form_for(form_origin: &str) -> PasswordForm {
        PasswordForm {
            url: gurl(form_origin),
            signon_realm: origin_spec(form_origin),
            ..Default::default()
        }
    }

    fn federated_form(form_origin: &str, federation_origin: &str) -> PasswordForm {
        let url = gurl(form_origin);
        let federation_origin = SchemeHostPort::from_gurl(&deps(), &gurl(federation_origin));
        let signon_realm = format!(
            "federation://{}/{}",
            String::from_utf8_lossy(url.get_host().as_slice()),
            String::from_utf8_lossy(federation_origin.host())
        );
        PasswordForm {
            url,
            federation_origin,
            signon_realm,
            ..Default::default()
        }
    }

    fn match_result(form: &PasswordForm, digest: &PasswordFormDigest) -> MatchResult {
        get_match_result(&deps(), &suffixes(), form, digest)
    }

    #[test]
    fn get_match_result_normal_credentials() {
        use MatchResult::*;
        let cases = [
            // Exact matches.
            (
                "http://facebook.com/p",
                "http://facebook.com/p1",
                ExactMatch,
            ),
            (
                "http://m.facebook.com/p",
                "http://m.facebook.com/p1",
                ExactMatch,
            ),
            // Scheme mismatch.
            ("http://www.example.com", "https://www.example.com", NoMatch),
            // Host mismatch.
            ("http://www.example.com", "http://wwwexample.com", NoMatch),
            (
                "http://www.example1.com",
                "http://www.example2.com",
                NoMatch,
            ),
            // Port mismatch.
            (
                "http://www.example.com:123/",
                "http://www.example.com",
                NoMatch,
            ),
            // TLD mismatch.
            (
                "http://www.example.org/",
                "http://www.example.com/",
                NoMatch,
            ),
            // URLs without registry controlled domains should not match.
            ("http://localhost/", "http://127.0.0.1/", NoMatch),
            // Invalid URLs don't match.
            ("http://www.example.com/", "http://", NoMatch),
            ("", "http://www.example.com/", NoMatch),
            ("http://www.example.com", "bad url", NoMatch),
        ];
        for (form_origin, digest_origin, expected) in cases {
            let form = form_for(form_origin);
            let digest = digest_for(digest_origin);
            assert_eq!(
                expected,
                match_result(&form, &digest),
                "form_origin = {form_origin}, digest = {digest_origin}"
            );
        }
    }

    #[test]
    fn get_match_result_psl() {
        use MatchResult::*;
        let cases = [
            // PSL matches.
            (
                "http://facebook.com/p1",
                "http://m.facebook.com/p2",
                PslMatch,
            ),
            (
                "https://www.facebook.com/",
                "https://m.facebook.com",
                PslMatch,
            ),
            // Google sign-in and change password pages are PSL matched.
            (
                "https://accounts.google.com/",
                "https://myaccount.google.com/",
                PslMatch,
            ),
            // Don't apply PSL matching to other Google domains.
            (
                "https://accounts.google.com/",
                "https://maps.google.com/",
                NoMatch,
            ),
            (
                "https://subdomain1.google.com/",
                "https://maps.google.com/",
                NoMatch,
            ),
            // Scheme mismatch.
            ("http://facebook.com/", "https://m.facebook.com/", NoMatch),
            ("https://facebook.com/", "http://m.facebook.com/", NoMatch),
            // Port mismatch.
            (
                "http://facebook.com/",
                "https://m.facebook.com:8080/",
                NoMatch,
            ),
            (
                "http://facebook.com:8080/",
                "https://m.facebook.com/",
                NoMatch,
            ),
            // Port match.
            (
                "http://facebook.com:8080/p1",
                "http://m.facebook.com:8080/p2",
                PslMatch,
            ),
        ];
        for (form_origin, digest_origin, expected) in cases {
            let form = form_for(form_origin);
            let digest = digest_for(digest_origin);
            assert_eq!(
                expected,
                match_result(&form, &digest),
                "form_origin = {form_origin}, digest = {digest_origin}"
            );
        }
    }

    #[test]
    fn get_match_result_federated() {
        use MatchResult::*;
        let cases = [
            // Federated matches.
            (
                "https://example.com/p",
                "https://google.com",
                "https://example.com/p2",
                FederatedMatch,
            ),
            // Empty federation providers don't match.
            ("https://example.com/", "", "https://example.com", NoMatch),
            // Invalid origins don't match.
            (
                "https://example.com/",
                "https://google.com",
                "example.com",
                NoMatch,
            ),
            (
                "https://example.com/",
                "https://google.com",
                "example",
                NoMatch,
            ),
            // TLD mismatch.
            (
                "https://example.com/",
                "https://google.com",
                "https://example.org",
                NoMatch,
            ),
            // Scheme mismatch.
            (
                "http://example.com/",
                "https://google.com",
                "https://example.com/",
                NoMatch,
            ),
            (
                "https://example.com/",
                "https://google.com",
                "http://example.com/",
                NoMatch,
            ),
            // Port mismatch.
            (
                "https://localhost/",
                "https://google.com",
                "http://localhost:8080",
                NoMatch,
            ),
            (
                "https://localhost:8080",
                "https://google.com",
                "http://localhost",
                NoMatch,
            ),
            // Port match.
            (
                "https://localhost:8080/p",
                "https://google.com",
                "https://localhost:8080/p2",
                FederatedMatch,
            ),
        ];
        for (form_origin, federation_origin, digest_origin, expected) in cases {
            let form = federated_form(form_origin, federation_origin);
            let digest = digest_for(digest_origin);
            assert_eq!(expected, match_result(&form, &digest), "form_origin = {form_origin}, federation = {federation_origin}, digest = {digest_origin}");
        }
    }

    #[test]
    fn get_match_result_federated_psl() {
        use MatchResult::*;
        let cases = [
            (
                "https://sub.example.com/p2",
                "https://google.com",
                "https://sub.example.com/p1",
                FederatedMatch,
            ),
            (
                "https://sub1.example.com/p1",
                "https://google.com",
                "https://sub2.example.com/p2",
                FederatedPslMatch,
            ),
            (
                "https://example.com/",
                "https://google.com",
                "https://sub.example.com",
                FederatedPslMatch,
            ),
            (
                "https://sub1.example.com/",
                "https://google.com",
                "http://sub2.example.com",
                NoMatch,
            ),
            (
                "https://example.com/",
                "https://google.com",
                "http://sub.example.com",
                NoMatch,
            ),
            (
                "http://example.com/",
                "https://google.com",
                "https://example.com/",
                NoMatch,
            ),
            (
                "https://accounts.google.com/",
                "https://facebook.com",
                "https://maps.google.com",
                NoMatch,
            ),
            (
                "https://accounts.google.com/facebook.com",
                "https://facebook.com",
                "http://maps.google.com",
                NoMatch,
            ),
            (
                "https://sub.example.com/google.com",
                "https://google.com",
                "https://sub.example.org",
                NoMatch,
            ),
            (
                "https://example.com/",
                "https://google.com",
                "https://example.com:8080",
                NoMatch,
            ),
            (
                "https://example.com:8080",
                "https://google.com",
                "https://example.com",
                NoMatch,
            ),
            (
                "https://sub.example.com:8080/p",
                "https://google.com",
                "https://sub2.example.com:8080/p2",
                FederatedPslMatch,
            ),
        ];
        for (form_origin, federation_origin, digest_origin, expected) in cases {
            let form = federated_form(form_origin, federation_origin);
            let digest = digest_for(digest_origin);
            assert_eq!(expected, match_result(&form, &digest), "form_origin = {form_origin}, federation = {federation_origin}, digest = {digest_origin}");
        }
    }

    #[test]
    fn is_public_suffix_domain_match_pairs() {
        let pairs = [
            ("http://facebook.com", "http://facebook.com", true),
            ("http://facebook.com/path", "http://facebook.com/path", true),
            (
                "http://facebook.com/path1",
                "http://facebook.com/path2",
                true,
            ),
            ("http://facebook.com", "http://m.facebook.com", true),
            ("http://www.facebook.com", "http://m.facebook.com", true),
            (
                "http://facebook.com/path",
                "http://m.facebook.com/path",
                true,
            ),
            (
                "http://facebook.com/path1",
                "http://m.facebook.com/path2",
                true,
            ),
            (
                "http://example.com/has space",
                "http://example.com/has space",
                true,
            ),
            (
                "http://www.example.com/%00",
                "http://www.example.com/%00",
                true,
            ),
            ("http://www.example.com", "http://wwwexample.com", false),
            ("http://www.example.com", "https://www.example.com", false),
            (
                "http://www.example.com:123",
                "http://www.example.com",
                false,
            ),
            ("http://www.example.org", "http://www.example.com", false),
            ("http://localhost", "http://127.0.0.1", false),
            ("http://", "http://", false),
            ("", "", false),
            ("bad url", "bad url", false),
            ("http://www.example.com", "http://", false),
            ("", "http://www.example.com", false),
            ("http://www.example.com", "bad url", false),
            (
                "http://www.example%00.com",
                "http://www.example%00.com",
                false,
            ),
            (
                "federation://example.com/google.com",
                "https://example.com/",
                false,
            ),
        ];
        for (url1, url2, should_match) in pairs {
            assert_eq!(
                should_match,
                is_public_suffix_domain_match(&deps(), &suffixes(), url1, url2),
                "First URL = {url1}, second URL = {url2}"
            );
        }
    }

    #[test]
    fn is_federated_realm_pairs() {
        let pairs = [
            ("https://facebook.com", "https://facebook.com", false),
            ("", "", false),
            ("", "https://facebook.com/", false),
            ("https://facebook.com/", "", false),
            (
                "federation://example.com/google.com",
                "https://example.com/",
                true,
            ),
            (
                "federation://example.com/google.com",
                "http://example.com/",
                true,
            ),
            ("federation://example.com/google.com", "example.com", false),
            ("federation://example.com/", "http://example.com/", false),
            ("federation://example.com/google.com", "example", false),
            (
                "federation://localhost/google.com",
                "http://localhost/",
                true,
            ),
            (
                "federation://localhost/google.com",
                "http://localhost:8000/",
                true,
            ),
        ];
        for (signon_realm, origin, should_match) in pairs {
            assert_eq!(
                should_match,
                is_federated_realm(signon_realm, &gurl(origin)),
                "form_signon_realm = {signon_realm}, origin = {origin}"
            );
        }
    }

    #[test]
    fn is_federated_psl_match_pairs() {
        let pairs = [
            (
                "https://facebook.com",
                "https://facebook.com",
                "https://facebook.com",
                false,
            ),
            ("", "", "", false),
            ("", "", "https://facebook.com/", false),
            ("https://facebook.com/", "https://facebook.com/", "", false),
            (
                "federation://example.com/google.com",
                "https://example.com/p1",
                "https://example.com/p2",
                true,
            ),
            (
                "federation://example.com/google.com",
                "https://example.com/",
                "http://example.com/",
                false,
            ),
            (
                "federation://example.com/google.com",
                "https://example.com/",
                "example.com",
                false,
            ),
            (
                "federation://example.com/",
                "https://example.com/",
                "https://example.com/",
                false,
            ),
            (
                "federation://example.com/google.com",
                "https://example.com/",
                "example",
                false,
            ),
            (
                "federation://sub.example.com/google.com",
                "https://sub.example.com/p1",
                "https://sub.example.com/p2",
                true,
            ),
            (
                "federation://sub.example.com/google.com",
                "https://sub.example.com/p1",
                "https://sub2.example.com/p2",
                true,
            ),
            (
                "federation://example.com/google.com",
                "https://example.com/p1",
                "https://sub.example.com/",
                true,
            ),
            (
                "federation://example.com/google.com",
                "https://example.com/",
                "http://sub.example.com/",
                false,
            ),
            (
                "federation://sub.example.com/",
                "https://sub.example.com/",
                "https://sub.example.com/",
                false,
            ),
            (
                "federation://localhost/google.com",
                "http://localhost/",
                "http://localhost/",
                true,
            ),
            (
                "federation://localhost/google.com",
                "http://localhost:8000/",
                "http://localhost:8000/",
                true,
            ),
            (
                "federation://localhost/google.com",
                "http://localhost:8000/",
                "http://localhost/",
                false,
            ),
            (
                "federation://localhost/google.com",
                "http://localhost/",
                "http://localhost:8000/",
                false,
            ),
        ];
        for (signon_realm, form_origin, origin, should_match) in pairs {
            assert_eq!(
                should_match,
                is_federated_psl_match(&deps(), &suffixes(), signon_realm, &gurl(form_origin), &gurl(origin)),
                "form_signon_realm = {signon_realm}, form_origin = {form_origin}, origin = {origin}"
            );
        }
    }

    #[test]
    fn regex_strings_are_built_from_the_registry_domain() {
        assert_eq!(
            get_regex_for_psl_matching(&deps(), &suffixes(), "https://m.facebook.com:8080/"),
            "^(https:\\/\\/)([\\w-]+\\.)*facebook\\.com(:8080)?\\/$"
        );
        assert_eq!(
            get_regex_for_psl_federated_matching(&deps(), &suffixes(), "https://example.com/"),
            // The C++ does not escape the dots of the domain here. The expected
            // value keeps that, see lib.rs.
            "^federation://([\\w-]+\\.)*example.com/.+$"
        );
        assert_eq!(
            get_expression_for_federated_matching(&gurl("https://example.com:8080/p")),
            "federation://example.com/"
        );
    }
}
