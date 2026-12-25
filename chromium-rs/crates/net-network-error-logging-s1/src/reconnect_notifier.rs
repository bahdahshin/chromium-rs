// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/reconnect_notifier.h` and `.cc`: the notifier that tells
//! its observers about connections, sessions and network changes, and the
//! configuration of connection keep-alive.
//!
//! The C++ observers are held by raw pointer, and each observer removes itself
//! from the notifier when it is destroyed. Here the notifier holds `Weak`
//! references, so that a dropped observer is skipped and removed the next time
//! the list is used. The observer's own `GetWeakPtr()` is `Rc::downgrade`.
//!
//! The C++ observer methods are `virtual` and may change the observer. Here they
//! take `&self`, so an observer keeps its state in a `Cell` or a `RefCell`.
//!
//! The C++ `ConnectionChangeNotifier` owns a weak pointer to itself. It is made
//! with [`ConnectionChangeNotifier::new`], which returns an `Rc`.
//!
//! `quic::kPingTimeoutSecs` comes from QUICHE, which is not in this crate. Its
//! value is taken as [`QUIC_PING_TIMEOUT_SECS`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::time::TimeDelta;
use net_base_s2::request_priority::{RequestPriority, MAXIMUM_PRIORITY};
use net_ssl_s1::next_proto::NextProto;

/// `quic::kPingTimeoutSecs`. The value is QUICHE's default ping timeout, which
/// this crate does not have as source.
pub const QUIC_PING_TIMEOUT_SECS: i64 = 15;

/// `net::ConnectionEstablishmentInitiator`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectionEstablishmentInitiator {
    Preconnect,
    #[default]
    Request,
}

/// `net::NetworkChangeEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkChangeEvent {
    SoonToDisconnect,
    Disconnected,
    Connected,
    DefaultNetworkChanged,
}

/// `ConnectionChangeNotifier::EstablishedConnectionInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EstablishedConnectionInfo {
    pub connection_info: NextProto,
    pub connection_setup_time: TimeDelta,
    pub initiator: ConnectionEstablishmentInitiator,
}

impl Default for EstablishedConnectionInfo {
    fn default() -> Self {
        Self {
            connection_info: NextProto::ProtoUnknown,
            connection_setup_time: TimeDelta::default(),
            initiator: ConnectionEstablishmentInitiator::Request,
        }
    }
}

/// The notifier that an observer is attached to. It is set by
/// [`ConnectionChangeNotifier::add_observer`], and it may be set only once.
#[derive(Debug, Default)]
pub struct ObserverBase {
    notifier: RefCell<Option<Weak<ConnectionChangeNotifier>>>,
}

impl ObserverBase {
    /// `Observer::OnAttach`.
    ///
    /// # Panics
    ///
    /// If the observer is already attached. The C++ has a `CHECK`.
    pub(crate) fn on_attach(&self, notifier: Weak<ConnectionChangeNotifier>) {
        let mut slot = self.notifier.borrow_mut();
        assert!(slot.is_none(), "observer is already attached to a notifier");
        *slot = Some(notifier);
    }

    /// The notifier that the observer is attached to, if it is still alive.
    pub fn notifier(&self) -> Option<Rc<ConnectionChangeNotifier>> {
        self.notifier.borrow().as_ref().and_then(Weak::upgrade)
    }
}

/// `ConnectionChangeNotifier::Observer`. An implementor holds an `ObserverBase`
/// and returns it from [`ConnectionChangeObserver::observer_base`].
pub trait ConnectionChangeObserver {
    /// The base that holds the notifier.
    fn observer_base(&self) -> &ObserverBase;

    /// `OnConnectionEstablished`.
    fn on_connection_established(&self, info: &EstablishedConnectionInfo);

    /// `OnSessionClosed`.
    fn on_session_closed(&self, was_ever_used_to_create_streams: bool);

    /// `OnConnectionFailed`.
    fn on_connection_failed(&self);

    /// `OnNetworkEvent`.
    fn on_network_event(&self, event: NetworkChangeEvent);
}

/// `net::ConnectionChangeNotifier`. Use [`ConnectionChangeNotifier::new`].
pub struct ConnectionChangeNotifier {
    /// `observer_list_`.
    observer_list: ObserverList<dyn ConnectionChangeObserver>,
    /// `weak_factory_`: the notifier that observers are attached to.
    weak_self: Weak<ConnectionChangeNotifier>,
}

impl ConnectionChangeNotifier {
    /// The constructor. The notifier is shared, because observers keep a weak
    /// reference to it.
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            observer_list: ObserverList::default(),
            weak_self: weak_self.clone(),
        })
    }

    /// `OnConnectionEstablished`.
    pub fn on_connection_established(&self, info: &EstablishedConnectionInfo) {
        self.observer_list
            .notify(|observer| observer.on_connection_established(info));
    }

    /// `OnSessionClosed`.
    pub fn on_session_closed(&self, was_ever_used_to_create_streams: bool) {
        self.observer_list
            .notify(|observer| observer.on_session_closed(was_ever_used_to_create_streams));
    }

    /// `OnConnectionFailed`.
    pub fn on_connection_failed(&self) {
        self.observer_list
            .notify(|observer| observer.on_connection_failed());
    }

    /// `OnNetworkEvent`.
    pub fn on_network_event(&self, event: NetworkChangeEvent) {
        self.observer_list
            .notify(|observer| observer.on_network_event(event));
    }

    /// `AddObserver`. An observer that is already in the list is not added
    /// again. This happens when the HTTP/2 and HTTP/3 connections race and both
    /// are established.
    pub fn add_observer(&self, observer: &Rc<dyn ConnectionChangeObserver>) {
        // If the observer is already in the observer list, then we should not add it
        // again.
        if self.observer_list.has(observer) {
            return;
        }
        self.observer_list.add(observer);

        // Set the WeakPtr of `this` so that the observer can find the notifier.
        observer.observer_base().on_attach(self.weak_self.clone());
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn ConnectionChangeObserver>) {
        self.observer_list.remove(observer);
    }
}

/// `ConnectionChangeNotifier::Observer::GetWeakPtr`. Observers are shared as
/// `Rc`, so the weak pointer is a downgrade of that `Rc`. It stops upgrading
/// when the last strong reference to the observer is dropped, as the C++
/// `WeakPtr` does when the observer is destroyed.
pub fn get_weak_ptr(
    observer: &Rc<dyn ConnectionChangeObserver>,
) -> Weak<dyn ConnectionChangeObserver> {
    Rc::downgrade(observer)
}

/// `ConnectionKeepAliveConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConnectionKeepAliveConfig {
    pub idle_timeout: TimeDelta,
    pub ping_interval: TimeDelta,
    pub enable_connection_keep_alive: bool,
    pub preconnect_priority: RequestPriority,
    pub initial_rtt: TimeDelta,
    pub quic_connection_options: String,
}

impl Default for ConnectionKeepAliveConfig {
    fn default() -> Self {
        Self {
            idle_timeout: TimeDelta::default(),
            ping_interval: TimeDelta::default(),
            enable_connection_keep_alive: false,
            preconnect_priority: RequestPriority::Idle,
            initial_rtt: TimeDelta::default(),
            quic_connection_options: String::new(),
        }
    }
}

/// `TimeDelta::is_negative() || is_inf()`, negated.
fn is_valid_non_negative_finite_time_delta(delta: TimeDelta) -> bool {
    delta.in_micros() >= 0 && !delta.is_infinite()
}

impl ConnectionKeepAliveConfig {
    /// `IsValid`: whether the timeouts and the priority are in range, and whether
    /// the ping interval is shorter than the idle timeout.
    pub fn is_valid(&self) -> bool {
        if !is_valid_non_negative_finite_time_delta(self.idle_timeout)
            || !is_valid_non_negative_finite_time_delta(self.ping_interval)
            || !is_valid_non_negative_finite_time_delta(self.initial_rtt)
        {
            return false;
        }
        let priority = self.preconnect_priority as i32;
        if priority < RequestPriority::Idle as i32 || priority > MAXIMUM_PRIORITY as i32 {
            return false;
        }
        // `QuicPingManager` schedules keep-alive PINGs at >= 1s granularity.
        if self.ping_interval != TimeDelta::ZERO && self.ping_interval < TimeDelta::from_secs(1) {
            return false;
        }
        // `QuicConnection::SetNetworkTimeouts` subtracts 1s from the client's local
        // idle timeout and `QuicAlarmMultiplexer::FireAlarms` runs the idle alarm
        // before the ping alarm on equal deadlines; capping at `UINT32_MAX` seconds
        // keeps `QuicConfig` storage and `QuicTime` deadline arithmetic
        // overflow-safe.
        if self.idle_timeout == TimeDelta::ZERO {
            return self.ping_interval == TimeDelta::ZERO;
        }
        if self.idle_timeout < TimeDelta::from_secs(2)
            || self.idle_timeout > TimeDelta::from_secs(i64::from(u32::MAX))
        {
            return false;
        }
        let effective_ping_interval = if self.ping_interval == TimeDelta::ZERO {
            TimeDelta::from_secs(QUIC_PING_TIMEOUT_SECS)
        } else {
            self.ping_interval
        };
        effective_ping_interval < self.idle_timeout - TimeDelta::from_secs(1)
    }
}

/// `ConnectionManagementConfig`.
#[derive(Clone, Default)]
pub struct ConnectionManagementConfig {
    pub keep_alive_config: Option<ConnectionKeepAliveConfig>,
    /// `WeakPtr`. Null when the observer is not set.
    pub connection_change_observer: Option<Weak<dyn ConnectionChangeObserver>>,
}
