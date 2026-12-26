// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/proxy_resolution`.
//!
//! C++ files covered (in part):
//!
//! - `net/proxy_resolution/configured_proxy_resolution_service.h` and
//!   `configured_proxy_resolution_service.cc`, as
//!   [`configured_proxy_resolution_service`]. Only the parts listed below are
//!   ported. The file is not complete.
//!
//! ## Not ported
//!
//! The class `ConfiguredProxyResolutionService` is not ported. Its state
//! machine needs types that no crate has yet:
//!
//! - `ConfiguredProxyResolutionRequest` (`configured_proxy_resolution_request.h`),
//!   which the service creates, starts, pauses and resumes for each request.
//! - `InitProxyResolver` (`init_proxy_resolver.h`), which downloads and tests
//!   the PAC script.
//! - `PacFileDeciderPoller` (`pac_file_decider_poller.h`), which polls the PAC
//!   script for changes.
//! - `PacFileFetcher` (`pac_file_fetcher.h`) and `DhcpPacFileFetcher`
//!   (`dhcp_pac_file_fetcher.h`).
//! - `ProxyResolutionUrlSanitizer` (`proxy_resolution_url_sanitizer.h`), which
//!   `ResolveProxy` calls on each URL.
//! - `MultiThreadedProxyResolverFactory` (`multi_threaded_proxy_resolver.h`),
//!   which the Linux branch of `CreateSystemProxyResolverFactory` returns.
//! - `ProxyConfigServiceFixed` (`proxy_config_service_fixed.h`), which the
//!   `CreateFixed*ForTest` functions use.
//!
//! The service also needs a `ProxyConfig` copy. `ProxyConfig` is not `Clone`
//! in `net-proxy-resolution-s1`, because a copy needs the rule parser. The
//! service copies configs in `UpdateEffectiveConfig` and in the fallback path.
//!
//! These C++ functions are not ported: all of the `ConfiguredProxyResolutionService`
//! member functions, `SystemProxyResolver::GetProxyForURL` and
//! `SystemRequest::GetLoadState`, `ProxyResolverFactoryForSystem`, and
//! `CreateSystemProxyResolverFactory`. `SystemProxyResolver`'s constructor and
//! `OnShutdown` are ported. The Windows and Apple branches are other
//! systems and are not ported in any case.
//!
//! ## Tests not ported
//!
//! `configured_proxy_resolution_service_unittest.cc` is not ported. It needs the
//! service, and the PAC and URL parsers. The tests here cover the resolvers,
//! the factories and the NetLog parameters.
//!
//! ## Differences from the C++
//!
//! - [`configured_proxy_resolution_service::ProxyResolverFactory`] is a trait
//!   that the caller implements, because `proxy_resolver_factory.h` has no crate.
//! - The C++ `UsePacString` uses the URL parser's default dependencies. The
//!   resolvers here take the dependencies as a [`net_base_s2::proxy_server::ProxyDeps`]
//!   value, supplied by the caller.
//! - The PAC string is a `&str`. C++ strings may hold any bytes. The caller
//!   must pass UTF-8.
//! - `ProxyResolverFromPacString` and its factory need `Clone` for their
//!   dependencies, since the factory creates a resolver for each request.
//! - The `DCHECK` and `NOTREACHED` messages and the `VLOG` logs are not ported.

pub mod configured_proxy_resolution_service;
