// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Cicerone D-Bus client in Chromium OS (ash).
//!
//! ## C++ files covered
//!
//! - `chromeos/ash/components/dbus/cicerone/cicerone_client.h`: the trait
//!   [`client::CiceroneClient`], the observer trait [`observer::CiceroneObserver`],
//!   and the constants and enums of the file.
//! - `chromeos/ash/components/dbus/cicerone/cicerone_client.cc`:
//!   [`client::CiceroneClientImpl`], with the 23 calls, the 15 signal handlers,
//!   the service-owner handler and the global instance in [`client`].
//!
//! The modules are: [`method`] (the calls and their timeouts), [`signals`] (the
//! connected state of the 15 signals), [`service`] (owner changes and signal
//! delivery to observers), [`observer`] (the observer trait), [`spec`] (the names
//! and signal messages the caller supplies), and [`client`].
//!
//! ## Not ported
//!
//! - The D-Bus names of the service, interface, methods and signals, and the
//!   protobuf messages of the requests, responses and signals. They come from
//!   `cros_system_api` and from generated code, which are not in this checkout.
//!   The caller supplies them through [`spec::CiceroneSpec`]. Requests and
//!   responses are generic parameters of each call.
//! - `FakeCiceroneClient`, which is in `fake_cicerone_client.cc`. The C++
//!   `CiceroneClient::InitializeFake` is ported as [`client::initialize_fake`],
//!   which takes whether a fake exists and the function that makes one.
//! - Logging (`LOG(ERROR)`, `DCHECK`, `NOTREACHED`). Callers decide how to
//!   report errors. `DCHECK` checks are `debug_assert!`s, and `NOTREACHED` is a
//!   no-op.
//! - The `CiceroneClient::Observer` base class of `base::CheckedObserver`. The
//!   observer list holds weak references, so a dropped observer is skipped.
//!
//! ## Tests not ported
//!
//! - The C++ file has no unit tests. The tests in this crate were derived from
//!   the C++ code. The D-Bus paths (`CallMethod`, `ConnectToSignal`, the reply
//!   and signal parsing in [`client`]) need a D-Bus transport, which this crate
//!   does not build, so they are not unit-tested here.
//!
//! ## Differences from the C++
//!
//! - Callbacks that the C++ client posts to the current task runner are posted
//!   to the bus's origin task runner. A call that cannot be encoded calls back
//!   with `None` on that runner. Before the client is initialized there is no
//!   bus, so such a callback is dropped and never runs.
//! - `CiceroneClientImpl::Init` takes `&mut self` through
//!   [`chromeos_dbus_s1::dbus_client::DBusClient::init`]. The state that the
//!   D-Bus callbacks use is shared through an `Rc`, and the callbacks hold it
//!   weakly.
//! - The proxy never fails to exist, since `Bus::get_object_proxy` always
//!   returns one, so the C++ check for a null proxy is not needed.
//! - Observers are `Rc<dyn CiceroneObserver<S>>`, and their methods take
//!   `&self`. The observer list calls them without holding a borrow, so an
//!   observer may add or remove observers while it is notified. The C++
//!   `base::ObserverList` has the same behaviour.
//! - The global instance is a thread-local `Rc<dyn Any>`. [`client::get`] and
//!   [`client::shutdown`] find it by type. The C++ destructor clears
//!   `g_instance`, and here [`client::shutdown`] does.
//! - `CiceroneClientImpl::FileSelected` and the other calls take their request
//!   as a generic message. The C++ overloads are not needed.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod client;
pub mod method;
pub mod observer;
pub mod service;
pub mod signals;
pub mod spec;

pub use client::{CiceroneClient, CiceroneClientImpl};
pub use method::{Method, DEFAULT_TIMEOUT, LONG_OPERATION_TIMEOUT};
pub use observer::CiceroneObserver;
pub use signals::{ConnectedSignals, SignalKind};
pub use spec::CiceroneSpec;
