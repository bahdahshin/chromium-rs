// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's net/device_bound_sessions, and of
//! net/shared_dictionary.
//!
//! C++ files covered (each module has the name of its C++ file, and a header
//! and its source share one module):
//!
//! - net/device_bound_sessions: `refresh_result.h`, `session_key.h`,
//!   `session_usage.h` and `.cc`, `cookie_access_check_params.h`,
//!   `deletion_reason.h`, `session_access.h` and `.cc`, `failed_request.h` and
//!   `.cc`, `session_error.h`, `inclusion_result.h`, `session_params.h`,
//!   `session_inclusion_rules.h`, `session_challenge_param.h` and `.cc`,
//!   `cookie_craving_display.h` and `.cc`, `url_rule_display.h` and `.cc`,
//!   `session_inclusion_rules_display.h` and `.cc`, `session_display.h` and
//!   `.cc`, `challenge_result.h`, `session_event.h` and `.cc`, `dbsc_request.h`
//!   and `.cc`, `cookie_craving.h`, `session.h`, `registration_fetcher_param.h`,
//!   `session_service.h` and `.cc`.
//! - net/shared_dictionary: `shared_dictionary.h`,
//!   `shared_dictionary_isolation_key.h` and `.cc`, and
//!   `shared_dictionary_getter.h`.
//!
//! The functions that the `.cc` files of the slice define are ported, and each
//! one was compared with the C++. The functions that the headers declare but
//! whose bodies are in `.cc` files outside the slice are listed under Not
//! ported, and they are marked `missing` in PORTED.tsv.
//!
//! ## Not ported
//!
//! Some headers declare functions whose bodies are in `.cc` files that are not
//! in this slice. Those bodies are not here:
//!
//! - `session_inclusion_rules.cc`: the constructors, `Create`,
//!   `EvaluateRequestUrl`, `MayIncludeOrigin`, `AllowsRefreshForInitiator`,
//!   `ToProto`, `CreateFromProto`, `ToDisplay`, `DebugString`, and the list of
//!   URL rules (`UrlRule`) of `SessionInclusionRules`. The class here has the
//!   fields that its accessors read. `from_fields` makes it.
//! - `session_error.cc`: `SessionError::GetDeletionReason`, `IsServerError` and
//!   `GetRefreshResult`.
//! - `registration_fetcher_param.cc`: the constructors, `CreateIfValid`,
//!   `CreateInstanceForTesting` and `ParseItem`. `from_fields` makes the object.
//! - `cookie_craving.cc`: `CookieCraving::Create` and every other method. Only
//!   the type is here, with the `CookieBase` that it derives from.
//! - `session.cc`: `CreateIfValid`, `CreateFromProto`, `ToProto`, `ToDisplay`,
//!   `IsInScope`, `MinimumBoundCookieLifetime`, `IncludesUrl` and the other
//!   methods that are not accessors. The class here has its fields, except the
//!   `BackoffEntry` that the methods of `session.cc` use. `from_fields` makes the
//!   object.
//! - `session_service.cc`: `SessionService::Create` is here as `create`. The
//!   `#if BUILDFLAG(ENABLE_DEVICE_BOUND_SESSIONS)` branch is the `enabled`
//!   argument, which returns `None` when it is false. `create` takes the key
//!   services and the function that makes the implementation.
//! - `session_service_impl.cc` (`SessionServiceImpl`) and
//!   `session_store_impl.cc` are not in this slice. `SessionService` is the
//!   trait that they implement.
//! - `URLRequest` and `URLRequestContext` are not ported. `DbscRequest` reads the
//!   request through the trait `DbscRequestSource`, and the context is
//!   `&dyn Any`.
//! - `SessionService::Create` does not take a `URLRequestContext`. Its callers
//!   pass the key service of the context, or the shared one.
//!
//! ## Tests not ported
//!
//! - `session_service_unittest.cc`: `HasService` and `NoService`. They need a
//!   `URLRequestContext` made by the test builder, and the fake unexportable key
//!   provider, which are not ported.
//! - `session_inclusion_rules_unittest.cc`, `cookie_craving_unittest.cc`,
//!   `registration_fetcher_param_unittest.cc` and `session_unittest.cc` test the
//!   functions of the `.cc` files listed above, which are not in this crate.
//!
//! The tests of `session_usage_unittest.cc` (2 tests),
//! `session_challenge_param_unittest.cc` (22 tests) and
//! `shared_dictionary_isolation_key_unittest.cc` (8 tests) are ported.
//!
//! ## Differences from the C++
//!
//! - Functions that use the URL parser or the registry through globals take
//!   them as arguments: `deps: &impl UrlFunctions` and `graph: &dyn SuffixSet`.
//!   `SharedDictionaryIsolationKey::maybe_create` and
//!   `get_pervasive_isolation_key` do this. `DbscRequest::url` and `url_chain`
//!   take no arguments, so they use `url_parse_s1::Url::default()` as the parser.
//! - `log_session_deletion_reason` records to a `Histograms` that the caller
//!   passes in. The C++ uses the global histogram system.
//! - `DbscRequest` wraps a `&dyn DbscRequestSource`. A reference is never null,
//!   so the `CHECK` on a null request is not needed. Its setters take `&self`,
//!   because the request keeps the session usage in a cell, and
//!   `unnormalized_request` returns a shared reference.
//! - `DbscRequest::should_force_ignore_site_for_cookies` asks the request's
//!   delegate through `NetworkDelegateRef`, and passes the request to it.
//! - `SharedDictionaryIsolationKey::get_pervasive_isolation_key` returns a value
//!   and makes it on each call, because `Origin` is not `Sync` and cannot be in
//!   a shared static.
//! - `SharedDictionary`, `SessionService` and `DbscRequestSource` are traits.
//!   `scoped_refptr` is `Rc`, and a null pointer is `None`. A
//!   `base::RepeatingCallback` is `Rc<dyn Fn>` and a `base::OnceCallback` is
//!   `Box<dyn FnOnce>`.
//! - `ScopedClosureRunner` and `CallbackListSubscription` are both a
//!   `chromium_base::observers::Subscription`.
//! - The fields named `type` are `error_type` (`SessionError`) and `kind`
//!   (`SessionParams::Scope::Specification`).
//! - `FailedRequest::response_error_body` is `Vec<u8>`, because the body comes
//!   from the network. The C++ `std::string` may hold any bytes.
//! - `SessionAccess::with_cookies` and `SharedDictionaryIsolationKey::new` check
//!   their inputs with `assert!`, as the C++ `CHECK`s do, and say so under
//!   `# Panics`.
//! - `SessionEvent::default()` makes its `event_id` with `SystemRandom`, as
//!   `base::UnguessableToken::Create()` does in C++.
//! - `AbslHashValue` is the derived `Hash`, and `AbslStringify` is the `Display`
//!   implementation of `SigningQuotaOperation`.
//! - The `kMaxValue` constants are the `MAX_VALUE` associated constants.
//! - The persisted enums keep their C++ numeric values. The deprecated values
//!   are not in the enums, and their numbers are not reused.

pub mod challenge_result;
pub mod cookie_access_check_params;
pub mod cookie_craving;
pub mod cookie_craving_display;
pub mod dbsc_request;
pub mod deletion_reason;
pub mod failed_request;
pub mod inclusion_result;
pub mod refresh_result;
pub mod registration_fetcher_param;
pub mod session;
pub mod session_access;
pub mod session_challenge_param;
pub mod session_display;
pub mod session_error;
pub mod session_event;
pub mod session_inclusion_rules;
pub mod session_inclusion_rules_display;
pub mod session_key;
pub mod session_params;
pub mod session_service;
pub mod session_usage;
pub mod shared_dictionary;
pub mod shared_dictionary_getter;
pub mod shared_dictionary_isolation_key;
pub mod url_rule_display;
