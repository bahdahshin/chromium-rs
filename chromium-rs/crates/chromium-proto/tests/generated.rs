// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Checks the wire format on real messages. The bytes follow from the format's
//! specification. `tools/idl/README.md` describes a larger comparison.

use chromium_proto::components::policy::proto::install_attributes::{
    SerializedInstallAttributes, SerializedInstallAttributes_Attribute as Attribute,
};
use chromium_proto::components::sync::protocol::session_specifics::{
    SessionHeader, SessionSpecifics, SessionSpecifics_ContentOneof, SessionTab,
    SessionTab_FaviconType,
};
use chromium_proto::wire::{Error, Message};

#[test]
fn writes_fields_in_order_and_reads_them_back() {
    let tab = SessionTab {
        tab_id: Some(-1),
        pinned: Some(true),
        extension_app_id: Some("a".into()),
        variation_id: vec![1, 300],
        ..Default::default()
    };
    let bytes = tab.encode();
    let mut expected = vec![0x08];
    expected.extend([0xff; 9]);
    expected.push(0x01);
    assert!(bytes.starts_with(&expected));
    assert_eq!(Ok(tab), SessionTab::decode(&bytes));
}

#[test]
fn getters_give_defaults() {
    let tab = SessionTab::default();
    // The .proto file sets this default.
    assert_eq!(-1, tab.tab_id());
    assert_eq!(0, tab.browser_type().0);
    assert_eq!("", tab.extension_app_id());
    assert!(!tab.has_pinned());
    let specifics = SessionSpecifics::default();
    assert_eq!(&SessionTab::default(), specifics.tab());
}

#[test]
fn the_last_member_of_a_oneof_wins() {
    let with = |content| SessionSpecifics {
        content: Some(content),
        ..Default::default()
    };
    let mut bytes = with(SessionSpecifics_ContentOneof::Header(
        SessionHeader::default(),
    ))
    .encode();
    let tab = SessionTab {
        tab_id: Some(5),
        ..Default::default()
    };
    bytes.extend(with(SessionSpecifics_ContentOneof::Tab(tab)).encode());
    let read = SessionSpecifics::decode(&bytes).unwrap();
    assert!(read.has_tab() && !read.has_header());
    assert_eq!(5, read.tab().tab_id());
}

#[test]
fn keeps_what_it_does_not_know() {
    // Field 1000 as a varint, then an unlisted number for the closed enum.
    let mut bytes = vec![0xc0, 0x3e, 0x07];
    bytes.extend(
        SessionTab {
            favicon_type: Some(SessionTab_FaviconType(99)),
            ..Default::default()
        }
        .encode(),
    );
    let tab = SessionTab::decode(&bytes).unwrap();
    assert_eq!(None, tab.favicon_type);
    assert_eq!(bytes, tab.unknown_fields);
    assert_eq!(bytes, tab.encode());
}

#[test]
fn rejects_bad_data() {
    assert_eq!(Err(Error::Malformed), SessionTab::decode(&[0x08]));
    assert_eq!(Err(Error::Malformed), SessionTab::decode(&[0x00, 0x01]));
    assert_eq!(Err(Error::Malformed), SessionTab::decode(&[0x0c]));
    let mut long = vec![0x08];
    long.extend([0xff; 11]);
    assert_eq!(Err(Error::Malformed), SessionTab::decode(&long));
}

#[test]
fn required_fields_are_checked_in_nested_messages() {
    let mut message = SerializedInstallAttributes::default();
    message.attributes.push(Attribute::default());
    let bytes = message.encode();
    assert_eq!(
        Err(Error::MissingRequired),
        SerializedInstallAttributes::decode(&bytes)
    );
    assert_eq!(
        Ok(message),
        SerializedInstallAttributes::decode_partial(&bytes)
    );
}
