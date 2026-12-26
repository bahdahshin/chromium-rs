// Copyright 2010 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_handler_factory.h` and
//! `net/http/http_auth_handler_factory.cc`.
//!
//! [`HttpAuthHandlerFactory`] creates the handlers of the schemes.
//! [`HttpAuthHandlerRegistryFactory`] sends each request to the factory of its
//! scheme. The factories of Basic, Digest, NTLM and Negotiate are not ported.
//! [`AuthSchemeFactories`] makes them, and the caller implements it.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::value::{Dict, Value};
use net_base_s2::net_error_list::{ERR_INVALID_RESPONSE, ERR_UNSUPPORTED_AUTH_SCHEME};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_dns_s1::host_resolver::HostResolver;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_capture_mode::net_log_capture_includes_sensitive;
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use net_log_s1::net_log_values::net_log_string_value;
use net_ssl_s1::ssl_info::SSLInfo;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::http_auth::auth::Target;
use crate::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;
use crate::http_auth_handler::HttpAuthHandler;
use crate::http_auth_mechanism::HttpAuthMechanismFactory;
use crate::http_auth_preferences::HttpAuthPreferences;
use crate::http_auth_scheme::{
    BASIC_AUTH_SCHEME, DIGEST_AUTH_SCHEME, NEGOTIATE_AUTH_SCHEME, NTLM_AUTH_SCHEME,
};

/// `HttpAuthHandlerFactory::CreateReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CreateReason {
    /// `CREATE_CHALLENGE`: the handler is made in response to a challenge.
    Challenge,
    /// `CREATE_PREEMPTIVE`: the handler is made before a challenge.
    Preemptive,
}

/// The result of creating a handler: the net error, or the handler. A `None`
/// handler with `Ok` is what the C++ gives as a null handler with `OK`.
pub type CreateResult<'a> = Result<Option<Box<dyn HttpAuthHandler<'a> + 'a>>, i32>;

/// `HttpAuthHandlerFactory`: creates the `HttpAuthHandler` of a scheme.
///
/// The factory must outlive the handlers it creates. The C++ raw pointer to the
/// preferences is an `Rc` here, so the preferences outlive the factories.
pub trait HttpAuthHandlerFactory<'a> {
    /// `http_auth_preferences()`: the preferences, if any are set.
    fn http_auth_preferences(&self) -> Option<&Rc<HttpAuthPreferences>>;

    /// `set_http_auth_preferences()`.
    fn set_http_auth_preferences(&mut self, http_auth_preferences: Option<Rc<HttpAuthPreferences>>);

    /// `CreateAuthHandler`. Creates a handler for the challenge in `challenge`.
    /// Returns `ERR_UNSUPPORTED_AUTH_SCHEME` for an unsupported scheme, and
    /// `ERR_INVALID_RESPONSE` for a malformed challenge. For the NTLM and
    /// Negotiate handlers, `ERR_INVALID_AUTH_CREDENTIALS` is returned when the
    /// origin does not match their filters.
    #[allow(clippy::too_many_arguments)]
    fn create_auth_handler(
        &self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
        target: Target,
        ssl_info: &SSLInfo,
        network_anonymization_key: &NetworkAnonymizationKey,
        scheme_host_port: &SchemeHostPort,
        create_reason: CreateReason,
        digest_nonce_count: i32,
        net_log: &NetLogWithSource<'a>,
        host_resolver: Option<&dyn HostResolver>,
    ) -> CreateResult<'a>;

    /// `GetLibraryNameForTesting`, for the Negotiate factory. The default is
    /// `None`, which the other factories have.
    fn library_name_for_testing(&self) -> Option<String> {
        None
    }

    /// `CreateAuthHandlerFromString`: creates the handler for the challenge
    /// text `challenge`.
    #[allow(clippy::too_many_arguments)]
    fn create_auth_handler_from_string(
        &self,
        challenge: &[u8],
        target: Target,
        ssl_info: &SSLInfo,
        network_anonymization_key: &NetworkAnonymizationKey,
        scheme_host_port: &SchemeHostPort,
        net_log: &NetLogWithSource<'a>,
        host_resolver: Option<&dyn HostResolver>,
    ) -> CreateResult<'a> {
        let mut props = HttpAuthChallengeTokenizer::new(challenge);
        self.create_auth_handler(
            &mut props,
            target,
            ssl_info,
            network_anonymization_key,
            scheme_host_port,
            CreateReason::Challenge,
            1,
            net_log,
            host_resolver,
        )
    }

    /// `CreatePreemptiveAuthHandlerFromString`: creates a handler before any
    /// challenge, with empty SSL info.
    #[allow(clippy::too_many_arguments)]
    fn create_preemptive_auth_handler_from_string(
        &self,
        challenge: &[u8],
        target: Target,
        network_anonymization_key: &NetworkAnonymizationKey,
        scheme_host_port: &SchemeHostPort,
        digest_nonce_count: i32,
        net_log: &NetLogWithSource<'a>,
        host_resolver: Option<&dyn HostResolver>,
    ) -> CreateResult<'a> {
        let mut props = HttpAuthChallengeTokenizer::new(challenge);
        let null_ssl_info = SSLInfo::default();
        self.create_auth_handler(
            &mut props,
            target,
            &null_ssl_info,
            network_anonymization_key,
            scheme_host_port,
            CreateReason::Preemptive,
            digest_nonce_count,
            net_log,
            host_resolver,
        )
    }
}

/// `AuthSchemeFactories`: the factories of the four schemes of the default
/// registry. The Basic, Digest, NTLM and Negotiate handlers are not ported, so
/// the caller supplies their factories. The Negotiate factory takes the
/// mechanism factory and the GSSAPI library name, as the C++ does.
pub trait AuthSchemeFactories<'a> {
    /// The factory of the Basic scheme.
    fn basic(&self) -> Box<dyn HttpAuthHandlerFactory<'a> + 'a>;
    /// The factory of the Digest scheme.
    fn digest(&self) -> Box<dyn HttpAuthHandlerFactory<'a> + 'a>;
    /// The factory of the NTLM scheme.
    fn ntlm(&self) -> Box<dyn HttpAuthHandlerFactory<'a> + 'a>;
    /// The factory of the Negotiate scheme, with the mechanism factory that
    /// overrides the default auth system.
    fn negotiate(
        &self,
        negotiate_auth_system_factory: Option<HttpAuthMechanismFactory>,
    ) -> Box<dyn HttpAuthHandlerFactory<'a> + 'a>;
}

/// The default schemes, for the `allowed_schemes` check. Negotiate is in the
/// list on Linux and ChromeOS, where Kerberos is used.
const DEFAULT_AUTH_SCHEMES: [&str; 4] = [
    BASIC_AUTH_SCHEME,
    DIGEST_AUTH_SCHEME,
    NEGOTIATE_AUTH_SCHEME,
    NTLM_AUTH_SCHEME,
];

/// `NetLogParamsForCreateAuth`.
fn net_log_params_for_create_auth(
    scheme: &[u8],
    challenge: &[u8],
    net_error: i32,
    scheme_host_port: &SchemeHostPort,
    allows_default_credentials: Option<bool>,
    capture_mode: net_log_s1::net_log_capture_mode::NetLogCaptureMode,
) -> Dict {
    let mut dict = Dict::new();
    dict.insert("scheme".to_owned(), net_log_string_value(scheme));
    if net_log_capture_includes_sensitive(capture_mode) {
        dict.insert("challenge".to_owned(), net_log_string_value(challenge));
    }
    dict.insert(
        "origin".to_owned(),
        Value::String(String::from_utf8_lossy(&scheme_host_port.serialize()).into_owned()),
    );
    if let Some(allows) = allows_default_credentials {
        dict.insert("allows_default_credentials".to_owned(), Value::Bool(allows));
    }
    if net_error < 0 {
        dict.insert("net_error".to_owned(), Value::Int(net_error));
    }
    dict
}

/// `HttpAuthHandlerRegistryFactory`: dispatches each request to the factory of
/// its scheme.
pub struct HttpAuthHandlerRegistryFactory<'a> {
    http_auth_preferences: Option<Rc<HttpAuthPreferences>>,
    factory_map: BTreeMap<String, Box<dyn HttpAuthHandlerFactory<'a> + 'a>>,
    /// Where the UMA metric is recorded.
    histograms: Histograms,
}

impl<'a> HttpAuthHandlerRegistryFactory<'a> {
    /// `HttpAuthHandlerRegistryFactory(prefs)`: no factories are registered.
    pub fn new(http_auth_preferences: Option<Rc<HttpAuthPreferences>>) -> Self {
        Self {
            http_auth_preferences,
            factory_map: BTreeMap::new(),
            histograms: Histograms::default(),
        }
    }

    /// Records the metrics in `histograms`, which replaces the C++ global
    /// histograms.
    pub fn set_histograms(&mut self, histograms: Histograms) {
        self.histograms = histograms;
    }

    /// `SetHttpAuthPreferences(scheme, prefs)`: sets the preferences of the
    /// factory of `scheme`, if there is one.
    pub fn set_http_auth_preferences_for_scheme(
        &mut self,
        scheme: &str,
        prefs: Option<Rc<HttpAuthPreferences>>,
    ) {
        if let Some(factory) = self.factory_map.get_mut(scheme) {
            factory.set_http_auth_preferences(prefs);
        }
    }

    /// `RegisterSchemeFactory(scheme, factory)`. The scheme is lower-cased. A
    /// `None` factory removes the factory of the scheme. The factory gets the
    /// preferences of the registry.
    pub fn register_scheme_factory(
        &mut self,
        scheme: &str,
        factory: Option<Box<dyn HttpAuthHandlerFactory<'a> + 'a>>,
    ) {
        let lower_scheme = scheme.to_ascii_lowercase();
        match factory {
            Some(mut factory) => {
                factory.set_http_auth_preferences(self.http_auth_preferences.clone());
                self.factory_map.insert(lower_scheme, factory);
            }
            None => {
                self.factory_map.remove(&lower_scheme);
            }
        }
    }

    /// `GetSchemeFactory(scheme)`: the factory of `scheme`, lower-cased, if one
    /// is registered.
    fn get_scheme_factory(&self, scheme: &str) -> Option<&dyn HttpAuthHandlerFactory<'a>> {
        let lower_scheme = scheme.to_ascii_lowercase();
        self.factory_map
            .get(&lower_scheme)
            .map(|factory| factory.as_ref() as &dyn HttpAuthHandlerFactory<'a>)
    }

    /// `IsSchemeAllowed(scheme)`: the allowed schemes of the preferences, or the
    /// default schemes when there are none. The scheme is not lower-cased here,
    /// as in C++.
    fn is_scheme_allowed(&self, scheme: &str) -> bool {
        if let Some(prefs) = &self.http_auth_preferences {
            if let Some(allowed) = prefs.allowed_schemes() {
                return allowed.contains(scheme);
            }
        }
        DEFAULT_AUTH_SCHEMES.contains(&scheme)
    }

    /// `IsSchemeAllowedForTesting(scheme)`.
    pub fn is_scheme_allowed_for_testing(&self, scheme: &str) -> bool {
        self.is_scheme_allowed(scheme)
    }

    /// `GetNegotiateLibraryNameForTesting()`. `None` when Negotiate is not allowed.
    pub fn get_negotiate_library_name_for_testing(&self) -> Option<String> {
        if !self.is_scheme_allowed(NEGOTIATE_AUTH_SCHEME) {
            return None;
        }
        self.get_scheme_factory(NEGOTIATE_AUTH_SCHEME)
            .and_then(|factory| factory.library_name_for_testing())
    }

    /// `HttpAuthHandlerRegistryFactory::Create(prefs, ...)`: registers the
    /// factories of the four schemes, and sets the preferences on each.
    pub fn create(
        prefs: Option<Rc<HttpAuthPreferences>>,
        factories: &dyn AuthSchemeFactories<'a>,
        negotiate_auth_system_factory: Option<HttpAuthMechanismFactory>,
    ) -> Self {
        let mut registry_factory = Self::new(prefs.clone());
        registry_factory.register_scheme_factory(BASIC_AUTH_SCHEME, Some(factories.basic()));
        registry_factory.register_scheme_factory(DIGEST_AUTH_SCHEME, Some(factories.digest()));
        registry_factory.register_scheme_factory(NTLM_AUTH_SCHEME, Some(factories.ntlm()));
        registry_factory.register_scheme_factory(
            NEGOTIATE_AUTH_SCHEME,
            Some(factories.negotiate(negotiate_auth_system_factory)),
        );
        if prefs.is_some() {
            registry_factory.http_auth_preferences = prefs.clone();
            for factory in registry_factory.factory_map.values_mut() {
                factory.set_http_auth_preferences(prefs.clone());
            }
        }
        registry_factory
    }

    /// `HttpAuthHandlerFactory::CreateDefault(prefs, ...)`: the same as
    /// [`HttpAuthHandlerRegistryFactory::create`].
    pub fn create_default(
        prefs: Option<Rc<HttpAuthPreferences>>,
        factories: &dyn AuthSchemeFactories<'a>,
        negotiate_auth_system_factory: Option<HttpAuthMechanismFactory>,
    ) -> Self {
        Self::create(prefs, factories, negotiate_auth_system_factory)
    }
}

impl<'a> HttpAuthHandlerFactory<'a> for HttpAuthHandlerRegistryFactory<'a> {
    fn http_auth_preferences(&self) -> Option<&Rc<HttpAuthPreferences>> {
        self.http_auth_preferences.as_ref()
    }

    fn set_http_auth_preferences(
        &mut self,
        http_auth_preferences: Option<Rc<HttpAuthPreferences>>,
    ) {
        self.http_auth_preferences = http_auth_preferences;
    }

    /// `CreateAuthHandler`: dispatches on the scheme of the challenge.
    fn create_auth_handler(
        &self,
        challenge: &mut HttpAuthChallengeTokenizer<'_>,
        target: Target,
        ssl_info: &SSLInfo,
        network_anonymization_key: &NetworkAnonymizationKey,
        scheme_host_port: &SchemeHostPort,
        create_reason: CreateReason,
        digest_nonce_count: i32,
        net_log: &NetLogWithSource<'a>,
        host_resolver: Option<&dyn HostResolver>,
    ) -> CreateResult<'a> {
        let scheme = challenge.auth_scheme().to_vec();
        let mut handler: Option<Box<dyn HttpAuthHandler<'a> + 'a>> = None;
        let net_error;
        if scheme.is_empty() {
            net_error = ERR_INVALID_RESPONSE;
        } else {
            let scheme_text = String::from_utf8_lossy(&scheme).into_owned();
            let all_schemes_allowed = self.http_auth_preferences.as_ref().is_some_and(|prefs| {
                prefs.is_allowed_to_use_all_http_auth_schemes(scheme_host_port, target)
            });
            let is_scheme_allowed = self.is_scheme_allowed(&scheme_text);
            let factory = if all_schemes_allowed || is_scheme_allowed {
                self.get_scheme_factory(&scheme_text)
            } else {
                None
            };
            match factory {
                None => net_error = ERR_UNSUPPORTED_AUTH_SCHEME,
                Some(factory) => {
                    if all_schemes_allowed && !is_scheme_allowed {
                        self.histograms.record(
                            "Net.HttpAuth.SchemeAllowedByAllSchemesPolicy",
                            target as i64,
                        );
                    }
                    match factory.create_auth_handler(
                        challenge,
                        target,
                        ssl_info,
                        network_anonymization_key,
                        scheme_host_port,
                        create_reason,
                        digest_nonce_count,
                        net_log,
                        host_resolver,
                    ) {
                        Ok(created) => {
                            handler = created;
                            net_error = net_error_ok();
                        }
                        Err(rv) => net_error = rv,
                    }
                }
            }
        }
        let challenge_text = challenge.challenge_text().to_vec();
        let allows = handler.as_ref().map(|h| h.allows_default_credentials());
        net_log.add_entry_with_capture_mode(
            NetLogEventType::AuthHandlerCreateResult,
            NetLogEventPhase::None,
            |capture_mode| {
                net_log_params_for_create_auth(
                    &scheme,
                    &challenge_text,
                    net_error,
                    scheme_host_port,
                    allows,
                    capture_mode,
                )
            },
        );
        if net_error == net_error_ok() {
            Ok(handler)
        } else {
            Err(net_error)
        }
    }

    fn library_name_for_testing(&self) -> Option<String> {
        self.get_negotiate_library_name_for_testing()
    }
}

/// `OK`, the net error code 0.
fn net_error_ok() -> i32 {
    net_base_s2::net_error_list::OK
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use net_base_s2::net_error_list::OK;
    use net_log_s1::net_log::NetLog;
    use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
    use net_log_s1::net_log_source_type::NetLogSourceType;

    use super::*;
    use crate::test_support::{self, HttpAuthHandlerMock};

    /// A factory that makes no handler, so the registry logic is tested alone.
    struct NullFactory {
        preferences: Option<Rc<HttpAuthPreferences>>,
    }

    impl<'a> HttpAuthHandlerFactory<'a> for NullFactory {
        fn http_auth_preferences(&self) -> Option<&Rc<HttpAuthPreferences>> {
            self.preferences.as_ref()
        }

        fn set_http_auth_preferences(&mut self, prefs: Option<Rc<HttpAuthPreferences>>) {
            self.preferences = prefs;
        }

        fn create_auth_handler(
            &self,
            _challenge: &mut HttpAuthChallengeTokenizer<'_>,
            _target: Target,
            _ssl_info: &SSLInfo,
            _network_anonymization_key: &NetworkAnonymizationKey,
            _scheme_host_port: &SchemeHostPort,
            _create_reason: CreateReason,
            _digest_nonce_count: i32,
            _net_log: &NetLogWithSource<'a>,
            _host_resolver: Option<&dyn HostResolver>,
        ) -> CreateResult<'a> {
            Ok(None)
        }
    }

    fn scheme_host_port() -> SchemeHostPort {
        let deps = url_parse_s1::Url::default();
        SchemeHostPort::from_gurl(&deps, &url_parse_s1::gurl("http://example.com/"))
    }

    /// The result of the creation: `Ok(true)` when a handler was made.
    fn create(
        registry: &HttpAuthHandlerRegistryFactory<'_>,
        challenge: &[u8],
    ) -> Result<bool, i32> {
        let net_log = NetLogWithSource::default();
        let created = registry.create_auth_handler_from_string(
            challenge,
            Target::Server,
            &SSLInfo::default(),
            &NetworkAnonymizationKey::default(),
            &scheme_host_port(),
            &net_log,
            None,
        )?;
        Ok(created.is_some())
    }

    #[test]
    fn default_schemes_are_basic_digest_negotiate_and_ntlm() {
        let registry = HttpAuthHandlerRegistryFactory::new(None);
        assert!(registry.is_scheme_allowed_for_testing("basic"));
        assert!(registry.is_scheme_allowed_for_testing("digest"));
        assert!(registry.is_scheme_allowed_for_testing("ntlm"));
        assert!(registry.is_scheme_allowed_for_testing("negotiate"));
        assert!(!registry.is_scheme_allowed_for_testing("mock"));
    }

    #[test]
    fn allowed_schemes_of_the_preferences_replace_the_defaults() {
        let mut prefs = HttpAuthPreferences::new();
        let schemes: BTreeSet<String> = ["NTLM".to_owned()].into_iter().collect();
        prefs.set_allowed_schemes(Some(&schemes));
        let registry = HttpAuthHandlerRegistryFactory::new(Some(Rc::new(prefs)));
        assert!(registry.is_scheme_allowed_for_testing("ntlm"));
        assert!(!registry.is_scheme_allowed_for_testing("basic"));
    }

    #[test]
    fn unregistered_scheme_is_unsupported() {
        let registry = HttpAuthHandlerRegistryFactory::new(None);
        assert_eq!(
            create(&registry, b"Bogus realm=\"x\"").err(),
            Some(ERR_UNSUPPORTED_AUTH_SCHEME)
        );
    }

    #[test]
    fn empty_scheme_is_an_invalid_response() {
        let registry = HttpAuthHandlerRegistryFactory::new(None);
        assert_eq!(create(&registry, b"   ").err(), Some(ERR_INVALID_RESPONSE));
    }

    #[test]
    fn registered_factory_is_used_for_its_scheme_in_any_case() {
        let mut registry = HttpAuthHandlerRegistryFactory::new(None);
        registry
            .register_scheme_factory("Basic", Some(Box::new(NullFactory { preferences: None })));
        // The factory answers with no handler, which is `OK` in C++.
        assert_eq!(create(&registry, b"BASIC realm=\"x\""), Ok(false));
        registry.register_scheme_factory("basic", None);
        assert_eq!(
            create(&registry, b"Basic realm=\"x\"").err(),
            Some(ERR_UNSUPPORTED_AUTH_SCHEME)
        );
    }

    #[test]
    fn negotiate_library_name_is_none_when_not_allowed() {
        let mut prefs = HttpAuthPreferences::new();
        let schemes: BTreeSet<String> = ["basic".to_owned()].into_iter().collect();
        prefs.set_allowed_schemes(Some(&schemes));
        let registry = HttpAuthHandlerRegistryFactory::new(Some(Rc::new(prefs)));
        assert_eq!(registry.get_negotiate_library_name_for_testing(), None);
    }

    /// `MockHttpAuthHandlerFactory`: fails with a fixed code.
    struct FailingFactory(i32);

    impl<'a> HttpAuthHandlerFactory<'a> for FailingFactory {
        fn http_auth_preferences(&self) -> Option<&Rc<HttpAuthPreferences>> {
            None
        }
        fn set_http_auth_preferences(&mut self, _prefs: Option<Rc<HttpAuthPreferences>>) {}
        fn create_auth_handler(
            &self,
            _challenge: &mut HttpAuthChallengeTokenizer<'_>,
            _target: Target,
            _ssl_info: &SSLInfo,
            _network_anonymization_key: &NetworkAnonymizationKey,
            _scheme_host_port: &SchemeHostPort,
            _create_reason: CreateReason,
            _digest_nonce_count: i32,
            _net_log: &NetLogWithSource<'a>,
            _host_resolver: Option<&dyn HostResolver>,
        ) -> CreateResult<'a> {
            Err(self.0)
        }
    }

    /// Makes a mock handler for each challenge of a scheme. As the Digest
    /// factory does, it fails for a Digest challenge without a nonce.
    struct MockFactory;

    impl<'a> HttpAuthHandlerFactory<'a> for MockFactory {
        fn http_auth_preferences(&self) -> Option<&Rc<HttpAuthPreferences>> {
            None
        }
        fn set_http_auth_preferences(&mut self, _prefs: Option<Rc<HttpAuthPreferences>>) {}
        fn create_auth_handler(
            &self,
            challenge: &mut HttpAuthChallengeTokenizer<'_>,
            _target: Target,
            _ssl_info: &SSLInfo,
            _network_anonymization_key: &NetworkAnonymizationKey,
            _scheme_host_port: &SchemeHostPort,
            _create_reason: CreateReason,
            _digest_nonce_count: i32,
            _net_log: &NetLogWithSource<'a>,
            _host_resolver: Option<&dyn HostResolver>,
        ) -> CreateResult<'a> {
            let text = String::from_utf8_lossy(challenge.challenge_text()).into_owned();
            if text.starts_with("Digest") && !text.contains("nonce=") {
                return Err(ERR_INVALID_RESPONSE);
            }
            Ok(Some(Box::new(HttpAuthHandlerMock::new(false))))
        }
    }

    impl<'a> AuthSchemeFactories<'a> for MockFactory {
        fn basic(&self) -> Box<dyn HttpAuthHandlerFactory<'a> + 'a> {
            Box::new(MockFactory)
        }
        fn digest(&self) -> Box<dyn HttpAuthHandlerFactory<'a> + 'a> {
            Box::new(MockFactory)
        }
        fn ntlm(&self) -> Box<dyn HttpAuthHandlerFactory<'a> + 'a> {
            Box::new(MockFactory)
        }
        fn negotiate(
            &self,
            _factory: Option<HttpAuthMechanismFactory>,
        ) -> Box<dyn HttpAuthHandlerFactory<'a> + 'a> {
            Box::new(MockFactory)
        }
    }

    /// Creates a handler and returns the net error.
    fn create_for(
        registry: &HttpAuthHandlerRegistryFactory<'_>,
        challenge: &[u8],
        target: Target,
        url: &str,
    ) -> i32 {
        match registry.create_auth_handler_from_string(
            challenge,
            target,
            &SSLInfo::default(),
            &NetworkAnonymizationKey::default(),
            &test_support::scheme_host_port(url),
            &NetLogWithSource::default(),
            None,
        ) {
            Ok(handler) => {
                assert!(handler.is_some());
                OK
            }
            Err(error) => error,
        }
    }

    fn prefs(
        allowed: &[&str],
        filter: impl Fn(&[u8], Target) -> bool + Send + Sync + 'static,
    ) -> Rc<HttpAuthPreferences> {
        let mut prefs = HttpAuthPreferences::new();
        prefs.set_allowed_schemes(Some(&allowed.iter().map(|s| s.to_string()).collect()));
        prefs.set_http_auth_scheme_filter(Some(Box::new(move |origin, target| {
            filter(&origin.serialize(), target)
        })));
        Rc::new(prefs)
    }

    /// `HttpAuthHandlerFactoryTest.RegistryFactory`.
    #[test]
    fn registry_factory() {
        let mut registry = HttpAuthHandlerRegistryFactory::new(None);
        assert_eq!(
            create(&registry, b"Basic"),
            Err(ERR_UNSUPPORTED_AUTH_SCHEME)
        );
        registry.register_scheme_factory("Basic", Some(Box::new(FailingFactory(-1))));
        assert_eq!(create(&registry, b"Basic"), Err(-1));
        assert_eq!(
            create(&registry, b"Digest"),
            Err(ERR_UNSUPPORTED_AUTH_SCHEME)
        );
        registry.register_scheme_factory("Digest", Some(Box::new(FailingFactory(-2))));
        assert_eq!(create(&registry, b"Basic"), Err(-1));
        assert_eq!(create(&registry, b"Digest"), Err(-2));
        assert_eq!(create(&registry, b"basic"), Err(-1));
        registry.register_scheme_factory("Digest", Some(Box::new(FailingFactory(-3))));
        assert_eq!(create(&registry, b"Basic"), Err(-1));
        assert_eq!(create(&registry, b"Digest"), Err(-3));
    }

    /// `HttpAuthHandlerFactoryTest.HttpAuthUrlFilterDoesNotApplyToProxy`.
    #[test]
    fn http_auth_url_filter_does_not_apply_to_proxy() {
        const ALLOWED: &str = "https://www.example.com";
        const OTHER: &str = "https://other.example.com";
        let prefs = prefs(&["basic", "negotiate"], |origin, target| {
            target == Target::Server && origin == ALLOWED.as_bytes()
        });
        let registry = HttpAuthHandlerRegistryFactory::create(Some(prefs), &MockFactory, None);
        let cases = [
            (Target::Server, ALLOWED, "Basic realm=\"FooBar\"", OK),
            (Target::Server, ALLOWED, "Ntlm", OK),
            (Target::Server, OTHER, "Basic realm=\"FooBar\"", OK),
            (Target::Server, OTHER, "Ntlm", ERR_UNSUPPORTED_AUTH_SCHEME),
            (Target::Proxy, ALLOWED, "Basic realm=\"FooBar\"", OK),
            (Target::Proxy, ALLOWED, "Ntlm", ERR_UNSUPPORTED_AUTH_SCHEME),
            (Target::Proxy, OTHER, "Basic realm=\"FooBar\"", OK),
            (Target::Proxy, OTHER, "Ntlm", ERR_UNSUPPORTED_AUTH_SCHEME),
        ];
        for (target, origin, challenge, expected) in cases {
            let error = create_for(&registry, challenge.as_bytes(), target, origin);
            assert_eq!(error, expected, "{target:?} {origin} {challenge}");
        }
    }

    /// `HttpAuthHandlerFactoryTest.HttpAuthUrlFilterAppliesToProxy` and
    /// `SchemeAllowedByAllSchemesPolicyHistogram`.
    #[test]
    fn scheme_allowed_by_all_schemes_policy_histogram() {
        const ORIGIN: &str = "https://www.example.com";
        const PROXY: &str = "https://proxy.example.com:8080";
        const OTHER: &str = "https://other.example.com";
        let prefs = prefs(&["basic"], |origin, target| {
            let allowed = if target == Target::Proxy {
                PROXY
            } else {
                ORIGIN
            };
            origin == allowed.as_bytes()
        });
        let mut registry = HttpAuthHandlerRegistryFactory::create(Some(prefs), &MockFactory, None);
        let histograms = Histograms::default();
        registry.set_histograms(histograms.clone());
        let mut expected_samples = Vec::new();
        let cases = [
            (Target::Server, ORIGIN, "Basic realm=\"FooBar\"", OK, false),
            (Target::Server, ORIGIN, "Ntlm", OK, true),
            (Target::Proxy, PROXY, "Basic realm=\"FooBar\"", OK, false),
            (Target::Proxy, PROXY, "Ntlm", OK, true),
            (
                Target::Server,
                OTHER,
                "Ntlm",
                ERR_UNSUPPORTED_AUTH_SCHEME,
                false,
            ),
            (
                Target::Proxy,
                OTHER,
                "Ntlm",
                ERR_UNSUPPORTED_AUTH_SCHEME,
                false,
            ),
        ];
        for (target, origin, challenge, expected, recorded) in cases {
            let error = create_for(&registry, challenge.as_bytes(), target, origin);
            assert_eq!(error, expected, "{target:?} {origin} {challenge}");
            if recorded {
                expected_samples.push(target as i64);
            }
            assert_eq!(
                histograms.samples("Net.HttpAuth.SchemeAllowedByAllSchemesPolicy"),
                expected_samples
            );
        }
    }

    /// `HttpAuthHandlerFactoryTest.LogCreateAuthHandlerResults`.
    #[test]
    fn log_create_auth_handler_results() {
        let cases: [(i32, &[u8], Target, &str); 8] = [
            (OK, b"Basic realm=\"FooBar\"", Target::Server, "Basic"),
            (OK, b"Basic realm=\"FooBar\"", Target::Proxy, "Basic"),
            (
                OK,
                b"Digest realm=\"FooBar\", nonce=\"xyz\"",
                Target::Server,
                "Digest",
            ),
            (ERR_INVALID_RESPONSE, b"", Target::Server, ""),
            (
                ERR_INVALID_RESPONSE,
                b"Digest realm=\"no_nonce\"",
                Target::Server,
                "Digest",
            ),
            (
                ERR_UNSUPPORTED_AUTH_SCHEME,
                b"UNSUPPORTED realm=\"FooBar\"",
                Target::Server,
                "UNSUPPORTED",
            ),
            (
                ERR_UNSUPPORTED_AUTH_SCHEME,
                b"invalid\xff\x0a",
                Target::Server,
                "%ESCAPED:\u{200B} invalid%FF\n",
            ),
            (
                ERR_UNSUPPORTED_AUTH_SCHEME,
                b"UNSUPPORTED2 realm=\"FooBar\"",
                Target::Proxy,
                "UNSUPPORTED2",
            ),
        ];
        for mode in [
            NetLogCaptureMode::Default,
            NetLogCaptureMode::IncludeSensitive,
        ] {
            for (expected, challenge, target, scheme) in cases {
                let net_log = NetLog::new();
                let registry = HttpAuthHandlerRegistryFactory::create(None, &MockFactory, None);
                let observer = test_support::RecordingObserver::shared();
                net_log.add_observer(observer.clone(), mode);
                let error = registry
                    .create_auth_handler_from_string(
                        challenge,
                        target,
                        &SSLInfo::default(),
                        &NetworkAnonymizationKey::default(),
                        &scheme_host_port(),
                        &NetLogWithSource::make(Some(&net_log), NetLogSourceType::None),
                        None,
                    )
                    .err()
                    .unwrap_or(OK);
                assert_eq!(error, expected);
                let observer = observer.lock().expect("no panic");
                assert_eq!(observer.entries.len(), 1);
                let entry = &observer.entries[0];
                assert_eq!(entry.r#type, NetLogEventType::AuthHandlerCreateResult);
                let Some(Value::String(logged)) = entry.params.get("scheme") else {
                    panic!("no scheme");
                };
                assert!(logged.eq_ignore_ascii_case(scheme), "{logged}");
                let net_error = (expected != OK).then_some(Value::Int(expected));
                assert_eq!(entry.params.get("net_error"), net_error.as_ref());
                // The challenge is logged only with sensitive logging.
                let logged_challenge = (mode == NetLogCaptureMode::IncludeSensitive)
                    .then(|| net_log_string_value(challenge));
                assert_eq!(entry.params.get("challenge"), logged_challenge.as_ref());
            }
        }
    }
}
