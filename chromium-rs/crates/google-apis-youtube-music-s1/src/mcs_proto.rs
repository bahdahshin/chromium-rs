// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-ins for the messages of `google_apis/gcm/protocol/mcs.proto` that
//! `mcs_util` reads and sets, and the base trait `MessageLite` of the protobuf
//! library.
//!
//! chromium-proto does not have `mcs.proto` yet. These types hold the fields
//! that this slice uses, with the field numbers and default values of the
//! proto file. Fields of the proto that the slice never reads or sets are not
//! stored here. Presence is kept only where the C++ checks it (`has_ttl`,
//! `has_immediate_ack`, and the optional `extension`). When chromium-proto
//! has the generated types, these are replaced by them.

use std::any::Any;

/// `google::protobuf::MessageLite`: a message with a full type name.
pub trait MessageLite: Any {
    /// `GetTypeName()`, the full name such as `mcs_proto.HeartbeatPing`.
    fn type_name(&self) -> &'static str;
    /// Gives the message as `Any`, so that its type can be checked.
    fn as_any(&self) -> &dyn Any;
    /// Gives the message as mutable `Any`.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

macro_rules! message_lite {
    ($name:ident, $type_name:literal) => {
        impl MessageLite for $name {
            fn type_name(&self) -> &'static str {
                $type_name
            }

            fn as_any(&self) -> &dyn Any {
                self
            }

            fn as_any_mut(&mut self) -> &mut dyn Any {
                self
            }
        }
    };
}

/// `mcs_proto.Setting`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setting {
    pub name: String,
    pub value: String,
}

/// `mcs_proto.Extension`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extension {
    pub id: i32,
    pub data: Vec<u8>,
}

/// `mcs_proto.HeartbeatPing`, tag 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeartbeatPing {
    pub last_stream_id_received: i32,
}
message_lite!(HeartbeatPing, "mcs_proto.HeartbeatPing");

/// `mcs_proto.HeartbeatAck`, tag 1.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeartbeatAck {
    pub last_stream_id_received: i32,
}
message_lite!(HeartbeatAck, "mcs_proto.HeartbeatAck");

/// `mcs_proto.LoginRequest`, tag 2. `auth_service` is the value of the enum
/// `AuthService`: `ANDROID_ID` is 2.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoginRequest {
    pub id: String,
    pub domain: String,
    pub user: String,
    pub resource: String,
    pub auth_token: String,
    pub device_id: String,
    pub setting: Vec<Setting>,
    pub adaptive_heartbeat: bool,
    pub auth_service: i32,
    pub network_type: i32,
    pub use_rmq2: bool,
}
message_lite!(LoginRequest, "mcs_proto.LoginRequest");

/// The value `LoginRequest::ANDROID_ID` of the enum `AuthService`.
pub const LOGIN_REQUEST_ANDROID_ID: i32 = 2;

/// `mcs_proto.LoginResponse`, tag 3.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoginResponse {
    pub last_stream_id_received: i32,
}
message_lite!(LoginResponse, "mcs_proto.LoginResponse");

/// `mcs_proto.StreamErrorStanza`, tag 10.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StreamErrorStanza {
    pub r#type: String,
    pub text: String,
}
message_lite!(StreamErrorStanza, "mcs_proto.StreamErrorStanza");

/// `mcs_proto.Close`, tag 4.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Close {}
message_lite!(Close, "mcs_proto.Close");

/// The value `IqStanza::SET` of the enum `IqType`.
pub const IQ_TYPE_SET: i32 = 1;

/// `mcs_proto.IqStanza`, tag 7. `r#type` is a value of the enum `IqType`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IqStanza {
    pub r#type: i32,
    pub id: String,
    pub extension: Option<Extension>,
    pub persistent_id: String,
    pub last_stream_id_received: i32,
}
message_lite!(IqStanza, "mcs_proto.IqStanza");

/// `mcs_proto.DataMessageStanza`, tag 8.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataMessageStanza {
    pub persistent_id: String,
    pub last_stream_id_received: i32,
    pub ttl: Option<i32>,
    pub sent: i64,
    pub immediate_ack: Option<bool>,
}
message_lite!(DataMessageStanza, "mcs_proto.DataMessageStanza");

/// `mcs_proto.SelectiveAck`: the ids of the messages that were received.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectiveAck {
    pub id: Vec<String>,
}

impl SelectiveAck {
    /// `SerializeAsString()`: the wire format of `repeated string id = 1`. Each
    /// id is a length-delimited field with tag `0x0a`.
    pub fn serialize_as_string(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for id in &self.id {
            out.push(0x0a);
            write_varint(id.len() as u64, &mut out);
            out.extend_from_slice(id.as_bytes());
        }
        out
    }
}

/// A protobuf varint.
fn write_varint(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}
