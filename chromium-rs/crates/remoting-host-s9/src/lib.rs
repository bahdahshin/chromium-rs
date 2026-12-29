// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `remoting/host`, `remoting/base` and
//! `remoting/protocol` in slice 9: the client session control, the GDBus
//! connection wrapper of Linux, the portal helpers, the authenticator
//! interface, the Crashpad platform hooks and the protobuf HTTP request base.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `remoting/host/client_session_control.h`
//! - `remoting/host/linux/gdbus_connection_ref.h` and `.cc`
//! - `remoting/host/linux/portal_utils.h` and `.cc`
//! - `remoting/protocol/authenticator.h` and `.cc`
//! - `remoting/base/crash/crashpad_database_platform.h`
//! - `remoting/base/protobuf_http_request_base.h` and `.cc`
//! - `remoting/base/protobuf_http_request.h` and `.cc`
//!
//! ## Not ported
//!
//! - GLib and GIO. `gdbus_connection_ref` makes its calls through the traits
//!   `GDBusConnectionBackend` and `GBusProvider`, which the caller supplies. No
//!   `GDBusConnection`, `GVariant` memory or `GUnixFDList` exists here. The
//!   descriptors are a `GDBusFdList` of `OwnedFd`.
//! - `ScopedGObject`, `ui/base/glib/scoped_gobject.h`. The backend owns the
//!   connection, and `GDBusConnectionRef` holds it in an `Rc`.
//! - `ui::EventType`, from `ui/events/event.h`. `ClientSessionControl` takes it as
//!   an associated type.
//! - `CrashpadDatabaseManager`. Only its `Logger` interface is ported.
//! - The Linux and POSIX implementations of the Crashpad hooks, which are in
//!   other files. The header is a trait.
//! - The `DCHECK_IS_ON()` code of `ProtobufHttpRequestBase`: the check in its
//!   destructor that the request is deleted before its deadline, and the
//!   `request_deadline_` that it reads. The clock of the port is kept by the
//!   task queue, which does not expose it, so the check is not ported.
//! - `LOG` calls. They are left out.
//! - The `base::Location` of `Authenticator::RejectionDetails` is a
//!   `remoting_base_s1::loggable::Location`, which keeps the file and the line.
//!   It has no function name or program counter.
//!
//! ## Tests not ported
//!
//! No test is left out. `remoting/host/linux/gdbus_connection_ref_unittest.cc`
//! has seven TESTs, and all seven are ported in `src/linux/gdbus_connection_ref/tests.rs`:
//! `MethodCall`, `MethodCallError`, `GetProperty`, `SetProperty`,
//! `SignalSubscribe`, `DropSubscription` and `SubscribeAll`. The C++ tests run on
//! a real D-Bus session bus, with `dbus::TestService` in a background thread.
//! The port has no D-Bus library, so the tests run against an in-memory bus that
//! implements the backend trait. The bus has the same service as the C++ test:
//! the object, the interface, the methods, the property and the signal. The
//! `Ping` call of the bus stands in for the wait for a subscription to take
//! effect.
//!
//! ## Differences from the C++
//!
//! - Threads. The port is single-threaded. Each `GDBusConnectionRef` posts its
//!   reply callbacks to the `TaskQueue` that it was created with, which stands
//!   for the caller's sequence. C++ uses the current sequence at each call.
//! - Overloads. C++ overloads that differ by a callback type or by a flag
//!   become functions with other names. For example, `call_returning_fds` takes
//!   a `CallFdCallback`. The `MethodSpec`, `PropertySpec` and `SignalSpec`
//!   checks, which C++ does at compile time, are checked at run time. The call
//!   options are `CallOptions`.
//! - The reply of a `MethodSpec` call must also have the `OUT_TYPE` of the
//!   spec. A `Get` or `Set` reply must have the type of the D-Bus property
//!   calls. The C++ spec overloads convert the reply only to the `ReturnType` of
//!   the callback.
//! - A default-constructed `GDBusConnectionRef` is not initialized. A call on it
//!   posts an error with the message "The D-Bus connection is not initialized.".
//! - A signal whose object path is not valid is dropped.
//! - Raw bytes. The `HttpStatus` of a protobuf error holds text, so the response
//!   body is converted with `String::from_utf8_lossy` for it. The bytes are
//!   kept for parsing.
//! - Protobuf parsing uses `Message::decode`, which is the parser of
//!   `chromium_proto`. `ParseFromString` in C++ also checks what the parser
//!   reports, and the port relies on `decode` for the same result.
//! - `ProtobufHttpRequest` is used as an `Rc<RefCell<_>>`, since its callbacks
//!   refer to it through a `Weak`. The URL loader must call its completion
//!   callback after the call that starts it returns, and not inside it. The
//!   port does not hold a borrow while it calls.
//! - The retry deadline of a request is read from the clock of the backoff
//!   entry. The C++ reads it from `TimeTicks::Now()`.
//! - A retry policy without a backoff policy disables the retries.
//! - The dependencies `services-network-s7` and `services-network-s3` are not
//!   used. The URL loader is the trait `ProtobufUrlLoader`.

pub mod base;
pub mod client_session_control;
pub mod linux;
pub mod protocol;
