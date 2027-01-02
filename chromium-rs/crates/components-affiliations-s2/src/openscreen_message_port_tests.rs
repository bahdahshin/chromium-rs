// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `openscreen_message_port`, with the inputs and expected values of
//! `openscreen_message_port_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::value::{JsonOptions, Value};

use crate::openscreen_message_port::{
    CastMessage, CastMessageChannel, MessagePort, MessagePortClient, OpenscreenMessagePort,
};

const SOURCE_ID: &str = "sender-123";
const DESTINATION_ID: &str = "receiver-456";
const NAMESPACE: &str = "namespace";

/// The outbound channel of the tests: it records each message it receives.
#[derive(Clone, Default)]
struct RecordingChannel {
    messages: Rc<RefCell<Vec<CastMessage>>>,
}

impl CastMessageChannel for RecordingChannel {
    fn on_message(&self, message: CastMessage) {
        self.messages.borrow_mut().push(message);
    }
}

/// The client of the tests: it records each call, and it must have the source
/// id of the port.
#[derive(Default)]
struct RecordingClient {
    calls: RefCell<Vec<(String, String, String)>>,
}

impl MessagePortClient for RecordingClient {
    fn source_id(&self) -> &str {
        SOURCE_ID
    }

    fn on_message(&self, source_id: &str, message_namespace: &str, message: &str) {
        self.calls.borrow_mut().push((
            source_id.to_string(),
            message_namespace.to_string(),
            message.to_string(),
        ));
    }
}

struct Fixture {
    outbound: RecordingChannel,
    port: OpenscreenMessagePort,
    client: Rc<RecordingClient>,
}

fn setup() -> Fixture {
    let outbound = RecordingChannel::default();
    let port = OpenscreenMessagePort::new(SOURCE_ID, DESTINATION_ID, Box::new(outbound.clone()));
    let client = Rc::new(RecordingClient::default());
    let client_dyn: Rc<dyn MessagePortClient> = client.clone();
    port.set_client(&client_dyn);
    Fixture {
        outbound,
        port,
        client,
    }
}

#[test]
fn can_send_message() {
    let fixture = setup();
    let message = r#"{"type": "OFFER"}"#;
    fixture
        .port
        .post_message(DESTINATION_ID, NAMESPACE, message);

    let messages = fixture.outbound.messages.borrow();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].message_namespace, NAMESPACE);
    let value = Value::from_json_with(
        &messages[0].json_format_data,
        JsonOptions::CHROMIUM_EXTENSIONS,
    )
    .expect("valid JSON");
    let message_type = value
        .as_dict()
        .and_then(|dict| dict.get("type"))
        .expect("a type");
    assert_eq!(message_type, &Value::String("OFFER".to_string()));
}

#[test]
fn can_receive_message() {
    let fixture = setup();
    let message = r#"{"type": "ANSWER"}"#;
    fixture.port.on_message(CastMessage {
        message_namespace: NAMESPACE.to_string(),
        json_format_data: message.to_string(),
    });

    assert_eq!(
        *fixture.client.calls.borrow(),
        vec![(
            DESTINATION_ID.to_string(),
            NAMESPACE.to_string(),
            message.to_string()
        )]
    );
}

#[test]
fn inbound_message_without_client_is_dropped() {
    let fixture = setup();
    fixture.port.reset_client();
    fixture.port.on_message(CastMessage {
        message_namespace: NAMESPACE.to_string(),
        json_format_data: r#"{"type": "ANSWER"}"#.to_string(),
    });
    assert!(fixture.client.calls.borrow().is_empty());
}
