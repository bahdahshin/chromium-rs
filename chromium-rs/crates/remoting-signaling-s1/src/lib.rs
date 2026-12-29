// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of four C++ file pairs of `remoting/base` and `remoting/signaling`:
//!
//! - `remoting/base/oauth_token_manager.{h,cc}`: [`oauth_token_manager`].
//! - `remoting/base/rate_counter.{h,cc}`: [`rate_counter`].
//! - `remoting/base/crash/crashpad_database_linux.{h,cc}`:
//!   [`crashpad_database_linux`].
//! - `remoting/signaling/jingle_message_proto_converter.{h,cc}`:
//!   [`jingle_message_proto_converter`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Every function and constant of the eight C++ files is ported.
//!
//! ## Tests not ported
//!
//! Every `TEST`, `TEST_F` and `TEST_P` of `oauth_token_manager_unittest.cc`
//! (20 tests), `rate_counter_unittest.cc` (4 tests) and
//! `jingle_message_proto_converter_unittest.cc` (32 tests) is ported. Some
//! ports differ from the C++, as listed below.
//!
//! ## Differences from the C++
//!
//! ### OAuth token manager
//!
//! - The requests go through the `GaiaOAuthEnvironment` trait, the API keys
//!   through `ApiKeyCache`, and the clock and delayed tasks through the same
//!   trait. The tests use an in-process fake instead of
//!   `network::TestURLLoaderFactory` and mock time.
//! - The trait has no request cancellation. A timed-out request stays pending
//!   in the fake. The `GaiaOAuthClient` ignores its late answer, because it
//!   was dropped. `ResponseTimeoutIsolatedAndCancelsTimedOutRequest` checks
//!   that the late answer changes nothing. It does not check the C++ assertions
//!   that the loader is disconnected and that one request is pending.
//! - `ScopedGetterWorksWithOAuthTokenGetterProxy` runs the proxy on one
//!   thread. The C++ runs it from a ThreadPool sequence and checks
//!   `RunsTasksInCurrentSequence()`. The port makes the call directly, as
//!   `OAuthTokenGetterProxy` does. The sequence check is not ported.
//! - The views and the manager use `Rc` and are not `Send`. The C++ requires
//!   the same: all calls happen on the manager's sequence.
//! - The response timer is a delayed task of the environment. Stopping it
//!   marks the task stale, and a stale task does nothing when it runs.
//! - `oauth_token_manager::OAuthTokenManager::create_token_getter` returns a `Box`, as the C++
//!   returns a `unique_ptr`. `oauth_token_manager::OAuthTokenManager::create_shared_token_getter`
//!   is an addition, for `OAuthTokenGetterProxy`, which needs a `Weak`. The
//!   C++ `GetWeakPtr()` is the `Rc::downgrade` of its result.
//! - `EXPECT_DEATH_IF_SUPPORTED` checks are `#[should_panic]` tests.
//!
//! ### Jingle message proto converter
//!
//! - The `webrtc::IceCandidate` is used through the codec trait
//!   `WebrtcCandidateCodec`, which the caller supplies. The Rust functions
//!   take the codec as their first argument.
//! - `ConvertUnknownTerminateReason`, `ConvertUnknownAuthMethod` and
//!   `ConvertUnknownSdpType` store the value 999 in the protocol buffer enum
//!   (`ftl::SessionTerminate_Reason`, `ftl::AuthenticationMethod`,
//!   `ftl_webrtc::SessionDescription_SdpType`). A Rust enum cannot hold that
//!   value, so these tests are ported on the proto side.
//!
//! ### Rate counter
//!
//! - `rate_counter::DefaultTickClock` is the process tick clock. The C++
//!   `RateCounter` takes a `TickClock`, and the Rust type takes an
//!   `Rc<dyn Clock>` in `rate_counter::RateCounter::with_tick_clock`.
//!
//! ### Crashpad database (Linux)
//!
//! - The process calls of the C++ (environment, file status, credentials) are
//!   taken from `crashpad_database_linux::CrashpadPathEnvironment`, and
//!   `crashpad_database_linux::StdEnvironment` is the implementation for a
//!   real process. See the module documentation.
//! - `ResolveCrashpadDatabasePath` needs the user id before it checks for root.
//!   The C++ `getuid()` cannot fail. `StdEnvironment` reads the `Uid:` line of
//!   `/proc/self/status`, and when that cannot be read, the port returns an
//!   empty path without trying the other locations.
//! - `ThreadCountFromProcTaskLinkCount` and `GetCurrentProcessThreadCount` do
//!   not log an error when the link count is too small or the stat fails.

pub mod crashpad_database_linux;
pub mod jingle_message_proto_converter;
pub mod oauth_token_manager;
pub mod rate_counter;
