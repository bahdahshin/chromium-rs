// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Cicerone D-Bus client in Chromium OS (ash).
//!
//! Covers these C++ files:
//! - chromeos/ash/components/dbus/cicerone/cicerone_client.h
//! - chromeos/ash/components/dbus/cicerone/cicerone_client.cc
//!
//! Only the parts of the client that have logic of their own are ported:
//! - `method`: the 23 calls and the reply timeout for each (the default is one
//!   minute, and three minutes for creating, starting and stopping a
//!   container).
//! - `signals`: the connected state of the 15 signals.
//! - `service`: the service-owner change fan-out to observers, and decoding
//!   of a reply that may be missing.
//!
//! ## Not ported
//! - The D-Bus wiring in `CiceroneClientImpl`: `Init`, every `CallMethod` and
//!   `ConnectToSignal` call, and `WaitForServiceToBeAvailable`. These depend on
//!   the D-Bus proxy, which is outside this slice. The transport adapter does
//!   them, and calls the functions here with the results.
//! - The method and signal names (`vm_tools::cicerone::k...` constants) and
//!   the request and response protobufs. They come from generated code and
//!   from cros_system_api, which are not in this slice. The adapter maps
//!   `Method` and `SignalKind` to those names and types.
//! - The 23 per-method wrappers in the C++ `.cc`. Each one only builds a
//!   method call, encodes the request, forwards it and parses the reply. Their
//!   logic is in the adapter's encoding and in `method` and `service`. The
//!   wrappers themselves are not ported. The one exception is `FileSelected`,
//!   which sends a request and ignores the reply.
//! - The per-signal `OnXxxSignal` handlers. Each one parses the signal bytes
//!   into its protobuf and fans it out to observers. Only the parse-or-drop
//!   rule is the adapter's job. Observer callbacks for signal payloads are not
//!   ported, since their types are generated.
//! - The `Observer` interface for signal payloads, and the observer list
//!   itself (`base::ObserverList`). The caller owns the observers.
//! - The global instance: `Initialize`, `InitializeFake`, `Shutdown` and `Get`.
//!   The fake client is outside this slice.
//! - Logging (`LOG(ERROR)`, `DCHECK`, `NOTREACHED`). Callers decide how to
//!   report errors.
//!
//! ## Tests not ported
//! - The C++ file has no unit tests, so the tests here were derived from the
//!   C++ code (see the `#[cfg(test)]` modules).
//!
//! ## Differences from the C++
//! - The callbacks that the C++ client posts to the task runner are not part
//!   of this crate. A missing reply is `None`, and this crate passes it
//!   through unchanged.
//! - An encode failure in the C++ wrappers posts a `nullopt` callback and
//!   does not send the call. The adapter does the same.
//! - Observers are passed as a slice of `&mut dyn ServiceObserver` per event,
//!   not held in a list.

pub mod method;
pub mod service;
pub mod signals;

pub use method::{Method, DEFAULT_TIMEOUT, LONG_OPERATION_TIMEOUT};
pub use service::{decode_reply, name_owner_changed, ServiceObserver};
pub use signals::{ConnectedSignals, SignalKind};
