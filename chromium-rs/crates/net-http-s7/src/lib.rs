// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the HTTP authentication files of Chromium's `net/http`.
//!
//! ## C++ files covered
//!
//! - `net/http/http_auth.h`, `net/http/http_auth.cc`
//! - `net/http/http_auth_challenge_tokenizer.h`, `net/http/http_auth_challenge_tokenizer.cc`
//! - `net/http/http_auth_filter.h`, `net/http/http_auth_filter.cc`
//! - `net/http/http_auth_handler.h`, `net/http/http_auth_handler.cc`
//! - `net/http/http_auth_handler_factory.h`, `net/http/http_auth_handler_factory.cc`
//! - `net/http/http_auth_mechanism.h`, `net/http/http_auth_mechanism.cc`
//! - `net/http/http_auth_preferences.h`, `net/http/http_auth_preferences.cc`
//! - `net/http/http_auth_scheme.h`, `net/http/http_auth_scheme.cc`
//! - `net/http/url_security_manager.h`, `net/http/url_security_manager.cc`
//! - `net/http/url_security_manager_posix.cc` (as `create_url_security_manager`)
//!
//! ## Not ported
//!
//! - The Basic, Digest, NTLM and Negotiate handlers and their factories. The
//!   registry takes them through [`http_auth_handler_factory::AuthSchemeFactories`].
//! - The Negotiate mechanisms (GSSAPI, Windows SSPI, Android). The mechanism
//!   is the [`http_auth_mechanism::HttpAuthMechanism`] trait.
//! - `url_security_manager_win.cc` and the Android account type in
//!   `http_auth_preferences`, which are for other systems.
//! - The `DCHECK`s.
//!
//! ## Tests not ported
//!
//! - The tests of the handlers and the mechanisms, which need the schemes that
//!   are not ported.
//! - `BasicFactoryRespectsHTTPEnabledPref` and the parts of the other
//!   `http_auth_handler_factory_unittest.cc` and `http_auth_unittest.cc` cases
//!   that check the real Basic, Digest, NTLM and Negotiate handlers. The cases
//!   run here with simple factories that check only the scheme and the realm.
//!
//! ## Differences from the C++
//!
//! - `HttpAuth` is a module of free functions, and `HttpAuth::Target` is an
//!   enum with `None` for `AUTH_NONE`.
//! - `HttpAuthPreferences` is plain state. The virtual getters of the C++ are
//!   not overridable, and the test overrides are plain setters.
//! - `HttpAuthHandler` is a trait with a [`http_auth_handler::HttpAuthHandlerState`]
//!   that the implementations hold. A handler with an asynchronous token calls
//!   `on_generate_auth_token_complete` itself, instead of getting a callback that
//!   is bound to it.
//! - `URLSecurityManager::Create()` is [`url_security_manager::create_url_security_manager`],
//!   which is the Linux allowlist manager.
//! - The `HttpAuthHandlerRegistryFactory` owns its factories, and the
//!   preferences are an `Rc`, which replaces the raw C++ pointers.
//! - The default allowlist parses rules with the default feature list, since
//!   the C++ reads the global feature list.

pub mod http_auth;
pub mod http_auth_challenge_tokenizer;
pub mod http_auth_filter;
pub mod http_auth_handler;
pub mod http_auth_handler_factory;
pub mod http_auth_mechanism;
pub mod http_auth_preferences;
pub mod http_auth_scheme;
pub mod url_security_manager;

#[cfg(test)]
mod test_support;
