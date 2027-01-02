// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `chrome/browser/policy/messaging_layer/proto/synced/crd_event.proto`
//! that `host_event_reporter_impl` uses. The generated message is not in
//! `chromium-proto`, so the messages are written here. Each optional field is
//! an `Option`, as the presence of a proto2 field is.

use chromium_proto::components::reporting::proto::synced::session_affiliated_user::SessionAffiliatedUser;

/// `ash::reporting::ConnectionType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectionType {
    #[default]
    CrdConnectionUnknown = 0,
    CrdConnectionDirect = 1,
    CrdConnectionRelay = 2,
    CrdConnectionStun = 3,
}

/// The `oneof event` of `CRDRecord`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrdEvent {
    /// `CRDHostStarted`.
    HostStarted,
    /// `CRDClientConnected`.
    ClientConnected {
        host_ip: Option<String>,
        client_ip: Option<String>,
        session_id: Option<String>,
        connection_type: Option<ConnectionType>,
    },
    /// `CRDClientDisconnected`.
    ClientDisconnected {
        host_ip: Option<String>,
        client_ip: Option<String>,
        session_id: Option<String>,
    },
    /// `CRDHostEnded`.
    HostEnded,
}

/// `ash::reporting::CRDRecord`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CrdRecord {
    /// Seconds since the epoch.
    pub event_timestamp_sec: Option<i64>,
    /// Omitted if not affiliated.
    pub host_user: Option<SessionAffiliatedUser>,
    pub event: Option<CrdEvent>,
    pub is_kiosk_session: Option<bool>,
}
