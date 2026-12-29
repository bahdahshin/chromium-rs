// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `remoting/protocol` authentication and channel files.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `host_authentication_config.h` and `.cc`: [`host_authentication_config`].
//! - `session_authz_reauthorizer.h` and `.cc`: [`session_authz_reauthorizer`].
//! - `session_authz_authenticator.h` and `.cc`: [`session_authz_authenticator`].
//! - `spake2_authenticator.h` and `.cc`: [`spake2_authenticator`].
//! - `rejecting_authenticator.h` and `.cc`: [`rejecting_authenticator`].
//! - `channel_dispatcher_base.h` and `.cc`: [`channel_dispatcher_base`].
//! - `message_serialization.h`: [`message_serialization`].
//! - `negotiating_authenticator_base.h` and `.cc`: [`negotiating_authenticator_base`].
//! - `negotiating_host_authenticator.h` and `.cc`: [`negotiating_host_authenticator`].
//! - `pairing_authenticator_base.h` and `.cc`: [`pairing_authenticator_base`].
//! - `pairing_host_authenticator.h` and `.cc`: [`pairing_host_authenticator`].
//! - `me2me_host_authenticator_factory.h` and `.cc`: [`me2me_host_authenticator_factory`].
//!
//! ## Not ported
//!
//! - `NegotiatingAuthenticatorBase::implementing_authenticator` and
//!   `PairingAuthenticatorBase::implementing_authenticator` are missing. The
//!   trait returns a reference to the implementing authenticator, which is kept
//!   in a cell, and a reference into the cell cannot be returned. The
//!   negotiating and pairing hosts return themselves.
//! - `ChannelDispatcherBase::message_pipe` has no accessor. The pipe is taken out
//!   of its cell while it runs a call, so no reference to it can be returned.
//!   `send` replaces the calls that derived classes make through it.
//!
//! ## Tests not ported
//!
//! None. The 20 `TEST_F` tests of the three unit-test files are ported:
//! `session_authz_reauthorizer_unittest.cc` (4), `spake2_authenticator_unittest.cc`
//! (2) and `session_authz_authenticator_unittest.cc` (14, including the three
//! teardown tests). The last file needs fakes for the service client, the
//! client authenticator and the underlying authenticator. Those are written in
//! its test module. The test module of `spake2_authenticator` is shared for the
//! SPAKE2 backend.
//!
//! ## Differences from the C++
//!
//! - `GetAuthKey` returns a copy of the key. The C++ returns a reference, which
//!   can point into an authenticator inside this one.
//! - The SPAKE2 tests use a stand-in for BoringSSL's SPAKE2 engine. Both
//!   peers derive the same key when they have the same secret, and different
//!   keys otherwise. The host certificate is a stand-in string. The C++ tests
//!   use the real engine, so the real key derivation is not tested here.
//! - `Spake2Authenticator::create_for_host` does not keep the key pair,
//!   because the C++ `.cc` never reads it.
//! - `HostAuthenticationConfig` has a `spake2_backend` field, which the C++
//!   struct does not have.
//! - The client is borrowed during each of its calls. A callback that the client
//!   runs synchronously must not start another call through the same client, or
//!   the port panics at the `RefCell`. The reauthorization timers call the client
//!   from the task queue, never from inside another call.
//! - While the underlying authenticator of `SessionAuthzAuthenticator` runs a
//!   call, it is out of its slot. Meanwhile `state()` reports `ProcessingMessage`,
//!   where the C++ reports the underlying state.
//! - `ChannelDispatcherBase::send` called while the pipe runs a call (for
//!   example from `on_channel_initialized`, which the pipe calls from `start`)
//!   queues the message, serialized, and sends it when the call returns. The
//!   C++ `Send` sends at once. The `done` callback runs in both.
//! - `NegotiatingAuthenticatorBase` copies the session policies of the current
//!   authenticator when the state first becomes `Accepted`, and returns the
//!   copy. The C++ returns a pointer into the authenticator.
//! - `CreateSpakeAuthenticatorWithPin`, the pure virtual method of
//!   `PairingAuthenticatorBase`, is a callback that the constructor takes. The
//!   host's version creates the SPAKE2 authenticator with the PIN. The client's
//!   asynchronous PIN prompt is not part of this port.
//! - The reauthorizer and the SessionAuthz authenticator take the task queue
//!   that runs their timers. The C++ uses the current sequence.
//! - `LOG(FATAL)` in the reauthorizer, which fires when the reauthorizer is
//!   still alive 30 seconds after a failure was reported, is a panic.
//! - A null response from the service on success is reported as an `INTERNAL`
//!   failure. The same applies to a null underlying authenticator from the shared secret callback.
//! - While the underlying authenticator of `NegotiatingAuthenticatorBase` runs a
//!   call, `credentials_type()` reports `Unknown` and `started()` reports
//!   `false`. A state change notification that comes meanwhile is held until
//!   the call returns.

pub mod channel_dispatcher_base;
pub mod host_authentication_config;
pub mod me2me_host_authenticator_factory;
pub mod message_serialization;
pub mod negotiating_authenticator_base;
pub mod negotiating_host_authenticator;
pub mod pairing_authenticator_base;
pub mod pairing_host_authenticator;
pub mod rejecting_authenticator;
pub mod session_authz_authenticator;
pub mod session_authz_reauthorizer;
pub mod spake2_authenticator;

pub(crate) mod child;
