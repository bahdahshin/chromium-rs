// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's remoting host that are in this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `remoting/host/file_transfer/directory_helpers.h` and `.cc`
//! - `remoting/host/linux/gdm_dbus_constants.h`
//! - `remoting/host/linux/gdm_remote_display_manager.h` and `.cc`
//! - `remoting/host/linux/gdm_remote_user_desktop_session_creator.h` and `.cc`
//! - `remoting/host/security_key/security_key_auth_handler.h` and `.cc`
//! - `remoting/signaling/ftl_services_context.h` and `.cc`
//! - `remoting/protocol/webrtc_data_stream_adapter.h` and `.cc`
//!
//! ## Not ported
//!
//! - The non-POSIX branch of `SecurityKeyAuthHandler::Create()`. It makes no
//!   handler and returns null, and this port is for Linux. The two handler
//!   classes, `SecurityKeyAuthHandlerMojo` and `SecurityKeyAuthHandlerPosix`,
//!   are in no crate, so `create()` takes their constructors as parameters.
//! - The `CHECK_IS_TEST()` of `GetFileUploadDirectory()` for the testing folder.
//!   It is not checked in this port.
//! - The `LOG` and `HOST_LOG` calls, and `DCHECK_CALLED_ON_VALID_SEQUENCE`. The
//!   crates of this project do not port logging. The `DCHECK`s are
//!   `debug_assert!`s. The sequence check is replaced by the types: the classes
//!   are not `Send`.
//! - `NOTIMPLEMENTED()` in the default `BindSecurityKeyForwarder()` is not
//!   logged. The receiver is dropped, which is what the C++ does at the end of
//!   the call.
//! - The `ChromeOS` branch of `GetFileUploadDirectory()`. Its key,
//!   `chrome::DIR_DEFAULT_DOWNLOADS_SAFE`, is in `chrome/common/chrome_paths.h`,
//!   which is in no crate. The caller passes [`file_transfer::directory_helpers::PathKey`].
//! - `VERSION_MAJOR`, `VERSION_BUILD`, `VERSION_PATCH` and the platform of the
//!   build configuration. They are in `chrome/version.h` and
//!   `build/build_config.h`, which are in no crate. The caller passes a
//!   `BuildInfo`.
//! - The `ScopedAllowBaseSyncPrimitivesOutsideBlockingScope` helper of the
//!   WebRTC adapter. It only lets the C++ wait in a blocking scope, which this
//!   port does not do.
//!
//! ## Tests not ported
//!
//! - `remoting/host/linux/gdm_remote_user_desktop_session_creator_unittest.cc`:
//!   all three tests are ported.
//! - `remoting/signaling/ftl_services_context_unittest.cc`: all five tests are
//!   ported.
//! - The C++ files `gdm_remote_display_manager`, `security_key_auth_handler`
//!   and `webrtc_data_stream_adapter` have no unit tests in the slice.
//!   `webrtc_data_stream_adapter` has tests here, with a fake data channel
//!   and a fake event handler. `security_key_auth_handler` has tests of
//!   `create()` and of its statics, with a fake handler. These tests are not
//!   in the C++, and their expected values are derived from the C++ code.
//!   `gdm_remote_display_manager` has no tests in this crate: each of its
//!   operations needs a D-Bus connection.
//!
//! ## Differences from the C++
//!
//! - `GdmRemoteDisplayManager` and the other classes that hold callbacks are
//!   not `Send`. The D-Bus callbacks reach the class through `Weak` pointers to
//!   its shared state. A callback whose object was destroyed is dropped without
//!   running, as the C++ `WeakPtr` does.
//! - The observer of `GdmRemoteDisplayManager` is an `Rc<RefCell<dyn Observer>>`
//!   that the manager keeps alive. The C++ keeps a raw pointer that must outlive
//!   the manager. The observer receives a copy of the `RemoteDisplay`, not a
//!   reference to the stored one, so that it cannot borrow the manager's state.
//! - `GdmRemoteDisplayManager::version()` returns a `String`, not a reference.
//! - The GVariant types of the C++ templates, such as `GVariantRef<"a{sv}">`,
//!   are `GVariantRef` values. Their types are checked at run time. The GDM
//!   constants are `&str`, and an `ObjectPathCStr` is made where a call needs
//!   one, with an error if the path is invalid.
//! - The method, property and signal descriptions of the generated D-Bus headers
//!   are implemented on local marker types in `linux::dbus_specs`. The orphan
//!   rule does not let this crate implement the trait on the types of the
//!   generated modules.
//! - `DirectoryHelpers`: the upload-folder override and the security key
//!   handler's testing callback are kept per thread, since the tests run on
//!   several threads. The C++ keeps them in globals.
//! - `FtlServicesContext::CreateRequestHeader()` takes the token as bytes. The
//!   request ID is a random version 4 UUID, made from the random token source
//!   of `chromium-base`.
//! - `WebrtcDataStreamAdapter::new()` takes the `TaskQueue` on which its posted
//!   tasks run. The C++ uses the current sequence. The WebRTC data channel is
//!   the trait `DataChannelInterface`, since the WebRTC library is in no crate.
//! - The adapter's `PendingMessage` holds a `Box<dyn FnOnce()>` that is always
//!   present. The C++ allows a null callback, which is never posted, so the
//!   behaviour is the same.
//! - `SecurityKeyAuthHandler::set_use_mojo_handler()` and the other statics are
//!   free functions. A Rust trait cannot have an associated function that is
//!   called without a type. The flag of `set_use_mojo_handler()` is a
//!   process-wide atomic, as in the C++.
//! - `SecurityKeyAuthHandler::Create()` is `create()`, which returns a `Box`.
//!   A testing callback that returns a null pointer in C++ cannot be
//!   expressed, since the callback returns a `Box`.

pub mod file_transfer;
pub mod linux;
pub mod protocol;
pub mod security_key;
pub mod signaling;
