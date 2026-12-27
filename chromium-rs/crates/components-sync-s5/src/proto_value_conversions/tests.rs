// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `proto_value_conversions_unittest.cc`. The test of
//! `UniquePositionToValue` is in `components-sync-s7/tests/`, see the crate
//! documentation.

use super::*;
use chromium_base::strings::base64_encode;
use chromium_base::value::List;
use chromium_proto::components::sync::protocol::{
    autofill_specifics::{
        AutofillWalletSpecifics, AutofillWalletSpecifics_WalletInfoType, PaymentInstrument,
        PaymentInstrumentCreationOption, PaymentsCustomerData, WalletCreditCardCloudTokenData,
        WalletMaskedCreditCard, WalletPostalAddress,
    },
    bookmark_specifics::{BookmarkSpecifics, MetaInfo},
    cookie_specifics::CookieSpecifics,
    data_type_progress_marker::{DataTypeProgressMarker, GetUpdateTriggers},
    device_info_specifics::{
        DeviceInfoSpecifics, PhoneAsASecurityKeySpecificFields, SharingSpecificFields,
    },
    entity_specifics::{EntitySpecifics, EntitySpecifics_SpecificsVariantOneof},
    gemini_thread_specifics::GeminiThreadSpecifics,
    password_sharing_invitation_specifics::{
        OutgoingPasswordSharingInvitationSpecifics, PasswordSharingInvitationData,
    },
    password_specifics::{
        PasswordSpecificsData, PasswordSpecificsData_Notes, PasswordSpecificsData_Notes_Note,
    },
    product_comparison_specifics::{ComparisonData, ProductComparisonSpecifics},
    send_tab_to_self_specifics::SendTabToSelfSpecifics,
    sync::{
        ClientToServerMessage, ClientToServerResponse, CommitMessage, GetUpdatesMessage,
        GetUpdatesResponse,
    },
    sync_entity::SyncEntity,
    tab_navigation::TabNavigation,
    theme_android_specifics::{ChromeColorInfo, ThemeAndroidSpecifics},
    theme_ios_specifics::ThemeIosSpecifics,
    theme_types::{NtpCustomBackground, UserColorTheme},
    wifi_configuration_specifics::WifiConfigurationSpecifics,
};

/// Stands in for `UniquePosition`. These tests never set a unique position, so
/// the formatter is never called.
struct NoUniquePositions;

impl UniquePositionDebugString for NoUniquePositions {
    fn to_debug_string(&self, _proto: &UniquePosition) -> String {
        panic!("these tests have no unique position")
    }
}

fn dict_of(value: Value) -> Dict {
    match value {
        Value::Dict(dict) => dict,
        other => panic!("not a dictionary: {other:?}"),
    }
}

fn string_at<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

fn dict_at<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    dict.get(key).and_then(Value::as_dict)
}

fn list_at<'a>(dict: &'a Dict, key: &str) -> Option<&'a List> {
    dict.get(key).and_then(Value::as_list)
}

fn check_one_key(specifics: &EntitySpecifics) {
    let value = entity_specifics_to_value(specifics, &NoUniquePositions);
    assert!(matches!(value, Value::Dict(_)));
    assert_eq!(dict_of(value).len(), 1);
}

macro_rules! field_test {
    ($name:ident, $field:ident) => {
        #[test]
        fn $name() {
            let specifics = EntitySpecifics {
                $field: Some(Default::default()),
                ..Default::default()
            };
            check_one_key(&specifics);
        }
    };
}

macro_rules! variant_test {
    ($name:ident, $variant:ident) => {
        #[test]
        fn $name() {
            let specifics = EntitySpecifics {
                specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::$variant(
                    Default::default(),
                )),
                ..Default::default()
            };
            check_one_key(&specifics);
        }
    };
}

#[test]
fn autofill_wallet_specifics_to_value_test() {
    const KEYS: [&str; 6] = [
        "masked_card",
        "address",
        "customer_data",
        "cloud_token_data",
        "payment_instrument",
        "payment_instrument_creation_option",
    ];
    let mut specifics = AutofillWalletSpecifics {
        masked_card: Some(WalletMaskedCreditCard {
            name_on_card: Some("Igloo".to_string()),
            ..Default::default()
        }),
        address: Some(WalletPostalAddress {
            recipient_name: Some("John".to_string()),
            ..Default::default()
        }),
        customer_data: Some(PaymentsCustomerData {
            id: Some("123456".to_string()),
            ..Default::default()
        }),
        cloud_token_data: Some(WalletCreditCardCloudTokenData {
            masked_card_id: Some("1111".to_string()),
            ..Default::default()
        }),
        payment_instrument: Some(PaymentInstrument {
            instrument_id: Some(12345),
            ..Default::default()
        }),
        payment_instrument_creation_option: Some(PaymentInstrumentCreationOption {
            id: Some("def".to_string()),
            ..Default::default()
        }),
        r#type: Some(AutofillWalletSpecifics_WalletInfoType::UNKNOWN),
        ..Default::default()
    };
    // For each type, exactly the one message of that type is reported.
    let cases = [
        (AutofillWalletSpecifics_WalletInfoType::UNKNOWN, None),
        (
            AutofillWalletSpecifics_WalletInfoType::MASKED_CREDIT_CARD,
            Some("masked_card"),
        ),
        (
            AutofillWalletSpecifics_WalletInfoType::POSTAL_ADDRESS,
            Some("address"),
        ),
        (
            AutofillWalletSpecifics_WalletInfoType::CUSTOMER_DATA,
            Some("customer_data"),
        ),
        (
            AutofillWalletSpecifics_WalletInfoType::CREDIT_CARD_CLOUD_TOKEN_DATA,
            Some("cloud_token_data"),
        ),
        (
            AutofillWalletSpecifics_WalletInfoType::PAYMENT_INSTRUMENT,
            Some("payment_instrument"),
        ),
        (
            AutofillWalletSpecifics_WalletInfoType::PAYMENT_INSTRUMENT_CREATION_OPTION,
            Some("payment_instrument_creation_option"),
        ),
    ];
    for (type_, expected) in cases {
        specifics.r#type = Some(type_);
        let dict = dict_of(autofill_wallet_specifics_to_value(
            &specifics,
            &NoUniquePositions,
        ));
        for key in KEYS {
            assert_eq!(dict.contains_key(key), Some(key) == expected, "{key}");
        }
    }
}

#[test]
fn bookmark_specifics_data_test() {
    // The C++ test uses base::Time::Now(). This uses a fixed time, since the
    // test checks only that the value is written as a number.
    let creation_time_us: i64 = 13_300_000_000_000_000;
    let icon_url = "http://www.google.com/favicon.ico";
    let specifics = BookmarkSpecifics {
        creation_time_us: Some(creation_time_us),
        icon_url: Some(icon_url.to_string()),
        meta_info: vec![
            MetaInfo {
                key: Some("key1".to_string()),
                value: Some("value1".to_string()),
                ..Default::default()
            },
            MetaInfo {
                key: Some("key2".to_string()),
                value: Some("value2".to_string()),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let dict = dict_of(bookmark_specifics_to_value(&specifics, &NoUniquePositions));
    assert!(!dict.is_empty());
    assert_eq!(
        string_at(&dict, "creation_time_us"),
        Some(creation_time_us.to_string().as_str())
    );
    assert_eq!(string_at(&dict, "icon_url"), Some(icon_url));
    let meta_info = list_at(&dict, "meta_info").expect("meta_info");
    assert_eq!(meta_info.len(), 2);
    let first = dict_of(meta_info[0].clone());
    assert_eq!(string_at(&first, "key"), Some("key1"));
    assert_eq!(string_at(&first, "value"), Some("value1"));
    let second = dict_of(meta_info[1].clone());
    assert_eq!(string_at(&second, "key"), Some("key2"));
    assert_eq!(string_at(&second, "value"), Some("value2"));
}

#[test]
fn sync_entity_to_value_include_specifics_test() {
    let entity = SyncEntity {
        specifics: Some(EntitySpecifics::default()),
        ..Default::default()
    };
    let with = ProtoValueConversionOptions {
        include_specifics: true,
        ..Default::default()
    };
    let dict = dict_of(sync_entity_to_value(&entity, with, &NoUniquePositions));
    assert!(dict_at(&dict, "specifics").is_some());
    let without = ProtoValueConversionOptions {
        include_specifics: false,
        ..Default::default()
    };
    let dict = dict_of(sync_entity_to_value(&entity, without, &NoUniquePositions));
    assert!(dict_at(&dict, "specifics").is_none());
}

/// Whether the first entry of the list at `path` has specifics. `path` names
/// dictionaries, and the last name is a list.
fn value_has_specifics(dict: &Dict, path: &[&str]) -> bool {
    let (last, parents) = path.split_last().expect("a path");
    let mut current = dict;
    for name in parents {
        current = match dict_at(current, name) {
            Some(next) => next,
            None => return false,
        };
    }
    let Some(list) = list_at(current, last) else {
        return false;
    };
    let Some(Value::Dict(entry)) = list.first() else {
        return false;
    };
    entry.contains_key("specifics")
}

#[test]
fn client_to_server_message_to_value_test() {
    // Create a ClientToServerMessage with an EntitySpecifics. Converting it to
    // a value should respect the `include_specifics` flag.
    let message = ClientToServerMessage {
        commit: Some(CommitMessage {
            entries: vec![SyncEntity {
                specifics: Some(EntitySpecifics::default()),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let with = ProtoValueConversionOptions {
        include_specifics: true,
        ..Default::default()
    };
    let value_with = dict_of(client_to_server_message_to_value(
        &message,
        with,
        &NoUniquePositions,
    ));
    assert!(!value_with.is_empty());
    assert!(value_has_specifics(&value_with, &["commit", "entries"]));

    let without = ProtoValueConversionOptions {
        include_specifics: false,
        ..Default::default()
    };
    let value_without = dict_of(client_to_server_message_to_value(
        &message,
        without,
        &NoUniquePositions,
    ));
    assert!(!value_without.is_empty());
    assert!(!value_has_specifics(&value_without, &["commit", "entries"]));
}

#[test]
fn client_to_server_message_to_value_gu_triggers_test() {
    let triggers = GetUpdateTriggers {
        client_dropped_hints: Some(false),
        server_dropped_hints: Some(false),
        datatype_refresh_nudges: Some(0),
        local_modification_nudges: Some(0),
        initial_sync_in_progress: Some(false),
        sync_for_resolve_conflict_in_progress: Some(false),
        ..Default::default()
    };
    let message = ClientToServerMessage {
        get_updates: Some(GetUpdatesMessage {
            from_progress_marker: vec![DataTypeProgressMarker {
                get_update_triggers: Some(triggers),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    // Whether `get_update_triggers` of the first progress marker is not empty.
    let has_triggers = |dict: &Dict| {
        let Some(Value::Dict(marker)) = list_at(
            dict_at(dict, "get_updates").expect("get_updates"),
            "from_progress_marker",
        )
        .and_then(|list| list.first()) else {
            panic!("no from_progress_marker dictionary");
        };
        dict_at(marker, "get_update_triggers")
            .map(|triggers| !triggers.is_empty())
            .expect("get_update_triggers")
    };
    let full = dict_of(client_to_server_message_to_value(
        &message,
        ProtoValueConversionOptions {
            include_full_get_update_triggers: true,
            ..Default::default()
        },
        &NoUniquePositions,
    ));
    assert!(!full.is_empty());
    assert!(has_triggers(&full));

    let not_full = dict_of(client_to_server_message_to_value(
        &message,
        ProtoValueConversionOptions {
            include_full_get_update_triggers: false,
            ..Default::default()
        },
        &NoUniquePositions,
    ));
    assert!(!not_full.is_empty());
    assert!(!has_triggers(&not_full));
}

#[test]
fn client_to_server_response_to_value_test() {
    // Create a ClientToServerResponse with an EntitySpecifics. Converting it to
    // a value should respect the `include_specifics` flag.
    let message = ClientToServerResponse {
        get_updates: Some(GetUpdatesResponse {
            entries: vec![SyncEntity {
                specifics: Some(EntitySpecifics::default()),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let with = ProtoValueConversionOptions {
        include_specifics: true,
        ..Default::default()
    };
    let value_with = dict_of(client_to_server_response_to_value(
        &message,
        with,
        &NoUniquePositions,
    ));
    assert!(!value_with.is_empty());
    assert!(value_has_specifics(
        &value_with,
        &["get_updates", "entries"]
    ));

    let without = ProtoValueConversionOptions {
        include_specifics: false,
        ..Default::default()
    };
    let value_without = dict_of(client_to_server_response_to_value(
        &message,
        without,
        &NoUniquePositions,
    ));
    assert!(!value_without.is_empty());
    assert!(!value_has_specifics(
        &value_without,
        &["get_updates", "entries"]
    ));
}

#[test]
fn compare_specifics_data_test() {
    let specifics = ProductComparisonSpecifics {
        uuid: Some("my_uuid".to_string()),
        creation_time_unix_epoch_millis: Some(1708532099),
        update_time_unix_epoch_millis: Some(1708642103),
        name: Some("my_name".to_string()),
        data: vec![
            ComparisonData {
                url: Some("https://www.foo.com".to_string()),
                ..Default::default()
            },
            ComparisonData {
                url: Some("https://www.bar.com".to_string()),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let dict = dict_of(product_comparison_specifics_to_value(
        &specifics,
        &NoUniquePositions,
    ));
    assert!(!dict.is_empty());
    assert_eq!(string_at(&dict, "uuid"), Some("my_uuid"));
    assert_eq!(
        string_at(&dict, "creation_time_unix_epoch_millis"),
        Some("1708532099")
    );
    assert_eq!(
        string_at(&dict, "update_time_unix_epoch_millis"),
        Some("1708642103")
    );
    assert_eq!(string_at(&dict, "name"), Some("my_name"));
    let data = list_at(&dict, "data").expect("data");
    assert_eq!(data.len(), 2);
    let first = dict_of(data[0].clone());
    assert_eq!(string_at(&first, "url"), Some("https://www.foo.com"));
    let second = dict_of(data[1].clone());
    assert_eq!(string_at(&second, "url"), Some("https://www.bar.com"));
}

#[test]
fn gemini_thread_specifics_to_value_test() {
    let specifics = GeminiThreadSpecifics {
        conversation_id: Some("my_id".to_string()),
        title: Some("my_title".to_string()),
        last_turn_time_unix_epoch_millis: Some(1770989828),
        ..Default::default()
    };
    let dict = dict_of(gemini_thread_specifics_to_value(
        &specifics,
        &NoUniquePositions,
    ));
    assert!(!dict.is_empty());
    assert_eq!(string_at(&dict, "conversation_id"), Some("my_id"));
    assert_eq!(string_at(&dict, "title"), Some("my_title"));
    assert_eq!(
        string_at(&dict, "last_turn_time_unix_epoch_millis"),
        Some("1770989828")
    );
}

#[test]
fn theme_android_specifics_to_value_test() {
    let specifics = ThemeAndroidSpecifics {
        use_custom_theme: Some(true),
        chrome_color_info: Some(ChromeColorInfo {
            theme_color_id: Some(12),
            last_daily_update_timestamp_unix_epoch_millis: Some(1770989828),
            ..Default::default()
        }),
        ntp_background: Some(NtpCustomBackground {
            url: Some("https://example.com/img.png".to_string()),
            main_color: Some(12345),
            collection_id: Some("collection_id".to_string()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let dict = dict_of(theme_android_specifics_to_value(
        &specifics,
        &NoUniquePositions,
    ));
    assert!(!dict.is_empty());
    assert_eq!(dict.get("use_custom_theme"), Some(&Value::Bool(true)));
    let color_info = dict_at(&dict, "chrome_color_info").expect("chrome_color_info");
    assert_eq!(string_at(color_info, "theme_color_id"), Some("12"));
    assert_eq!(
        string_at(color_info, "last_daily_update_timestamp_unix_epoch_millis"),
        Some("1770989828")
    );
    let background = dict_at(&dict, "ntp_background").expect("ntp_background");
    assert_eq!(
        string_at(background, "url"),
        Some("https://example.com/img.png")
    );
    assert_eq!(string_at(background, "main_color"), Some("12345"));
}

#[test]
fn theme_ios_specifics_to_value_test() {
    let specifics = ThemeIosSpecifics {
        user_color_theme: Some(UserColorTheme {
            color: Some(4278190080),
            browser_color_variant: Some(
                chromium_proto::components::sync::protocol::theme_types::UserColorTheme_BrowserColorVariant::TONAL_SPOT,
            ),
            ..Default::default()
        }),
        ntp_background: Some(NtpCustomBackground {
            url: Some("https://example.com/image.png".to_string()),
            attribution_line_1: Some("Photographer Name".to_string()),
            collection_id: Some("nature_collection".to_string()),
            main_color: Some(4278190080),
            ..Default::default()
        }),
        ..Default::default()
    };
    let dict = dict_of(theme_ios_specifics_to_value(&specifics, &NoUniquePositions));
    assert!(!dict.is_empty());
    let color = dict_at(&dict, "user_color_theme").expect("user_color_theme");
    assert_eq!(string_at(color, "color"), Some("4278190080"));
    assert_eq!(
        string_at(color, "browser_color_variant"),
        Some("TONAL_SPOT")
    );
    let background = dict_at(&dict, "ntp_background").expect("ntp_background");
    assert_eq!(
        string_at(background, "url"),
        Some("https://example.com/image.png")
    );
    assert_eq!(
        string_at(background, "attribution_line_1"),
        Some("Photographer Name")
    );
    assert_eq!(
        string_at(background, "collection_id"),
        Some("nature_collection")
    );
    assert_eq!(string_at(background, "main_color"), Some("4278190080"));
}

#[test]
fn send_tab_to_self_specifics_to_value_test() {
    let specifics = SendTabToSelfSpecifics {
        guid: Some("guid".to_string()),
        url: Some("https://foo.com".to_string()),
        title: Some("foo".to_string()),
        shared_time_usec: Some(12345),
        current_navigation_index: Some(0),
        navigation: vec![TabNavigation {
            virtual_url: Some("https://foo.com".to_string()),
            title: Some("foo".to_string()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let dict = dict_of(send_tab_to_self_specifics_to_value(
        &specifics,
        &NoUniquePositions,
    ));
    assert!(!dict.is_empty());
    assert_eq!(string_at(&dict, "guid"), Some("guid"));
    assert_eq!(string_at(&dict, "url"), Some("https://foo.com"));
    assert_eq!(string_at(&dict, "title"), Some("foo"));
    assert_eq!(string_at(&dict, "shared_time_usec"), Some("12345"));
    assert_eq!(string_at(&dict, "current_navigation_index"), Some("0"));
    let navigation = list_at(&dict, "navigation").expect("navigation");
    assert_eq!(navigation.len(), 1);
    let first = dict_of(navigation[0].clone());
    assert_eq!(string_at(&first, "virtual_url"), Some("https://foo.com"));
    assert_eq!(string_at(&first, "title"), Some("foo"));
}

#[test]
fn device_info_specifics_to_value_redacts_sharing_auth_secret_test() {
    let fcm_token = "test_fcm_token";
    let p256dh_key = "test_p256dh_public_key";
    let auth_secret = "s".repeat(16);
    let specifics = DeviceInfoSpecifics {
        sharing_fields: Some(SharingSpecificFields {
            sender_id_fcm_token_v2: Some(fcm_token.to_string()),
            sender_id_p256dh_v2: Some(p256dh_key.as_bytes().to_vec()),
            sender_id_auth_secret_v2: Some(auth_secret.as_bytes().to_vec()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let dict = dict_of(device_info_specifics_to_value(
        &specifics,
        &NoUniquePositions,
    ));
    let sharing = dict_at(&dict, "sharing_fields").expect("sharing_fields");
    assert_eq!(
        string_at(sharing, "sender_id_fcm_token_v2"),
        Some(fcm_token)
    );
    assert_eq!(
        string_at(sharing, "sender_id_p256dh_v2"),
        Some(base64_encode(p256dh_key.as_bytes()).as_str())
    );
    assert_eq!(
        string_at(sharing, "sender_id_auth_secret_v2"),
        Some("<16-byte secret>")
    );
}

#[test]
fn device_info_specifics_to_value_redacts_paask_secret_test() {
    let peer_public_key = "test_peer_public_key";
    let secret = "k".repeat(32);
    let specifics = DeviceInfoSpecifics {
        paask_fields: Some(PhoneAsASecurityKeySpecificFields {
            peer_public_key_x962: Some(peer_public_key.as_bytes().to_vec()),
            secret: Some(secret.as_bytes().to_vec()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let dict = dict_of(device_info_specifics_to_value(
        &specifics,
        &NoUniquePositions,
    ));
    let paask = dict_at(&dict, "paask_fields").expect("paask_fields");
    assert_eq!(
        string_at(paask, "peer_public_key_x962"),
        Some(base64_encode(peer_public_key.as_bytes()).as_str())
    );
    assert_eq!(string_at(paask, "secret"), Some("<32-byte secret>"));
}

#[test]
fn wifi_configuration_specifics_to_value_redacts_passphrase_test() {
    let hex_ssid = "6E6574776F726B";
    let passphrase = "super_secret_wifi_password";
    let specifics = WifiConfigurationSpecifics {
        hex_ssid: Some(hex_ssid.as_bytes().to_vec()),
        passphrase: Some(passphrase.as_bytes().to_vec()),
        ..Default::default()
    };
    let dict = dict_of(wifi_configuration_specifics_to_value(
        &specifics,
        &NoUniquePositions,
    ));
    assert_eq!(
        string_at(&dict, "hex_ssid"),
        Some(base64_encode(hex_ssid.as_bytes()).as_str())
    );
    assert_eq!(string_at(&dict, "passphrase"), Some("<26-byte secret>"));
}

#[test]
fn cookie_specifics_to_value_redacts_value_test() {
    let specifics = CookieSpecifics {
        name: Some("session_id".to_string()),
        value: Some("secret_cookie_token".to_string()),
        domain: Some("example.com".to_string()),
        ..Default::default()
    };
    let dict = dict_of(cookie_specifics_to_value(&specifics, &NoUniquePositions));
    assert_eq!(string_at(&dict, "name"), Some("session_id"));
    assert_eq!(string_at(&dict, "domain"), Some("example.com"));
    assert_eq!(string_at(&dict, "value"), Some("<19-byte secret>"));
}

#[test]
fn password_specifics_data_to_value_redacts_password_and_notes_test() {
    let specifics = PasswordSpecificsData {
        username_value: Some("alice".to_string()),
        password_value: Some("hunter2".to_string()),
        notes: Some(PasswordSpecificsData_Notes {
            note: vec![PasswordSpecificsData_Notes_Note {
                unique_display_name: Some("recovery".to_string()),
                value: Some("my secret note".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let dict = dict_of(password_specifics_data_to_value(
        &specifics,
        &NoUniquePositions,
    ));
    assert_eq!(string_at(&dict, "username_value"), Some("alice"));
    assert_eq!(string_at(&dict, "password_value"), Some("<7-byte secret>"));
    let notes = dict_at(&dict, "notes").expect("notes");
    let note_list = list_at(notes, "note").expect("note");
    assert_eq!(note_list.len(), 1);
    let note = dict_of(note_list[0].clone());
    assert_eq!(string_at(&note, "unique_display_name"), Some("recovery"));
    assert_eq!(string_at(&note, "value"), Some("<14-byte secret>"));
}

#[test]
fn password_sharing_invitation_specifics_to_value_redacts_password_test() {
    let specifics = OutgoingPasswordSharingInvitationSpecifics {
        guid: Some("invitation-guid".to_string()),
        client_only_unencrypted_data: Some(PasswordSharingInvitationData {
            password_group_data: Some(
                chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData_PasswordGroupData {
                    username_value: Some("bob".to_string()),
                    password_value: Some("shared_secret".to_string()),
                    ..Default::default()
                },
            ),
            ..Default::default()
        }),
        ..Default::default()
    };
    let dict = dict_of(outgoing_password_sharing_invitation_specifics_to_value(
        &specifics,
        &NoUniquePositions,
    ));
    assert_eq!(string_at(&dict, "guid"), Some("invitation-guid"));
    let data =
        dict_at(&dict, "client_only_unencrypted_data").expect("client_only_unencrypted_data");
    let group = dict_at(data, "password_group_data").expect("password_group_data");
    assert_eq!(string_at(group, "username_value"), Some("bob"));
    assert_eq!(string_at(group, "password_value"), Some("<13-byte secret>"));
}

// The `DEFINE_SPECIFICS_TO_VALUE_TEST` tests: each sets one field of EntitySpecifics.

field_test!(proto_encrypted_specifics_to_value, encrypted);
variant_test!(proto_account_setting_specifics_to_value, AccountSetting);
variant_test!(proto_ai_thread_specifics_to_value, AiThread);
variant_test!(proto_app_specifics_to_value, App);
variant_test!(proto_app_list_specifics_to_value, AppList);
variant_test!(proto_app_setting_specifics_to_value, AppSetting);
variant_test!(proto_arc_package_specifics_to_value, ArcPackage);
variant_test!(proto_autofill_specifics_to_value, Autofill);
variant_test!(
    proto_autofill_entity_suppression_specifics_to_value,
    AutofillEntitySuppression
);
variant_test!(proto_autofill_profile_specifics_to_value, AutofillProfile);
variant_test!(proto_autofill_valuable_specifics_to_value, AutofillValuable);
variant_test!(
    proto_autofill_valuable_metadata_specifics_to_value,
    AutofillValuableMetadata
);
variant_test!(proto_autofill_wallet_specifics_to_value, AutofillWallet);
variant_test!(
    proto_autofill_wallet_credential_specifics_to_value,
    AutofillWalletCredential
);
variant_test!(
    proto_autofill_wallet_usage_specifics_to_value,
    AutofillWalletUsage
);
variant_test!(proto_bookmark_specifics_to_value, Bookmark);
variant_test!(
    proto_collaboration_group_specifics_to_value,
    CollaborationGroup
);
variant_test!(proto_contact_info_specifics_to_value, ContactInfo);
variant_test!(proto_contextual_task_specifics_to_value, ContextualTask);
variant_test!(proto_cookie_specifics_to_value, Cookie);
variant_test!(proto_device_info_specifics_to_value, DeviceInfo);
variant_test!(proto_dictionary_specifics_to_value, Dictionary);
variant_test!(
    proto_encrypted_tab_context_container_specifics_to_value,
    EncryptedTabContextContainer
);
variant_test!(
    proto_encrypted_tab_context_item_specifics_to_value,
    EncryptedTabContextItem
);
variant_test!(proto_extension_specifics_to_value, Extension);
variant_test!(proto_extension_setting_specifics_to_value, ExtensionSetting);
variant_test!(proto_gemini_thread_specifics_to_value, GeminiThread);
variant_test!(proto_history_specifics_to_value, History);
variant_test!(
    proto_history_delete_directive_specifics_to_value,
    HistoryDeleteDirective
);
variant_test!(
    proto_incoming_password_sharing_invitation_specifics_to_value,
    IncomingPasswordSharingInvitation
);
variant_test!(proto_journey_specifics_to_value, Journey);
variant_test!(
    proto_managed_user_setting_specifics_to_value,
    ManagedUserSetting
);
variant_test!(proto_nigori_specifics_to_value, Nigori);
variant_test!(proto_notebook_specifics_to_value, Notebook);
variant_test!(proto_os_preference_specifics_to_value, OsPreference);
variant_test!(
    proto_os_priority_preference_specifics_to_value,
    OsPriorityPreference
);
variant_test!(
    proto_outgoing_password_sharing_invitation_specifics_to_value,
    OutgoingPasswordSharingInvitation
);
variant_test!(proto_password_specifics_to_value, Password);
variant_test!(proto_preference_specifics_to_value, Preference);
variant_test!(proto_printer_specifics_to_value, Printer);
variant_test!(
    proto_printers_authorization_server_specifics_to_value,
    PrintersAuthorizationServer
);
variant_test!(
    proto_priority_preference_specifics_to_value,
    PriorityPreference
);
variant_test!(
    proto_product_comparison_specifics_to_value,
    ProductComparison
);
variant_test!(proto_reading_list_specifics_to_value, ReadingList);
variant_test!(proto_saved_tab_group_specifics_to_value, SavedTabGroup);
variant_test!(proto_search_engine_specifics_to_value, SearchEngine);
variant_test!(proto_security_event_specifics_to_value, SecurityEvent);
variant_test!(proto_send_tab_to_self_specifics_to_value, SendTabToSelf);
variant_test!(proto_session_specifics_to_value, Session);
variant_test!(proto_shared_comment_specifics_to_value, SharedComment);
variant_test!(
    proto_shared_tab_group_account_data_specifics_to_value,
    SharedTabGroupAccountData
);
variant_test!(
    proto_shared_tab_group_data_specifics_to_value,
    SharedTabGroupData
);
variant_test!(proto_sharing_message_specifics_to_value, SharingMessage);
variant_test!(proto_skill_specifics_to_value, Skill);
variant_test!(proto_theme_specifics_to_value, Theme);
variant_test!(proto_theme_android_specifics_to_value, ThemeAndroid);
variant_test!(proto_theme_ios_specifics_to_value, ThemeIos);
variant_test!(proto_typed_url_specifics_to_value, TypedUrl);
variant_test!(proto_user_consent_specifics_to_value, UserConsent);
variant_test!(proto_user_event_specifics_to_value, UserEvent);
variant_test!(proto_wallet_metadata_specifics_to_value, WalletMetadata);
variant_test!(proto_web_app_specifics_to_value, WebApp);
variant_test!(
    proto_webauthn_credential_specifics_to_value,
    WebauthnCredential
);
variant_test!(
    proto_wifi_configuration_specifics_to_value,
    WifiConfiguration
);
variant_test!(proto_workspace_desk_specifics_to_value, WorkspaceDesk);

/// The `ToValue` overloads for float and double, which no sync message reaches.
#[test]
fn to_value_float_and_double_test() {
    assert_eq!(to_value_float(1.5), Value::Double(1.5));
    assert_eq!(to_value_double(-2.25), Value::Double(-2.25));
}
