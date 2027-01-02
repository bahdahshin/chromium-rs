// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/signin/internal/identity_manager`,
//! `components/prefs`, `components/private_ai`, `components/private_verification_tokens`
//! and `components/download`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files ported
//!
//! - `components/prefs/default_pref_store.{h,cc}`: [`default_pref_store`].
//! - `components/prefs/wrap_with_prefix_pref_store.{h,cc}`:
//!   [`wrap_with_prefix_pref_store`].
//! - `components/private_ai/proto_utils/google_rpc_code.{h,cc}`:
//!   [`google_rpc_code`].
//! - `components/signin/internal/identity_manager/account_capabilities_fetcher.{h,cc}`:
//!   [`account_capabilities_fetcher`]. The base class with `start`, the
//!   helpers and the callbacks. The subclass supplies `StartImpl` through
//!   [`account_capabilities_fetcher::AccountCapabilitiesFetchImpl`].
//! - `components/signin/internal/identity_manager/oauth_multilogin_token_request.{h,cc}`:
//!   [`oauth_multilogin_token_request`].
//! - `components/download/internal/background_service/client_set.{h,cc}`:
//!   [`client_set`].
//! - `components/download/internal/background_service/debugging_client.{h,cc}`:
//!   [`debugging_client`].
//! - `components/download/internal/background_service/model.h`: [`model`]
//!   (interfaces only).
//! - `components/download/public/background_service/navigation_monitor.h`:
//!   [`navigation_monitor`] (interfaces only).
//! - `components/download/public/common/download_interrupt_reason_values.h`:
//!   [`download_interrupt_reason_values`].
//! - `components/private_verification_tokens/common/private_verification_tokens_fetcher.{h,cc}`:
//!   [`private_verification_tokens_fetcher`]. The queue of the loader is an
//!   extra argument of `create` and `create_for_proxy`, since the C++ takes the
//!   current sequence.
//!
//! ## Not ported
//!
//! These parts of the C++ files are not in this crate:
//!
//! - The Android part of `account_capabilities_fetcher_unittest.cc`
//!   (`#if BUILDFLAG(IS_ANDROID)`). The Android fetcher is not part of this
//!   slice, and the Linux build does not compile it.
//! - The trace events and the `VLOG` messages of
//!   `account_capabilities_fetcher_gaia`, and the log messages of
//!   `tls_certificate_downloader`.
//! - The sequence checks of `tls_certificate_downloader` and
//!   `private_verification_tokens_fetcher`. The queue that is given to them
//!   takes the place of the current sequence.
//!
//! ## Tests not ported
//!
//! The 8 tests of `account_capabilities_fetcher_unittest.cc` for the Gaia
//! fetcher are ported in `account_capabilities_fetcher_gaia`. The 11 tests of
//! `components/private_ai/tls_certificate_downloader_unittest.cc` are ported in
//! `tls_certificate_downloader_tests`.
//!
//! The base class of `account_capabilities_fetcher` has its own tests in its
//! module: the accessors, `Start` and its single call, the order of the
//! callbacks, a second completion and a second start.
//!
//! The tests of the other ported unit test files are ported: `default_pref_store_unittest.cc`
//! (`NotifyPrefValueChanged`), `wrap_with_prefix_pref_store_unittest.cc` (all 29
//! tests), `google_rpc_code_unittest.cc` (all 8 tests),
//! `client_set_unittest.cc` (`TestGetClient`, `TestGetRegisteredClients`) and
//! `private_verification_tokens_fetcher_unittest.cc` (all 15 tests).
//!
//! The fetcher tests use a fake `URLLoaderFactory` in their own module. It runs
//! the interceptor as a task, after the loader has started its timeout timer,
//! as C++ does. Its watchers poll the pipes every millisecond of mock time.
//!
//! ## Differences from the C++
//!
//! - `DefaultPrefStore::begin()` and `end()` are replaced by
//!   `DefaultPrefStore::values()`, which returns a copy of the map.
//! - `PrefStore::GetValue` returns a copy of the value, not a pointer.
//! - `WrapWithPrefixPrefStore` is always shared as `Rc`, since it observes its
//!   target. Its destructor does not remove it from the target's observers:
//!   the target holds only weak references, so a dropped store is skipped.
//! - `TestingPrefStore`, which the tests of `wrap_with_prefix_pref_store` use,
//!   is a fake in the test code of that module, since no crate has it. Its
//!   `has_read_error_delegate` is true once `read_prefs_async` was called.
//! - `GoogleRpcCode` is written in [`google_rpc_code`], since the generated
//!   code of `google_rpc_code.proto` is in no crate. The entries are those of
//!   the `.proto` file. `parse_google_rpc_code` takes the reason as bytes.
//! - `DebuggingClient` posts its upload-data callback to the task queue that
//!   its owner gives it, since there is no current sequence. `ClientSet::new`
//!   takes that queue as a second argument.
//! - `ClientSet::get_client` takes `&mut self`, since a client changes its
//!   state when it is called. The C++ returns a raw pointer from a const method.
//! - `OAuthMultiloginTokenRequest` is always shared as `Rc`. The token manager
//!   holds only a weak reference to it, so the owner keeps it alive.
//! - `DownloadClient` is the enum of `components-download-s1`. The C++ `Model`
//!   and `NavigationMonitor` return pointers and weak pointers; here they
//!   return copies, and weak references.
//! - `download_interrupt_reason_values.h` is an X-macro. Its entries are in
//!   [`download_interrupt_reason_values`] with their C++ names. The values
//!   that the includers add, such as `DOWNLOAD_INTERRUPT_REASON_NONE`, are not
//!   in this file.
//! - `AccountCapabilitiesFetcherGaia` is a handle around shared state. The
//!   generic `AccountCapabilitiesFetcher` cannot be reused, since the token and
//!   the fetch complete later and must reach the state. Its callbacks take the
//!   state out of the cell before they run, and the fetcher detects that it was
//!   destroyed in a callback with a weak reference, where C++ uses a `WeakPtr`.
//!   The C++ `DCHECK` on the token request pointer compares account IDs.
//! - `TlsCertificateDownloader::new` takes an `Option<NetworkContextGetter>`,
//!   since the getter is optional in the tests. Response bodies are `Vec<u8>`,
//!   and the factory is a `RemoteUrlLoaderFactory` that forwards through the
//!   mojo remote. The loader is `SimpleURLLoader` with the traffic annotation of
//!   `private_ai_cert_fetch`.
//! - `DownloadDriver::Client` is the trait `DownloadDriverClient`, and the
//!   client pointer of `Initialize` is a `Weak` reference.

pub mod account_capabilities_fetcher;
pub mod account_capabilities_fetcher_gaia;
pub mod client_set;
pub mod debugging_client;
pub mod default_pref_store;
pub mod download_driver;
pub mod download_interrupt_reason_values;
pub mod google_rpc_code;
pub mod model;
pub mod navigation_monitor;
pub mod oauth_multilogin_token_request;
pub mod private_verification_tokens_fetcher;
pub mod tls_certificate_downloader;
pub mod wrap_with_prefix_pref_store;

#[cfg(test)]
mod tls_certificate_downloader_tests;
