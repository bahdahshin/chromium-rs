// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `critical_action_types_unittest.cc` and the helper of
//! `critical_action_test_utils.cc`.

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};

use crate::critical_action_types::*;

/// The text that the fake returns for each message. Only the contact info label
/// text is checked against a literal by the C++ tests; the other texts are
/// placeholders, because the resource bundle is not in the tree.
fn english(id: MessageId) -> &'static str {
    match id {
        MessageId::FormFillTypeAddress => "Address",
        MessageId::FormFillTypeName => "Name",
        MessageId::FormFillTypeEmail => "Email",
        MessageId::FormFillTypePhone => "Phone number",
        MessageId::FormFilled => "Form filled",
        MessageId::ContactInfoFilledWithTypes => "Contact info filled: $1",
        MessageId::PasswordFilled => "Password filled",
        MessageId::FederatedLogin => "Signed in with federated login",
        MessageId::CredentialsOtp => "One-time code filled",
        MessageId::CardDetailsFilled => "Card details filled",
        MessageId::Download => "Download",
        MessageId::SettingChange => "Setting changed",
        MessageId::WebMcpToolWithName => "WebMCP tool: $1",
        MessageId::WebMcpTool => "WebMCP tool",
        MessageId::PasswordTooltip => "Password tooltip",
        MessageId::FederatedLoginTooltip => "Federated login tooltip",
        MessageId::CredentialsOtpTooltip => "One-time code tooltip",
        MessageId::FormTooltip => "Form tooltip",
        MessageId::PaymentsTooltip => "Payments tooltip",
        MessageId::DownloadTooltip => "Download tooltip",
        MessageId::SettingTooltip => "Setting tooltip",
        MessageId::WebMcpToolTooltip => "WebMCP tool tooltip",
    }
}

struct FakeStrings;

impl CriticalActionStrings for FakeStrings {
    fn get_string_utf8(&self, id: MessageId) -> String {
        english(id).to_owned()
    }

    fn get_string_utf16(&self, id: MessageId) -> Vec<u16> {
        english(id).encode_utf16().collect()
    }

    fn get_string_f_utf8(&self, id: MessageId, replacement: &[u16]) -> String {
        english(id).replace("$1", &String::from_utf16_lossy(replacement))
    }

    fn format_narrow_list(&self, items: &[Vec<u16>]) -> Vec<u16> {
        let separator: Vec<u16> = ", ".encode_utf16().collect();
        let mut joined = Vec::new();
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                joined.extend_from_slice(&separator);
            }
            joined.extend_from_slice(item);
        }
        joined
    }
}

/// `MakeJsonObjectOfSize`: a JSON object of exactly `total_size` bytes.
fn make_json_object_of_size(total_size: usize) -> String {
    const PREFIX: &str = r#"{"k":""#;
    const SUFFIX: &str = r#""}"#;
    assert!(total_size >= PREFIX.len() + SUFFIX.len());
    let mut result = String::with_capacity(total_size);
    result.push_str(PREFIX);
    result.push_str(&"a".repeat(total_size - PREFIX.len() - SUFFIX.len()));
    result.push_str(SUFFIX);
    result
}

fn entry_with_type(action_type: ActionType) -> CriticalActionEntry {
    CriticalActionEntry {
        action_type,
        ..CriticalActionEntry::default()
    }
}

fn entry_with_metadata(action_type: ActionType, metadata: &str) -> CriticalActionEntry {
    CriticalActionEntry {
        action_type,
        metadata: metadata.to_owned(),
        ..CriticalActionEntry::default()
    }
}

fn types(values: &[FormFillType]) -> FormFillTypes {
    values.iter().copied().collect()
}

#[test]
fn labels_and_tooltips_for_action_types() {
    let strings = FakeStrings;

    let credential_action = entry_with_type(ActionType::CredentialAccess);
    assert_eq!(
        credential_action.get_label(&strings),
        strings.get_string_utf8(MessageId::PasswordFilled)
    );
    assert_eq!(
        credential_action.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::PasswordTooltip)
    );

    let form_action = entry_with_type(ActionType::FormFill);
    assert_eq!(
        form_action.get_label(&strings),
        strings.get_string_utf8(MessageId::FormFilled)
    );
    assert_eq!(
        form_action.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::FormTooltip)
    );

    let contact_info_action = entry_with_type(ActionType::FormFillContactInfo);
    assert_eq!(
        contact_info_action.get_label(&strings),
        strings.get_string_utf8(MessageId::FormFilled)
    );
    assert_eq!(
        contact_info_action.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::FormTooltip)
    );

    let payments_action = entry_with_type(ActionType::FormFillPayments);
    assert_eq!(
        payments_action.get_label(&strings),
        strings.get_string_utf8(MessageId::CardDetailsFilled)
    );
    assert_eq!(
        payments_action.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::PaymentsTooltip)
    );

    let download_action = entry_with_type(ActionType::Download);
    assert_eq!(
        download_action.get_label(&strings),
        strings.get_string_utf8(MessageId::Download)
    );
    assert_eq!(
        download_action.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::DownloadTooltip)
    );

    let setting_action = entry_with_type(ActionType::SettingChange);
    assert_eq!(
        setting_action.get_label(&strings),
        strings.get_string_utf8(MessageId::SettingChange)
    );
    assert_eq!(
        setting_action.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::SettingTooltip)
    );

    let gpm_action = entry_with_type(ActionType::GooglePasswordManager);
    assert_eq!(
        gpm_action.get_label(&strings),
        strings.get_string_utf8(MessageId::PasswordFilled)
    );
    assert_eq!(
        gpm_action.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::PasswordTooltip)
    );

    let federated_action = entry_with_type(ActionType::FederatedLogin);
    assert_eq!(
        federated_action.get_label(&strings),
        strings.get_string_utf8(MessageId::FederatedLogin)
    );
    assert_eq!(
        federated_action.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::FederatedLoginTooltip)
    );

    let otp_action = entry_with_type(ActionType::CredentialsOtp);
    assert_eq!(
        otp_action.get_label(&strings),
        strings.get_string_utf8(MessageId::CredentialsOtp)
    );
    assert_eq!(
        otp_action.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::CredentialsOtpTooltip)
    );

    let webmcp_with_title = entry_with_metadata(
        ActionType::WebMcpTool,
        r#"{"tool_title":"Book Flight to Paris","tool_name":"flight_search"}"#,
    );
    assert_eq!(
        webmcp_with_title.get_label(&strings),
        "Book Flight to Paris"
    );
    assert_eq!(
        webmcp_with_title.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::WebMcpToolTooltip)
    );

    let webmcp_with_name =
        entry_with_metadata(ActionType::WebMcpTool, r#"{"tool_name":"flight_search"}"#);
    assert_eq!(
        webmcp_with_name.get_label(&strings),
        strings.get_string_f_utf8(
            MessageId::WebMcpToolWithName,
            &"flight_search".encode_utf16().collect::<Vec<u16>>()
        )
    );
    assert_eq!(
        webmcp_with_name.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::WebMcpToolTooltip)
    );

    let webmcp_with_empty_title = entry_with_metadata(
        ActionType::WebMcpTool,
        r#"{"tool_title":"","tool_name":"flight_search"}"#,
    );
    assert_eq!(
        webmcp_with_empty_title.get_label(&strings),
        strings.get_string_f_utf8(
            MessageId::WebMcpToolWithName,
            &"flight_search".encode_utf16().collect::<Vec<u16>>()
        )
    );
    assert_eq!(
        webmcp_with_empty_title.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::WebMcpToolTooltip)
    );

    let webmcp_without_metadata = entry_with_type(ActionType::WebMcpTool);
    assert_eq!(
        webmcp_without_metadata.get_label(&strings),
        strings.get_string_utf8(MessageId::WebMcpTool)
    );
    assert_eq!(
        webmcp_without_metadata.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::WebMcpToolTooltip)
    );

    let webmcp_with_invalid_json = entry_with_metadata(ActionType::WebMcpTool, "invalid-json");
    assert_eq!(
        webmcp_with_invalid_json.get_label(&strings),
        strings.get_string_utf8(MessageId::WebMcpTool)
    );
    assert_eq!(
        webmcp_with_invalid_json.get_tooltip(&strings),
        strings.get_string_utf8(MessageId::WebMcpToolTooltip)
    );

    let unknown_action = entry_with_type(ActionType::Unknown);
    assert_eq!(unknown_action.get_label(&strings), "");
    assert_eq!(unknown_action.get_tooltip(&strings), "");
}

#[test]
fn builder_sets_conversation_anchor_id() {
    let timestamp = Time::from_time_t(1_700_000_000);
    let with_anchor = CriticalActionEntryBuilder::new()
        .set_critical_action_id("id_1")
        .set_timestamp(timestamp)
        .set_action_type(ActionType::FormFill)
        .set_action_source(ActionSource::Actor)
        .set_conversation_id("conv_1")
        .set_conversation_anchor_id("turn_42")
        .build();
    assert_eq!(with_anchor.conversation_anchor_id, "turn_42");

    let without_anchor = CriticalActionEntryBuilder::new()
        .set_critical_action_id("id_1")
        .set_timestamp(timestamp)
        .set_action_type(ActionType::FormFill)
        .set_action_source(ActionSource::Actor)
        .set_conversation_id("conv_1")
        .build();
    assert!(without_anchor.conversation_anchor_id.is_empty());

    // Entries that differ only in `conversation_anchor_id` must not compare
    // equal.
    assert_ne!(with_anchor, without_anchor);
}

#[test]
fn is_granular_form_fill_values() {
    assert!(is_granular_form_fill(ActionType::FormFillContactInfo));
    assert!(is_granular_form_fill(ActionType::FormFillPayments));
    assert!(!is_granular_form_fill(ActionType::FormFill));
    assert!(!is_granular_form_fill(ActionType::Download));
    assert!(!is_granular_form_fill(ActionType::Unknown));
}

#[test]
fn form_fill_groups() {
    assert_eq!(
        get_form_fill_group(FormFillType::Address),
        ActionType::FormFillContactInfo
    );
    assert_eq!(
        get_form_fill_group(FormFillType::Name),
        ActionType::FormFillContactInfo
    );
    assert_eq!(
        get_form_fill_group(FormFillType::Email),
        ActionType::FormFillContactInfo
    );
    assert_eq!(
        get_form_fill_group(FormFillType::Phone),
        ActionType::FormFillContactInfo
    );
    assert_eq!(
        get_form_fill_group(FormFillType::CreditCard),
        ActionType::FormFillPayments
    );
}

/// Serializes `dict` the way `base::WriteJson` does.
fn write_json(dict: &Dict) -> String {
    Value::Dict(dict.clone()).to_json()
}

#[test]
fn form_fill_types_round_trip() {
    // Every `FormFillType` survives a write and read.
    let mut all_types_dict = Dict::new();
    set_form_fill_types(&mut all_types_dict, FormFillTypes::all());
    let all_types = CriticalActionEntry {
        metadata: write_json(&all_types_dict),
        ..CriticalActionEntry::default()
    };
    assert_eq!(all_types.get_form_fill_types(), FormFillTypes::all());

    // The stored strings are stable.
    let mut metadata_dict = Dict::new();
    set_form_fill_types(
        &mut metadata_dict,
        types(&[
            FormFillType::Address,
            FormFillType::Phone,
            FormFillType::CreditCard,
        ]),
    );
    let entry = CriticalActionEntry {
        metadata: write_json(&metadata_dict),
        ..CriticalActionEntry::default()
    };
    assert_eq!(
        entry.metadata,
        r#"{"form_fill_types":["ADDRESS","PHONE","CREDIT_CARD"]}"#
    );
    assert_eq!(
        entry.get_form_fill_types(),
        types(&[
            FormFillType::Address,
            FormFillType::Phone,
            FormFillType::CreditCard,
        ])
    );
}

#[test]
fn form_fill_types_ignores_unknown_and_legacy_metadata() {
    // "PASSPORT" stands in for a string written by a newer version.
    let mut entry = CriticalActionEntry {
        metadata: r#"{"form_fill_types":["NAME","PASSPORT",42]}"#.to_owned(),
        ..CriticalActionEntry::default()
    };
    assert_eq!(entry.get_form_fill_types(), types(&[FormFillType::Name]));

    // A legacy `kFormFill` row.
    entry.metadata = r#"{"filled_types":["NAME_FULL"]}"#.to_owned();
    assert!(entry.get_form_fill_types().is_empty());

    entry.metadata = r#"{"form_fill_types":"ADDRESS"}"#.to_owned();
    assert!(entry.get_form_fill_types().is_empty());

    entry.metadata = "not json".to_owned();
    assert!(entry.get_form_fill_types().is_empty());

    entry.metadata = String::new();
    assert!(entry.get_form_fill_types().is_empty());
}

#[test]
fn contact_info_label_lists_attributes() {
    let strings = FakeStrings;
    // Attributes are listed in `FormFillType` order, not in stored order.
    let mut contact_info = entry_with_type(ActionType::FormFillContactInfo);
    contact_info.metadata = r#"{"form_fill_types":["PHONE","EMAIL","NAME","ADDRESS"]}"#.to_owned();
    assert_eq!(
        contact_info.get_label(&strings),
        "Contact info filled: Address, Name, Email, Phone number"
    );

    // Without attributes, the group label is used.
    contact_info.metadata = String::new();
    assert_eq!(
        contact_info.get_label(&strings),
        strings.get_string_utf8(MessageId::FormFilled)
    );

    // Attributes of another group are skipped.
    contact_info.metadata = r#"{"form_fill_types":["ADDRESS","CREDIT_CARD"]}"#.to_owned();
    assert_eq!(
        contact_info.get_label(&strings),
        "Contact info filled: Address"
    );

    contact_info.metadata = r#"{"form_fill_types":["CREDIT_CARD"]}"#.to_owned();
    assert_eq!(
        contact_info.get_label(&strings),
        strings.get_string_utf8(MessageId::FormFilled)
    );

    // Payments keeps its group label.
    let mut payments = entry_with_type(ActionType::FormFillPayments);
    payments.metadata = r#"{"form_fill_types":["CREDIT_CARD"]}"#.to_owned();
    assert_eq!(
        payments.get_label(&strings),
        strings.get_string_utf8(MessageId::CardDetailsFilled)
    );

    // Other types ignore "form_fill_types".
    let mut legacy = entry_with_type(ActionType::FormFill);
    legacy.metadata = r#"{"form_fill_types":["PHONE"]}"#.to_owned();
    assert_eq!(
        legacy.get_label(&strings),
        strings.get_string_utf8(MessageId::FormFilled)
    );
}

#[test]
fn add_form_fill_types_merges_without_duplicates() {
    let mut entry = CriticalActionEntry {
        metadata: r#"{"form_fill_types":["ADDRESS"],"other":1}"#.to_owned(),
        ..CriticalActionEntry::default()
    };
    entry.add_form_fill_types(types(&[FormFillType::Address, FormFillType::Name]));
    assert_eq!(
        entry.metadata,
        r#"{"form_fill_types":["ADDRESS","NAME"],"other":1}"#
    );
}

#[test]
fn add_form_fill_types_to_empty_metadata() {
    let mut entry = CriticalActionEntry::default();
    entry.add_form_fill_types(types(&[FormFillType::Email]));
    assert_eq!(entry.metadata, r#"{"form_fill_types":["EMAIL"]}"#);
    // Adding nothing leaves the metadata unchanged.
    entry.add_form_fill_types(FormFillTypes::new());
    assert_eq!(entry.metadata, r#"{"form_fill_types":["EMAIL"]}"#);
}

#[test]
fn add_form_fill_types_drops_unknown_strings() {
    // "PASSPORT" stands in for a string written by a newer version.
    let mut entry = CriticalActionEntry {
        metadata: r#"{"form_fill_types":["NAME","PASSPORT",42]}"#.to_owned(),
        ..CriticalActionEntry::default()
    };
    entry.add_form_fill_types(types(&[FormFillType::Email]));
    assert_eq!(entry.metadata, r#"{"form_fill_types":["NAME","EMAIL"]}"#);
}

#[test]
fn add_form_fill_types_to_malformed_metadata() {
    // Metadata that isn't a JSON object is replaced.
    let mut entry = CriticalActionEntry {
        metadata: "not json".to_owned(),
        ..CriticalActionEntry::default()
    };
    entry.add_form_fill_types(types(&[FormFillType::Phone]));
    assert_eq!(entry.metadata, r#"{"form_fill_types":["PHONE"]}"#);

    // A "form_fill_types" value that isn't a list is replaced; other keys are
    // kept.
    entry.metadata = r#"{"form_fill_types":"ADDRESS","other":1}"#.to_owned();
    entry.add_form_fill_types(types(&[FormFillType::Phone]));
    assert_eq!(entry.metadata, r#"{"form_fill_types":["PHONE"],"other":1}"#);
}

#[test]
fn is_valid_metadata_values() {
    assert!(is_valid_metadata(b""));
    assert!(is_valid_metadata(b"{}"));
    assert!(is_valid_metadata(
        br#"{"tool_name":"search","nested":{"a":[1,true,null]}}"#
    ));

    let exact_max = make_json_object_of_size(MAX_METADATA_LENGTH);
    assert_eq!(exact_max.len(), MAX_METADATA_LENGTH);
    assert!(is_valid_metadata(exact_max.as_bytes()));

    let over_by_one = make_json_object_of_size(MAX_METADATA_LENGTH + 1);
    assert_eq!(over_by_one.len(), MAX_METADATA_LENGTH + 1);
    assert!(!is_valid_metadata(over_by_one.as_bytes()));

    assert!(!is_valid_metadata(&vec![b'x'; 5 * 1024 * 1024]));

    // Malformed JSON.
    assert!(!is_valid_metadata(b"not json"));
    assert!(!is_valid_metadata(b"{unclosed"));
    assert!(!is_valid_metadata(b"   "));

    // Valid JSON, but not a JSON object.
    assert!(!is_valid_metadata(b"[]"));
    assert!(!is_valid_metadata(b"[1,2]"));
    assert!(!is_valid_metadata(b"\"str\""));
    assert!(!is_valid_metadata(b"42"));
    assert!(!is_valid_metadata(b"true"));
    assert!(!is_valid_metadata(b"null"));

    // Non-RFC-8259 JSON (trailing comma).
    assert!(!is_valid_metadata(br#"{"a":1,}"#));

    // Invalid UTF-8 bytes inside a JSON string.
    let mut invalid_utf8 = br#"{"a":""#.to_vec();
    invalid_utf8.push(0xff);
    invalid_utf8.extend_from_slice(br#""}"#);
    assert!(!is_valid_metadata(&invalid_utf8));
}

#[test]
fn builder_set_metadata_validates_and_drops_invalid() {
    let histograms = metadata_drop_histograms();
    let before = histograms.total("CriticalActions.MetadataDropped");
    assert_eq!(before, 0);

    let exact_max = make_json_object_of_size(MAX_METADATA_LENGTH);
    let over_by_one = make_json_object_of_size(MAX_METADATA_LENGTH + 1);
    let build = |metadata: &str| {
        CriticalActionEntryBuilder::new()
            .set_action_type(ActionType::WebMcpTool)
            .set_action_source(ActionSource::Actor)
            .set_metadata(metadata)
            .build()
    };

    let valid = build(r#"{"tool_name":"flight_search"}"#);
    assert_eq!(valid.metadata, r#"{"tool_name":"flight_search"}"#);

    let at_limit = build(&exact_max);
    assert_eq!(at_limit.metadata, exact_max);

    let empty = build("");
    assert!(empty.metadata.is_empty());
    assert_eq!(histograms.total("CriticalActions.MetadataDropped"), before);

    let malformed = build("not json");
    assert!(malformed.metadata.is_empty());

    let non_dict = build("[1,2]");
    assert!(non_dict.metadata.is_empty());

    let oversized = build(&over_by_one);
    assert!(oversized.metadata.is_empty());

    // Overwriting previously set valid metadata with invalid metadata clears it.
    let overwritten = CriticalActionEntryBuilder::new()
        .set_action_type(ActionType::WebMcpTool)
        .set_action_source(ActionSource::Actor)
        .set_metadata(r#"{"tool_name":"flight_search"}"#)
        .set_metadata("not json")
        .build();
    assert!(overwritten.metadata.is_empty());

    assert_eq!(histograms.total("CriticalActions.MetadataDropped"), 4);
    assert_eq!(
        histograms.count(
            "CriticalActions.MetadataDropped",
            MetadataDropReason::BuilderInvalidJson as i64
        ),
        3
    );
    assert_eq!(
        histograms.count(
            "CriticalActions.MetadataDropped",
            MetadataDropReason::BuilderTooLong as i64
        ),
        1
    );
}

#[test]
fn accessors_ignore_oversized_metadata() {
    let strings = FakeStrings;
    // get_label() ignores oversized metadata and falls back to the generic label.
    let oversized_webmcp = entry_with_metadata(
        ActionType::WebMcpTool,
        &format!(
            r#"{{"tool_title":"Book Flight","tool_name":"flight_search","pad":"{}"}}"#,
            "a".repeat(MAX_METADATA_LENGTH)
        ),
    );
    assert!(oversized_webmcp.metadata.len() > MAX_METADATA_LENGTH);
    assert_eq!(
        oversized_webmcp.get_label(&strings),
        strings.get_string_utf8(MessageId::WebMcpTool)
    );

    // get_form_fill_types() ignores oversized metadata.
    let mut oversized_form_fill = entry_with_type(ActionType::FormFillContactInfo);
    oversized_form_fill.metadata = format!(
        r#"{{"form_fill_types":["ADDRESS"],"pad":"{}"}}"#,
        "a".repeat(MAX_METADATA_LENGTH)
    );
    assert!(oversized_form_fill.metadata.len() > MAX_METADATA_LENGTH);
    assert!(oversized_form_fill.get_form_fill_types().is_empty());

    // add_form_fill_types() ignores oversized existing metadata and writes a
    // bounded object containing only the newly added types.
    oversized_form_fill.add_form_fill_types(types(&[FormFillType::Name]));
    assert_eq!(
        oversized_form_fill.metadata,
        r#"{"form_fill_types":["NAME"]}"#
    );
    assert!(oversized_form_fill.metadata.len() <= MAX_METADATA_LENGTH);
    assert!(is_valid_metadata(oversized_form_fill.metadata.as_bytes()));

    // add_form_fill_types() on a near-limit valid object falls back to keeping
    // only `form_fill_types` (including merged existing types) when keeping extra
    // keys would exceed `MAX_METADATA_LENGTH`.
    const NEAR_LIMIT_PREFIX: &str = r#"{"form_fill_types":["ADDRESS"],"pad":""#;
    const NEAR_LIMIT_SUFFIX: &str = r#""}"#;
    let mut near_limit = entry_with_type(ActionType::FormFillContactInfo);
    near_limit.metadata = format!(
        "{}{}{}",
        NEAR_LIMIT_PREFIX,
        "a".repeat(MAX_METADATA_LENGTH - NEAR_LIMIT_PREFIX.len() - NEAR_LIMIT_SUFFIX.len()),
        NEAR_LIMIT_SUFFIX
    );
    assert_eq!(near_limit.metadata.len(), MAX_METADATA_LENGTH);
    assert!(is_valid_metadata(near_limit.metadata.as_bytes()));
    near_limit.add_form_fill_types(types(&[FormFillType::Name, FormFillType::Email]));
    assert_eq!(
        near_limit.metadata,
        r#"{"form_fill_types":["ADDRESS","NAME","EMAIL"]}"#
    );
    assert!(near_limit.metadata.len() <= MAX_METADATA_LENGTH);
    assert!(is_valid_metadata(near_limit.metadata.as_bytes()));
}
