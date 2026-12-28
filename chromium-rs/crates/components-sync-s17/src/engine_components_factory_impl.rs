// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `EngineComponentsFactoryImpl`, from
//! `components/sync/engine/engine_components_factory_impl.h` and `.cc`.
//!
//! The C++ class implements `EngineComponentsFactory` with `unique_ptr` results
//! whose contexts borrow the connection manager. The Rust trait of
//! `components-sync-s1` cannot return a context with a borrow, so the `Build*`
//! functions here are inherent methods. Their arguments are the components that
//! the C++ takes from the caller:
//!
//! - the scheduler's environment ([`SchedulerEnvironment`]) stands for the sync
//!   cycle context and the syncer, which the C++ `BuildScheduler` takes. The
//!   syncer's cycle methods are not ported by a crate yet, so the caller builds
//!   the environment.
//! - [`SyncCycleContextFactory`] builds the sync cycle context from the
//!   connection manager, as the C++ `BuildContext` passes its arguments on.
//! - the connection manager is either a [`SyncServerConnectionManager`] or a
//!   [`LoopbackConnectionManager`], in [`ConnectionManager`].

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};
use components_sync_s1::engine::cancelation_signal::CancelationSignal;
use components_sync_s1::engine::engine_components_factory::{BackoffOverride, Switches};
use components_sync_s3::engine::net::url_translator::append_sync_query_string;
use components_sync_s4::engine::backoff_delay_provider::BackoffDelayProvider;
use components_sync_s4::engine::net::http_post_provider::HttpPostProvider;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use sync_engine_loopback_server_1::environment::LoopbackEnv;
use sync_engine_loopback_server_1::loopback_connection_manager::LoopbackConnectionManager;
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use crate::sync_scheduler_impl::{SchedulerEnvironment, SyncSchedulerImpl};
use crate::sync_server_connection_manager::{
    AbortHandle, PostProviderFactory, SyncServerConnectionManager,
};

/// `kSyncServerSyncPath`: the path of the sync requests.
const SYNC_SERVER_SYNC_PATH: &[u8] = b"/command/";

/// `StripTrailingSlash()`: removes one trailing slash.
///
/// The C++ reads the last character without a check, which fails on an empty
/// string. Here an empty string is returned as it is.
fn strip_trailing_slash(s: &[u8]) -> &[u8] {
    match s.split_last() {
        Some((b'/', rest)) => rest,
        _ => s,
    }
}

/// `MakeConnectionURL()`: the sync server URL, with the sync path and the
/// client id query string.
pub fn make_connection_url<D: UrlFunctions>(deps: &D, sync_server: &GURL, client_id: &str) -> GURL {
    let mut full_path = strip_trailing_slash(sync_server.path()).to_vec();
    full_path.extend_from_slice(SYNC_SERVER_SYNC_PATH);
    let mut path_replacement = Replacements::<u8>::default();
    path_replacement.set_path_str(&full_path);
    let replaced = sync_server.replace_components(deps, &path_replacement);
    append_sync_query_string(deps, &replaced, client_id)
}

/// The HTTP factory getter: the callback that makes the factory when the
/// connection manager is built, once.
pub type HttpPostProviderFactoryGetter<F> = Box<dyn FnOnce() -> F>;

/// `HttpPostProvider` of a factory that makes none: for local sync, which has no
/// HTTP connection. It cannot be made, so the value is never built.
pub enum NoPostProvider {}

impl HttpPostProvider for NoPostProvider {
    fn set_extra_request_headers(&mut self, _headers: &HttpRequestHeaders) {
        match *self {}
    }

    fn set_url(&mut self, _url: &GURL) {
        match *self {}
    }

    fn set_post_payload(&mut self, _content_type: &str, _content: &[u8]) {
        match *self {}
    }

    fn make_synchronous_post(
        &mut self,
        _net_error_code: &mut i32,
        _http_status_code: &mut i32,
    ) -> bool {
        match *self {}
    }

    fn get_response_content_length(&self) -> usize {
        match *self {}
    }

    fn get_response_content(&self) -> &[u8] {
        match *self {}
    }

    fn get_response_header_value(&self, _name: &str) -> String {
        match *self {}
    }

    fn abort(&self) {
        match *self {}
    }
}

/// The factory of [`NoPostProvider`]. Local sync never makes one.
pub enum NoPostProviderFactory {}

impl PostProviderFactory for NoPostProviderFactory {
    type Provider = NoPostProvider;

    fn create(&self) -> (NoPostProvider, Arc<dyn AbortHandle>) {
        match *self {}
    }
}

/// The connection manager that the factory builds: the sync server, or the
/// loopback server for local sync.
pub enum ConnectionManager<'a, F: PostProviderFactory> {
    /// `SyncServerConnectionManager`.
    Server(SyncServerConnectionManager<'a, F>),
    /// `LoopbackConnectionManager`.
    Loopback(LoopbackConnectionManager),
}

/// What [`EngineComponentsFactoryImpl::build_connection_manager`] needs from
/// the process, which the C++ reads itself.
pub struct ConnectionEnvironment {
    /// The feature flags.
    pub features: FeatureList,
    /// The clock of `base::Time::Now()`.
    pub clock: Rc<dyn Clock>,
    /// The histogram sink.
    pub histograms: Histograms,
    /// The environment of the loopback server, used only for local sync.
    pub loopback_env: Box<dyn LoopbackEnv>,
}

/// `SyncCycleContext`'s builder: the C++ `BuildContext` arguments that the
/// builder needs, except the connection manager.
pub struct ContextArgs<'a, T> {
    /// The cache guid of the client.
    pub cache_guid: &'a str,
    /// The birthday of the store.
    pub store_birthday: &'a str,
    /// The bag of chips.
    pub bag_of_chips: &'a [u8],
    /// The poll interval.
    pub poll_interval: TimeDelta,
    /// The email of the account being synced.
    pub account_email: &'a str,
    /// `sync_access_token_fetcher`: null for local sync.
    pub sync_access_token_fetcher: Option<&'a mut T>,
}

/// Builds the sync cycle context. The C++ `SyncCycleContext` is built from the
/// listeners and registries of the caller, which the builder holds.
pub trait SyncCycleContextFactory {
    /// `ServerConnectionManager`.
    type ConnectionManager;
    /// `SyncCycleContext`.
    type Context;
    /// `SyncAccessTokenFetcher`.
    type AccessTokenFetcher;

    /// `SyncCycleContext(connection_manager, ...)`.
    fn create_context(
        &self,
        connection_manager: &mut Self::ConnectionManager,
        args: ContextArgs<'_, Self::AccessTokenFetcher>,
    ) -> Self::Context;
}

/// `EngineComponentsFactoryImpl`: the components of the production sync engine,
/// for the sync server or for local sync.
pub struct EngineComponentsFactoryImpl<F: PostProviderFactory> {
    switches: Switches,
    service_url: GURL,
    http_factory_getter: Option<HttpPostProviderFactoryGetter<F>>,
    local_sync_backend_folder: Option<PathBuf>,
}

impl<F: PostProviderFactory> EngineComponentsFactoryImpl<F> {
    /// `CreateForServerSync(switches, service_url, http_factory_getter)`.
    pub fn create_for_server_sync(
        switches: Switches,
        service_url: GURL,
        http_factory_getter: HttpPostProviderFactoryGetter<F>,
    ) -> Self {
        Self::new(switches, service_url, Some(http_factory_getter), None)
    }

    /// The private constructor. Exactly one of the HTTP factory getter and the
    /// local sync folder is set.
    ///
    /// # Panics
    ///
    /// Panics unless exactly one of the two is set, as the C++ `CHECK_NE` does.
    fn new(
        switches: Switches,
        service_url: GURL,
        http_factory_getter: Option<HttpPostProviderFactoryGetter<F>>,
        local_sync_backend_folder: Option<PathBuf>,
    ) -> Self {
        assert!(http_factory_getter.is_some() != local_sync_backend_folder.is_some());
        Self {
            switches,
            service_url,
            http_factory_getter,
            local_sync_backend_folder,
        }
    }

    /// `BuildScheduler(name, context, cancelation_signal)`. The environment
    /// stands for the context and the syncer. The scheduler ignores the auth
    /// credentials for local sync.
    pub fn build_scheduler<E: SchedulerEnvironment>(
        &self,
        name: &str,
        environment: E,
        queue: TaskQueue,
        features: FeatureList,
        histograms: Histograms,
    ) -> SyncSchedulerImpl<E> {
        let delay = if self.switches.backoff_override == BackoffOverride::ShortInitialRetryOverride
        {
            BackoffDelayProvider::with_short_initial_retry_override()
        } else {
            BackoffDelayProvider::from_defaults()
        };
        let scheduler = SyncSchedulerImpl::new(
            name,
            delay,
            features,
            environment,
            queue,
            histograms,
            // The auth credentials are ignored for local sync.
            self.local_sync_backend_folder.is_some(),
        );
        if self.switches.force_short_nudge_delay_for_test {
            scheduler.force_short_nudge_delay_for_test();
        }
        scheduler
    }

    /// `BuildContext(...)`. Local sync has no access token fetcher.
    ///
    /// # Panics
    ///
    /// Panics if local sync has an access token fetcher, as the C++ `CHECK`
    /// does.
    pub fn build_context<B: SyncCycleContextFactory>(
        &self,
        factory: &B,
        connection_manager: &mut B::ConnectionManager,
        args: ContextArgs<'_, B::AccessTokenFetcher>,
    ) -> B::Context {
        assert!(
            self.local_sync_backend_folder.is_none() || args.sync_access_token_fetcher.is_none()
        );
        factory.create_context(connection_manager, args)
    }

    /// `BuildConnectionManager(cache_guid, cancelation_signal)`. The factory
    /// getter is used once, so this must be called once for the sync server.
    ///
    /// # Panics
    ///
    /// Panics if the HTTP factory getter was used before, as the C++ `CHECK`
    /// on the getter does.
    pub fn build_connection_manager<'a>(
        &mut self,
        cache_guid: &str,
        cancelation_signal: &'a CancelationSignal,
        environment: ConnectionEnvironment,
    ) -> ConnectionManager<'a, F> {
        if let Some(folder) = &self.local_sync_backend_folder {
            return ConnectionManager::Loopback(LoopbackConnectionManager::new(
                folder.clone(),
                environment.loopback_env,
            ));
        }
        let Some(getter) = self.http_factory_getter.take() else {
            panic!("CHECK failed: http_factory_getter_");
        };
        let url_functions = Url::default();
        let url = make_connection_url(&url_functions, &self.service_url, cache_guid);
        ConnectionManager::Server(SyncServerConnectionManager::new_with_environment(
            url,
            getter(),
            cancelation_signal,
            environment.features,
            environment.clock,
            environment.histograms,
        ))
    }
}

impl EngineComponentsFactoryImpl<NoPostProviderFactory> {
    /// `CreateForLocalSync(switches, local_sync_backend_folder)`. The service
    /// URL is empty, and there is no HTTP factory.
    pub fn create_for_local_sync(switches: Switches, local_sync_backend_folder: PathBuf) -> Self {
        Self::new(
            switches,
            GURL::default(),
            None,
            Some(local_sync_backend_folder),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_trailing_slash_removes_one_slash() {
        assert_eq!(strip_trailing_slash(b"/foo/"), b"/foo");
        assert_eq!(strip_trailing_slash(b"/foo"), b"/foo");
        assert_eq!(strip_trailing_slash(b"/"), b"");
        assert_eq!(strip_trailing_slash(b"//"), b"/");
        assert_eq!(strip_trailing_slash(b""), b"");
    }

    #[test]
    fn make_connection_url_appends_the_sync_path() {
        let deps = Url::default();
        let server = url_parse_s1::gurl("https://server/foo/");
        let expected = append_sync_query_string(
            &deps,
            &url_parse_s1::gurl("https://server/foo/command/"),
            "client",
        );
        assert_eq!(make_connection_url(&deps, &server, "client"), expected);
    }

    #[test]
    fn make_connection_url_for_a_bare_host() {
        let deps = Url::default();
        let server = url_parse_s1::gurl("https://server");
        let expected = append_sync_query_string(
            &deps,
            &url_parse_s1::gurl("https://server/command/"),
            "client",
        );
        assert_eq!(make_connection_url(&deps, &server, "client"), expected);
    }
}
