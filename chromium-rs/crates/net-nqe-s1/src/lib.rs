// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/nqe` (the network quality estimator)
//! and of `net/socket/client_socket_handle`.
//!
//! C++ files covered:
//!
//! - `net/nqe/effective_connection_type.h` and `.cc` as [`effective_connection_type`]
//! - `net/nqe/network_quality.h` and `.cc` as [`network_quality`]
//! - `net/nqe/cached_network_quality.h` and `.cc` as [`cached_network_quality`]
//! - `net/nqe/effective_connection_type_observer.h` as
//!   [`effective_connection_type_observer`]
//! - `net/nqe/event_creator.h` and `.cc` as [`event_creator`]
//! - `net/nqe/network_quality_observation_source.h` as
//!   [`network_quality_observation_source`]
//! - `net/nqe/peer_to_peer_connections_count_observer.h` as
//!   [`peer_to_peer_connections_count_observer`]
//! - `net/nqe/rtt_throughput_estimates_observer.h` as
//!   [`rtt_throughput_estimates_observer`]
//! - `net/nqe/throughput_analyzer.h` as [`throughput_analyzer`] (declarations
//!   only)
//! - `net/nqe/network_id.h` and `.cc` as [`network_id`]
//! - `net/nqe/network_quality_estimator_params.h` as
//!   [`network_quality_estimator_params`] (inline members only)
//! - `net/nqe/network_quality_estimator_util.h` and `.cc` as
//!   [`network_quality_estimator_util`]
//! - `net/nqe/network_quality_observation.h` and `.cc` as
//!   [`network_quality_observation`]
//! - `net/nqe/network_quality_store.h` as [`network_quality_store`] (types only)
//! - `net/nqe/observation_buffer.h` as [`observation_buffer`] (inline members
//!   only)
//! - `net/nqe/socket_watcher_factory.h` and `.cc` as [`socket_watcher_factory`]
//! - `net/socket/client_socket_handle.h` and `.cc` as [`client_socket_handle`]
//!   (state and accessors only)
//!
//! ## Not ported
//!
//! - `net/nqe/network_quality_estimator_params.h`: the values of the extern
//!   strings `kForceEffectiveConnectionType` and
//!   `kEffectiveConnectionTypeSlow2GOnCellular` are defined in
//!   `network_quality_estimator_params.cc`, which no crate has. The inline
//!   members of the class are ported, but the class constructor and the other
//!   methods are not.
//! - `net/nqe/network_quality_estimator_params.cc`, `net/nqe/observation_buffer.cc`,
//!   `net/nqe/network_quality_store.cc`, `net/nqe/throughput_analyzer.cc` and
//!   `net/nqe/socket_watcher.h` and `.cc`: no crate has these files. The
//!   methods of their classes are not ported, and the types they use are
//!   declared in this crate.
//! - `net/nqe/socket_watcher_factory.cc`: `CreateSocketPerformanceWatcher` makes
//!   a `SocketWatcher`, which no crate has.
//! - `net/nqe/network_quality_estimator_util.cc`: `IsRequestForPrivateHost`
//!   reads a `URLRequest`, which is not ported. The caller implements
//!   [`network_quality_estimator_util::RequestForPrivateHostCheck`] instead.
//! - `net/socket/client_socket_handle.h` and `.cc`: the functions that use the
//!   socket pool (`ClientSocketPool` and its `GroupId`, its request, release and
//!   stall calls) and `ConnectJob`'s error accessors. These are `Init`,
//!   `SetPriority`, `Reset`, `ResetAndCloseSocket`, `GetLoadState`,
//!   `IsPoolStalled`, the higher layered pool functions, `CloseIdleSocketsInGroup`,
//!   `SetAdditionalErrorState`, `OnIOComplete`, `HandleInitCompletion`,
//!   `ResetInternal`, the destructor, `group_id` and `GetWeakPtr`.
//!
//! ## Tests not ported
//!
//! - `net/nqe/network_quality_estimator_params_unittest.cc`: tests the
//!   constructor of the params class, which is not ported.
//! - `net/nqe/network_quality_estimator_util_unittest.cc`: needs the mock caching
//!   host resolver, the rule based resolver procedure, the context host resolver
//!   and feature flags. It is not ported.
//! - `net/nqe/network_quality_store_unittest.cc`,
//!   `net/nqe/observation_buffer_unittest.cc` and
//!   `net/nqe/throughput_analyzer_unittest.cc`: test methods that are not ported.
//!
//! The tests of `net/nqe/effective_connection_type_unittest.cc`,
//! `net/nqe/event_creator_unittest.cc` and `net/nqe/network_id_unittest.cc` are
//! ported in the modules [`effective_connection_type`], [`event_creator`] and
//! [`network_id`].
//!
//! ## Differences from the C++
//!
//! - `EFFECTIVE_CONNECTION_TYPE_LAST` is a `usize` constant, not an enum
//!   value. Every `EffectiveConnectionType` has a variant, so the C++
//!   `NOTREACHED()` case for `LAST` cannot be reached.
//! - `NetworkQualityObservationSource` has no `MAX` variant. The constant
//!   [`network_quality_observation_source::NETWORK_QUALITY_OBSERVATION_SOURCE_MAX`]
//!   gives the count.
//! - Getters return `TimeDelta` by value, since it is `Copy`. Getters that return
//!   the C++ `const&` of a `NetworkQuality` return a reference.
//! - `NetworkID::id` is a `Vec<u8>`, because a C++ `std::string` may hold any
//!   bytes. A C++ `ConnectionType` value that is not a known connection type is
//!   read as `ConnectionType::Unknown`, because the Rust enum cannot hold it.
//! - `NetworkID::from_string` does not apply the DCHECK on the signal strength
//!   to values read from outside, because a DCHECK there could abort.
//! - The net log test in [`event_creator`] uses a new `NetLog` instead of the
//!   global one.
//! - Observers take `&self`, so they can be held as `Rc` values in an observer
//!   list. An implementer keeps its state in cells.
//! - `CachedNetworkQuality::from_effective_connection_type` and
//!   `EventCreator` read the current time from a monotonic clock in this crate,
//!   as `base::TimeTicks::Now()` does.
//! - The sequence checker and the `DCHECK_CALLED_ON_VALID_SEQUENCE` checks are
//!   not ported.

pub mod cached_network_quality;
pub mod client_socket_handle;
pub mod effective_connection_type;
pub mod effective_connection_type_observer;
pub mod event_creator;
pub mod network_id;
pub mod network_quality;
pub mod network_quality_estimator_params;
pub mod network_quality_estimator_util;
pub mod network_quality_observation;
pub mod network_quality_observation_source;
pub mod network_quality_store;
pub mod observation_buffer;
pub mod peer_to_peer_connections_count_observer;
pub mod rtt_throughput_estimates_observer;
pub mod socket_watcher_factory;
pub mod throughput_analyzer;

use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};

/// The current time, as `base::TimeTicks::Now()`. The clock is monotonic, and
/// it is never null.
pub(crate) fn time_ticks_now() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros.saturating_add(1)))
}
