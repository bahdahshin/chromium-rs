// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `remoting/host` files for the remote open URL,
//! URL forwarder, resizing host observer, security key handlers, terminal data
//! channels and FTL registration slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported files
//!
//! - `remoting/host/remote_open_url/remote_open_url_message_handler.{h,cc}`
//!   ([`remote_open_url::remote_open_url_message_handler`]), with its unit test.
//! - `remoting/host/remote_open_url/url_forwarder_configurator_linux.{h,cc}`
//!   ([`remote_open_url::url_forwarder_configurator_linux`]). It has no unit test.
//! - `remoting/host/remote_open_url/url_forwarder_control_message_handler.{h,cc}`
//!   ([`remote_open_url::url_forwarder_control_message_handler`]), with its unit test.
//! - `remoting/host/resizing_host_observer.{h,cc}`
//!   ([`resizing_host_observer`]), with its unit test.
//! - `remoting/host/security_key/security_key_auth_handler_mojo.{h,cc}`
//!   ([`security_key::security_key_auth_handler_mojo`]), with its unit test.
//! - `remoting/host/security_key/security_key_data_channel_handler.{h,cc}`
//!   ([`security_key::security_key_data_channel_handler`]), with its unit test.
//! - `remoting/host/terminal_data_channel_manager.{h,cc}`
//!   ([`terminal_data_channel_manager`]), with its unit test.
//! - `remoting/signaling/ftl_registration_manager.{h,cc}`
//!   ([`signaling::ftl_registration_manager`]), with its unit test. The
//!   `RegistrationClientImpl` and the token-getter constructor are ported too;
//!   no C++ test covers them.
//!
//! ## Not ported
//!
//! - Logging (`LOG`, `DLOG`, `VLOG`, `HOST_LOG`). Nothing in the port writes a
//!   log, so the messages that the C++ logs are not written here.
//! - `UrlForwarderConfiguratorLinux` is synchronous. The C++ runs its work on a
//!   thread pool sequence and calls back from there.
//! - The threading checks (`DCHECK_CALLED_ON_VALID_THREAD`, `SequenceChecker`).
//!   The Rust types are not `Send`, so they are used on one thread only.
//!
//! ## Tests not ported
//!
//! - `url_forwarder_configurator_linux` has no C++ unit test.
//!
//! All 16 tests of `terminal_data_channel_manager_unittest.cc` and all six
//! tests of `security_key_auth_handler_mojo_unittest.cc` are ported. All five
//! tests of `ftl_registration_manager` are ported. None of them uses
//! `RegistrationClientImpl`.
//!
//! ## Differences from the C++
//!
//! - Ownership and callbacks: the C++ uses `base::Unretained`, `WeakPtr` and
//!   `OnceCallback`. Here callbacks hold a `Weak` to the state, and a callback
//!   that runs after its owner is dropped does nothing. State that callbacks
//!   share is in `Rc<RefCell<_>>`. Callers take a borrow out of a `RefCell`
//!   before they run a callback, so that a callback can re-enter.
//! - `RemoteOpenUrlMessageHandler`: the callback is removed from the pending map
//!   before it runs.
//! - `ResizingHostObserver::new` takes a `TaskQueue` that the rate limiter uses
//!   for its delayed task. The C++ `base::OneShotTimer` is a delayed task on
//!   that queue here, and a timer that is started again cancels the old task.
//! - `SecurityKeyDataChannelHandler::new` takes the auth handler as
//!   `Weak<RefCell<dyn SecurityKeyAuthHandler>>`. The trait's `get_weak_ptr`
//!   returns a `Weak<dyn ...>` that cannot be used with `&mut` methods.
//! - `SecurityKeyAuthHandlerMojo::new` takes the `TaskQueue` that runs its
//!   timers, and returns the handler. Each receiver is bound to a target that
//!   holds the connection ID, in place of the C++ `ReceiverSet` context. The
//!   `get_weak_ptr` handle forwards to the handler, but its `&mut` methods
//!   cannot be called through the `Rc<dyn ...>` that `upgrade` gives.
//!   `SetRequestTimeoutForTest` panics, as the C++ `NOTREACHED()` does.
//! - `TerminalDataChannelManager::new` takes the platform for the terminal
//!   sessions and the `TaskQueue`, which the C++ gets from the thread.
//!   `OnIncomingChannel`'s channel name is not used, as in the C++. The
//!   terminal output and the process names are written as bytes with the wire
//!   format of the C++, since the generated `TerminalControl` keeps `string`
//!   fields as `String`. Terminal input is read through the generated proto,
//!   so a client message whose input is not UTF-8 is dropped as a whole.
//! - `FtlRegistrationManager`: the registration ID and the auth token are
//!   `bytes` in the protobuf and are kept as `Vec<u8>`. The `RegistrationManager`
//!   trait, which is in another crate, returns `String`, so its getters convert
//!   the bytes with `String::from_utf8_lossy`. The exact bytes are returned by
//!   `FtlRegistrationManager::registration_id_bytes` and
//!   `FtlRegistrationManager::ftl_auth_token_bytes`.
//! - `FtlRegistrationManager::with_token_getter` takes the token getter as a
//!   `Weak` pointer, where the C++ takes a raw pointer that must outlive the
//!   manager. The `provide_certificate` flag is set in builds with debug
//!   assertions, which is the C++ `!defined(NDEBUG)`.
//! - `FtlRegistrationManager`: the traffic annotation of `RegistrationClientImpl`
//!   keeps the name `ftl_registration_manager`, but not the text of its
//!   semantics and policy fields.
//! - `FtlRegistrationManager::sign_out` does not cancel the pending requests
//!   when the client is already borrowed, which happens only when a synchronous
//!   response calls `sign_out` from its own `sign_in_gaia`. No request is left
//!   to cancel then.
//! - `FtlRegistrationManager`: a `None` response is read as an empty one. That
//!   ends with the status for an empty registration ID.
//! - The fake URL forwarder configurator and the fake message pipe for the
//!   tests are in `test_support`, which is not one of this slice's files.
//!
//! ## Notes for other crates
//!
//! - `remoting-host-s12`: its `RegistrationManager` trait returns `String` for
//!   the registration ID and the auth token, which the proto keeps as `bytes`.
//!   Its getters should return bytes. This crate does not change that trait.

pub mod remote_open_url;
pub mod resizing_host_observer;
pub mod security_key;
pub mod signaling;
pub mod terminal_data_channel_manager;

#[cfg(test)]
mod test_support;
