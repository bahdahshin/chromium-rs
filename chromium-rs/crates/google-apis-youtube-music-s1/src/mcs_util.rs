// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gcm/base/mcs_util.h` and its `.cc`.
//!
//! The C++ checks the type name of a protobuf and then casts it. Here the
//! message is downcast to its type with `Any`, which gives the same result for
//! the eight types that have a name in the table. `NOTREACHED()` is a panic.
//! The functions that build a message return it by value, where the C++ returns
//! `std::unique_ptr`.

use chromium_base::time::{Clock, Time, TimeDelta};

use crate::mcs_proto::{
    Close, DataMessageStanza, Extension, HeartbeatAck, HeartbeatPing, IqStanza, LoginRequest,
    LoginResponse, MessageLite, SelectiveAck, Setting, StreamErrorStanza, IQ_TYPE_SET,
    LOGIN_REQUEST_ANDROID_ID,
};

/// `MCSProtoTag`: the tag of each message type.
pub const HEARTBEAT_PING_TAG: u8 = 0;
pub const HEARTBEAT_ACK_TAG: u8 = 1;
pub const LOGIN_REQUEST_TAG: u8 = 2;
pub const LOGIN_RESPONSE_TAG: u8 = 3;
pub const CLOSE_TAG: u8 = 4;
pub const MESSAGE_STANZA_TAG: u8 = 5;
pub const PRESENCE_STANZA_TAG: u8 = 6;
pub const IQ_STANZA_TAG: u8 = 7;
pub const DATA_MESSAGE_STANZA_TAG: u8 = 8;
pub const BATCH_PRESENCE_STANZA_TAG: u8 = 9;
pub const STREAM_ERROR_STANZA_TAG: u8 = 10;
pub const HTTP_REQUEST_TAG: u8 = 11;
pub const HTTP_RESPONSE_TAG: u8 = 12;
pub const BIND_ACCOUNT_REQUEST_TAG: u8 = 13;
pub const BIND_ACCOUNT_RESPONSE_TAG: u8 = 14;
pub const TALK_METADATA_TAG: u8 = 15;
/// `kNumProtoTypes`.
pub const NUM_PROTO_TYPES: u8 = 16;

/// `MCSIqStanzaExtension`: the ids of the extensions of an IQ stanza.
pub const SELECTIVE_ACK: i32 = 12;
pub const STREAM_ACK: i32 = 13;

/// The full type names, indexed by tag.
fn proto_name(tag: u8) -> Option<&'static str> {
    Some(match tag {
        HEARTBEAT_PING_TAG => "mcs_proto.HeartbeatPing",
        HEARTBEAT_ACK_TAG => "mcs_proto.HeartbeatAck",
        LOGIN_REQUEST_TAG => "mcs_proto.LoginRequest",
        LOGIN_RESPONSE_TAG => "mcs_proto.LoginResponse",
        CLOSE_TAG => "mcs_proto.Close",
        MESSAGE_STANZA_TAG => "mcs_proto.MessageStanza",
        PRESENCE_STANZA_TAG => "mcs_proto.PresenceStanza",
        IQ_STANZA_TAG => "mcs_proto.IqStanza",
        DATA_MESSAGE_STANZA_TAG => "mcs_proto.DataMessageStanza",
        BATCH_PRESENCE_STANZA_TAG => "mcs_proto.BatchPresenceStanza",
        STREAM_ERROR_STANZA_TAG => "mcs_proto.StreamErrorStanza",
        HTTP_REQUEST_TAG => "mcs_proto.HttpRequest",
        HTTP_RESPONSE_TAG => "mcs_proto.HttpResponse",
        BIND_ACCOUNT_REQUEST_TAG => "mcs_proto.BindAccountRequest",
        BIND_ACCOUNT_RESPONSE_TAG => "mcs_proto.BindAccountResponse",
        TALK_METADATA_TAG => "mcs_proto.TalkMetadata",
        _ => return None,
    })
}

/// `kMaxTTLSeconds`: one day.
const MAX_TTL_SECONDS: i32 = 24 * 60 * 60;

/// `BuildLoginRequest`.
pub fn build_login_request(auth_id: u64, auth_token: u64, version_string: &str) -> LoginRequest {
    // The device id holds the auth id in lower-case hex.
    let auth_id_hex = format!("{auth_id:x}");
    let auth_id_str = auth_id.to_string();
    let auth_token_str = auth_token.to_string();
    LoginRequest {
        adaptive_heartbeat: false,
        auth_service: LOGIN_REQUEST_ANDROID_ID,
        auth_token: auth_token_str,
        id: format!("chrome-{version_string}"),
        domain: "mcs.android.com".to_owned(),
        device_id: format!("android-{auth_id_hex}"),
        network_type: 1,
        resource: auth_id_str.clone(),
        user: auth_id_str,
        use_rmq2: true,
        setting: vec![Setting {
            name: "new_vc".to_owned(),
            value: "1".to_owned(),
        }],
    }
}

/// `BuildStreamAck`.
pub fn build_stream_ack() -> IqStanza {
    IqStanza {
        r#type: IQ_TYPE_SET,
        id: String::new(),
        extension: Some(Extension {
            id: STREAM_ACK,
            data: Vec::new(),
        }),
        ..IqStanza::default()
    }
}

/// `BuildSelectiveAck`.
pub fn build_selective_ack(acked_ids: &[String]) -> IqStanza {
    let selective_ack = SelectiveAck {
        id: acked_ids.to_vec(),
    };
    IqStanza {
        r#type: IQ_TYPE_SET,
        id: String::new(),
        extension: Some(Extension {
            id: SELECTIVE_ACK,
            data: selective_ack.serialize_as_string(),
        }),
        ..IqStanza::default()
    }
}

/// `BuildProtobufFromTag`: an empty message of the type of `tag`. `None` for a
/// tag without a message of its own.
pub fn build_protobuf_from_tag(tag: u8) -> Option<Box<dyn MessageLite>> {
    let message: Box<dyn MessageLite> = match tag {
        HEARTBEAT_PING_TAG => Box::new(HeartbeatPing::default()),
        HEARTBEAT_ACK_TAG => Box::new(HeartbeatAck::default()),
        LOGIN_REQUEST_TAG => Box::new(LoginRequest::default()),
        LOGIN_RESPONSE_TAG => Box::new(LoginResponse::default()),
        CLOSE_TAG => Box::new(Close::default()),
        IQ_STANZA_TAG => Box::new(IqStanza::default()),
        DATA_MESSAGE_STANZA_TAG => Box::new(DataMessageStanza::default()),
        STREAM_ERROR_STANZA_TAG => Box::new(StreamErrorStanza::default()),
        _ => return None,
    };
    Some(message)
}

/// `GetMCSProtoTag`: the tag of the type of `message`, or -1 for a type that
/// has no tag in this table.
pub fn get_mcs_proto_tag(message: &dyn MessageLite) -> i32 {
    let type_name = message.type_name();
    for tag in [
        HEARTBEAT_PING_TAG,
        HEARTBEAT_ACK_TAG,
        LOGIN_REQUEST_TAG,
        LOGIN_RESPONSE_TAG,
        CLOSE_TAG,
        IQ_STANZA_TAG,
        DATA_MESSAGE_STANZA_TAG,
        STREAM_ERROR_STANZA_TAG,
    ] {
        if proto_name(tag) == Some(type_name) {
            return i32::from(tag);
        }
    }
    -1
}

/// `GetPersistentId`: the persistent id of an IQ stanza or a data message. The
/// other types have none, and give the empty string.
pub fn get_persistent_id(message: &dyn MessageLite) -> String {
    let any = message.as_any();
    if let Some(iq) = any.downcast_ref::<IqStanza>() {
        return iq.persistent_id.clone();
    }
    if let Some(data) = any.downcast_ref::<DataMessageStanza>() {
        return data.persistent_id.clone();
    }
    String::new()
}

/// `SetPersistentId`. Panics for a type without a persistent id (`NOTREACHED`).
///
/// # Panics
///
/// Panics if `message` is neither an IQ stanza nor a data message.
pub fn set_persistent_id(persistent_id: &str, message: &mut dyn MessageLite) {
    let any = message.as_any_mut();
    if let Some(iq) = any.downcast_mut::<IqStanza>() {
        persistent_id.clone_into(&mut iq.persistent_id);
        return;
    }
    if let Some(data) = any.downcast_mut::<DataMessageStanza>() {
        persistent_id.clone_into(&mut data.persistent_id);
        return;
    }
    panic!("SetPersistentId: the message has no persistent id");
}

/// `GetLastStreamIdReceived`. Returns 0 for a type that has none.
pub fn get_last_stream_id_received(message: &dyn MessageLite) -> u32 {
    let any = message.as_any();
    let value = if let Some(m) = any.downcast_ref::<IqStanza>() {
        m.last_stream_id_received
    } else if let Some(m) = any.downcast_ref::<DataMessageStanza>() {
        m.last_stream_id_received
    } else if let Some(m) = any.downcast_ref::<HeartbeatPing>() {
        m.last_stream_id_received
    } else if let Some(m) = any.downcast_ref::<HeartbeatAck>() {
        m.last_stream_id_received
    } else if let Some(m) = any.downcast_ref::<LoginResponse>() {
        m.last_stream_id_received
    } else {
        return 0;
    };
    // The proto field is int32; the C++ returns it as uint32_t.
    value as u32
}

/// `SetLastStreamIdReceived`. Panics for a type that has none (`NOTREACHED`).
///
/// # Panics
///
/// Panics if `message` has no last stream id.
pub fn set_last_stream_id_received(val: u32, message: &mut dyn MessageLite) {
    // The proto field is int32; the C++ stores the uint32_t as it is.
    let value = val as i32;
    let any = message.as_any_mut();
    if let Some(m) = any.downcast_mut::<IqStanza>() {
        m.last_stream_id_received = value;
    } else if let Some(m) = any.downcast_mut::<HeartbeatPing>() {
        m.last_stream_id_received = value;
    } else if let Some(m) = any.downcast_mut::<HeartbeatAck>() {
        m.last_stream_id_received = value;
    } else if let Some(m) = any.downcast_mut::<DataMessageStanza>() {
        m.last_stream_id_received = value;
    } else if let Some(m) = any.downcast_mut::<LoginResponse>() {
        m.last_stream_id_received = value;
    } else {
        panic!("SetLastStreamIdReceived: the message has no last stream id");
    }
}

/// `HasTTLExpired`: true when the data message has a time to live, and the
/// clock is past the time it was sent plus that time to live.
pub fn has_ttl_expired(message: &dyn MessageLite, clock: &dyn Clock) -> bool {
    let Some(data) = message.as_any().downcast_ref::<DataMessageStanza>() else {
        return false;
    };
    // The C++ computes with uint64_t, and a negative ttl becomes a large value.
    let ttl = get_ttl(message) as u64;
    let sent = data.sent as u64;
    debug_assert!(sent != 0);
    if ttl == 0 {
        return false;
    }
    let expiry_micros = sent.wrapping_add(ttl).wrapping_mul(1_000_000) as i64;
    clock.now() > Time::from_origin(TimeDelta::from_micros(expiry_micros))
}

/// `GetTTL`: the time to live of a data message in seconds. A data message
/// without one has the maximum of a day. Other types give 0.
pub fn get_ttl(message: &dyn MessageLite) -> i32 {
    let Some(data) = message.as_any().downcast_ref::<DataMessageStanza>() else {
        return 0;
    };
    match data.ttl {
        None => MAX_TTL_SECONDS,
        Some(ttl) => {
            debug_assert!(ttl <= MAX_TTL_SECONDS);
            ttl
        }
    }
}

/// `IsImmediateAckRequested`: true for a data message that has the immediate
/// ack flag set.
pub fn is_immediate_ack_requested(message: &dyn MessageLite) -> bool {
    message
        .as_any()
        .downcast_ref::<DataMessageStanza>()
        .is_some_and(|data| data.immediate_ack == Some(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUTH_ID: u64 = 4_421_448_356_646_222_460;
    const AUTH_TOKEN: u64 = 12345;

    #[test]
    fn build_login_request_sets_fields() {
        let login_request = build_login_request(AUTH_ID, AUTH_TOKEN, "1.0");
        assert_eq!("chrome-1.0", login_request.id);
        assert_eq!(AUTH_TOKEN.to_string(), login_request.auth_token);
        assert_eq!(AUTH_ID.to_string(), login_request.user);
        assert_eq!("android-3d5c23dac2a1fa7c", login_request.device_id);
        assert_eq!("new_vc", login_request.setting[0].name);
        assert_eq!("1", login_request.setting[0].value);
    }

    #[test]
    fn protobuf_to_tag() {
        for i in 0..NUM_PROTO_TYPES {
            let Some(protobuf) = build_protobuf_from_tag(i) else {
                // Not all tags have protobuf definitions.
                continue;
            };
            assert_eq!(
                i32::from(i),
                get_mcs_proto_tag(protobuf.as_ref()),
                "Type {i}"
            );
        }
    }

    #[test]
    fn persistent_ids() {
        for tag in [IQ_STANZA_TAG, DATA_MESSAGE_STANZA_TAG] {
            let mut protobuf = build_protobuf_from_tag(tag).expect("tag has a message");
            set_persistent_id(&tag.to_string(), protobuf.as_mut());
            let get_val: i32 = get_persistent_id(protobuf.as_ref())
                .parse()
                .expect("persistent id is a number");
            assert_eq!(i32::from(tag), get_val);
        }
    }

    #[test]
    fn stream_ids() {
        for tag in [
            IQ_STANZA_TAG,
            DATA_MESSAGE_STANZA_TAG,
            HEARTBEAT_PING_TAG,
            HEARTBEAT_ACK_TAG,
            LOGIN_RESPONSE_TAG,
        ] {
            let mut protobuf = build_protobuf_from_tag(tag).expect("tag has a message");
            set_last_stream_id_received(u32::from(tag), protobuf.as_mut());
            assert_eq!(
                u32::from(tag),
                get_last_stream_id_received(protobuf.as_ref())
            );
        }
    }

    #[test]
    fn selective_ack_carries_the_ids() {
        let ids = vec!["a".to_owned(), "bc".to_owned()];
        let ack = build_selective_ack(&ids);
        let extension = ack.extension.expect("selective ack has an extension");
        assert_eq!(SELECTIVE_ACK, extension.id);
        assert_eq!(b"\x0a\x01a\x0a\x02bc".to_vec(), extension.data);
    }
}
