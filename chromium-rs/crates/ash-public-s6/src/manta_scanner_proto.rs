// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `components/manta/proto/scanner.proto` that the scanner
//! feedback uses. The generated crate for the manta protos is not in this
//! tree, so these are written from the `.proto` file. Every `string` field is
//! a proto3 string, which is UTF-8, so it is a `String`.

/// `manta::proto::NewEventAction`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewEventAction {
    pub title: String,
    pub description: String,
    pub dates: String,
    pub location: String,
}

/// `manta::proto::NewContactAction`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewContactAction {
    pub given_name: String,
    pub family_name: String,
    /// Deprecated in the `.proto` file, but still read.
    pub email: String,
    /// Deprecated in the `.proto` file, but still read.
    pub phone: String,
    pub email_addresses: Vec<EmailAddress>,
    pub phone_numbers: Vec<PhoneNumber>,
}

/// `manta::proto::NewContactAction::EmailAddress`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmailAddress {
    pub value: String,
    pub r#type: String,
}

/// `manta::proto::NewContactAction::PhoneNumber`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhoneNumber {
    pub value: String,
    pub r#type: String,
}

/// `manta::proto::NewGoogleDocAction`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewGoogleDocAction {
    pub title: String,
    pub html_contents: String,
}

/// `manta::proto::NewGoogleSheetAction`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewGoogleSheetAction {
    pub title: String,
    pub csv_contents: String,
}

/// `manta::proto::CopyToClipboardAction`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CopyToClipboardAction {
    pub plain_text: String,
    pub html_text: String,
}

/// `manta::proto::ScannerAction`: the `oneof action`. `NotSet` is
/// `ACTION_NOT_SET`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ScannerAction {
    #[default]
    NotSet,
    NewEvent(NewEventAction),
    NewContact(NewContactAction),
    NewGoogleDoc(NewGoogleDocAction),
    NewGoogleSheet(NewGoogleSheetAction),
    CopyToClipboard(CopyToClipboardAction),
}
