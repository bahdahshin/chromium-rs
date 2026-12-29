// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `remoting/host`, and `storage/browser/blob/blob_handle`.
//!
//! Ported C++ files:
//! - `remoting/host/agent_integration_control_message_handler.{h,cc}`
//! - `remoting/host/continue_window.{h,cc}`
//! - `remoting/host/corp_signaling_connector.{h,cc}`
//! - `remoting/host/linux/dbus_interfaces/org_gnome_ScreenSaver.h`
//! - `remoting/host/linux/portal_capture_stream_manager.{h,cc}`
//! - `remoting/host/me2me_heartbeat_service_client.{h,cc}`
//! - `remoting/host/native_messaging/native_messaging_writer.{h,cc}`
//! - `remoting/host/pam_authorization_factory_posix.{h,cc}`
//! - `remoting/host/setup/host_starter_oauth_helper.{h,cc}`
//! - `remoting/host/setup/host_starter_base.{h,cc}`
//! - `remoting/host/setup/cloud_host_starter.{h,cc}`
//! - `storage/browser/blob/blob_handle.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `storage/browser/blob/blob_handle.h`: `BlobHandle::get`, `BlobHandle::operator->`
//!   and `BlobHandle::operator*`. The mojo remote of `chromium_mojom` does not hand
//!   out a reference to the interface, since the interface lives on its own queue.
//!   The calls go through [`blob_handle::BlobHandle::call`] instead.
//!
//! ## Tests not ported
//!
//! None. Every `TEST_F` of the unit tests of the slice is ported. The two
//! `PamAuthorizerUafTest` tests make the underlying authenticator drop a copy of
//! the wrapper during a call. Here the wrapper is held in an `Rc`, and the caller
//! keeps its own copy during the call, as safe Rust requires.
//!
//! ## Differences from the C++
//!
//! - Backoff: the connector's back-off entries read the clock of the task queue,
//!   which is the clock the timers use. The C++ backoff reads the system clock.
//! - Callbacks that hold a `Weak` of an owner check that the owner is still alive
//!   before they run. Each owner keeps its own state in a `RefCell`, and no borrow
//!   is held while a callback or a delegate runs.
//! - `BlobHandle` has no `get`, `operator->` or `operator*`. Calls go through
//!   `BlobHandle::call`, because a reference to the Mojo interface can not be
//!   handed out while the handle keeps its state. `BlobHandle::clone_blob` posts
//!   the `Clone()` call to the queue, while the C++ sends it at once.
//! - `BlobHandle::is_bound` is the connection state of the Mojo remote.
//! - `HostStarterBase` takes the key pair, the daemon controller, the API key
//!   cache and the OAuth environment in its constructor. The C++ creates them, as
//!   the crate has no platform defaults. `StartHost` is an inherent method, and
//!   [`setup::host_starter_base::HostStarterHandle`] implements `HostStarter`.
//!   The `DCHECK` of `StartHost` is a `debug_assert!`, and the `CHECK` on the
//!   authorization code and redirect URL is an `assert!`.
//! - `ProvisionCloudInstance` takes the version of the build as a parameter.
//! - Getters of `HostStarterBase` return copies.
//! - `PamAuthorizationFactory` takes the local login check as a function, since
//!   PAM is not in any crate of the workspace. The session policies are copied
//!   once, when they are first asked for.
//! - `PamAuthorizer::implementing_authenticator` returns the wrapper itself, not
//!   the innermost authenticator as the C++ does. The underlying authenticator
//!   sits in a `RefCell`, so a reference to it can not be returned. While the
//!   underlying authenticator is running, its state reads as `ProcessingMessage`,
//!   and `started()` as true, since it is not in its slot.
//! - `PamAuthorizer::get_session_policies` returns `None` until the local login
//!   is checked, which happens once the underlying authenticator has accepted the
//!   client. The policies are copied then, since a reference can not come out of
//!   the slot. The C++ returns the policies of the underlying authenticator at
//!   every call.
//! - `PamAuthorizationFactory::create_authenticator` returns `None`, and makes no
//!   wrapper, if the underlying factory returns no authenticator.
//! - `Me2MeHeartbeatServiceClient` takes its settings in a parameter struct. A
//!   response that has no body while the status is OK gives an internal error.
//! - `PortalCaptureStreamManager` takes the webrtc screen-cast stream as a
//!   factory, since the default stream is not ported. `get_active_stream_initial_rects`
//!   returns copies of the rectangles. The handle of the PipeWire remote is an
//!   index into the descriptors of the reply, and the other descriptors are closed.
//!   `add_virtual_stream` and `remove_virtual_stream` panic, as the C++ `NOTREACHED()`.
//! - Logging is left out, since the crate has no logging facility. The error
//!   texts are kept.
//! - Calls that the C++ makes through `base::OnceCallback` with a `Unretained`
//!   pointer hold a `Weak` in the Rust port.
//! - `ContinueWindow` runs the disconnect of its timer without the check of the
//!   activation delay. The disconnect timer runs 5 minutes after the activation
//!   delay of 2 seconds has started, so the check is always false by then.
//! - `AgentIntegrationControlMessageHandler` sends a reply only while the pipe is
//!   connected.
//! - `HostStarterOAuthHelper` does nothing when the OAuth client reports a second
//!   error, or a second user email, since the callbacks were already taken.
//! - `CloudHostStarter` reports a token response that is JSON but not an object
//!   as a missing access token field.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod agent_integration_control_message_handler;
pub mod blob_handle;
pub mod continue_window;
pub mod corp_signaling_connector;
pub mod linux;
pub mod me2me_heartbeat_service_client;
pub mod native_messaging;
pub mod pam_authorization_factory_posix;
pub mod setup;

#[cfg(test)]
mod test_support;
