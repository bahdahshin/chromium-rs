// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/internal/identity_manager/account_info_util.{h,cc}`.
//!
//! Serializes and deserializes `AccountInfo` and `AccountCapabilities` from and
//! to [`Dict`] values. The C++ reads the global `base::FeatureList`; here the
//! feature list is passed in.
//!
//! The ChromeOS and the other platforms differ in [`deserialize_account_info`]
//! and [`deserialize_account_info_for_chromeos`]: the first one is the Linux
//! side, the second one the ChromeOS side.

use std::collections::BTreeMap;

use chromium_base::feature::FeatureList;
use chromium_base::value::{Dict, List, Value};
use components_metrics_s2::signin_constants::NO_HOSTED_DOMAIN_FOUND;
use components_signin_s1::tribool::Tribool;
use components_signin_s2::signin_metrics::access_point_from_int;
use components_signin_s3::signin_switches::GAIA_ACCOUNT_ID_ENFORCEMENT;
use components_signin_s5::account_info::{AccountInfo, AccountInfoBuilder, NO_PICTURE_URL_FOUND};
use components_url_formatter_s2::account_capabilities::supported_account_capability_names;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::account_capabilities::AccountCapabilities;

/// `kAccountIdKey`: the key of the `account_id` in the serialized `AccountInfo`.
pub const ACCOUNT_ID_KEY: &str = "account_id";
/// `kLastDownloadedImageURLWithSizeKey`.
pub const LAST_DOWNLOADED_IMAGE_URL_WITH_SIZE_KEY: &str = "last_downloaded_image_url_with_size";
/// `kAccountCapabilityOverridesKey`.
pub const ACCOUNT_CAPABILITY_OVERRIDES_KEY: &str = "accountcapability_overrides";

// Keys used in the JSON dictionary received from the Gaia servers.
const SERVER_GAIA_ID_KEY: &str = "id";
const SERVER_SUB_KEY: &str = "sub";
const SERVER_EMAIL_KEY: &str = "email";
const SERVER_HOSTED_DOMAIN_KEY: &str = "hd";
const SERVER_FULL_NAME_KEY: &str = "name";
const SERVER_GIVEN_NAME_KEY: &str = "given_name";
const SERVER_LOCALE_KEY: &str = "locale";
const SERVER_PICTURE_URL_KEY: &str = "picture";
const SERVER_ACCOUNT_CAPABILITIES_LIST_KEY: &str = "accountCapabilities";
const SERVER_ACCOUNT_CAPABILITY_NAME_KEY: &str = "name";
const SERVER_ACCOUNT_CAPABILITY_BOOLEAN_VALUE_KEY: &str = "booleanValue";

// Keys used in the serialized form stored on disk.
const LOCAL_ACCOUNT_EMAIL_KEY: &str = "email";
const LOCAL_ACCOUNT_GAIA_KEY: &str = "gaia";
const LOCAL_ACCOUNT_HOSTED_DOMAIN_KEY: &str = "hd";
const LOCAL_ACCOUNT_FULL_NAME_KEY: &str = "full_name";
const LOCAL_ACCOUNT_GIVEN_NAME_KEY: &str = "given_name";
const LOCAL_ACCOUNT_LOCALE_KEY: &str = "locale";
const LOCAL_ACCOUNT_PICTURE_URL_KEY: &str = "picture_url";
const LOCAL_ACCOUNT_CHILD_ATTRIBUTE_KEY: &str = "is_supervised_child";
const LOCAL_ADVANCED_PROTECTION_ACCOUNT_STATUS_KEY: &str = "is_under_advanced_protection";
const LOCAL_ACCOUNT_ACCESS_POINT: &str = "access_point";
const LOCAL_ACCOUNT_CAPABILITIES_KEY: &str = "accountcapabilities";

/// `ParseTribool`: an integer that is not a known tribool value gives unknown.
fn parse_tribool(int_value: Option<i32>) -> Tribool {
    match int_value {
        None => Tribool::Unknown,
        Some(value) if value == Tribool::True as i32 => Tribool::True,
        Some(value) if value == Tribool::False as i32 => Tribool::False,
        Some(value) if value == Tribool::Unknown as i32 => Tribool::Unknown,
        // `DVLOG(1)`: the unexpected value is not logged.
        Some(_) => Tribool::Unknown,
    }
}

/// `dict.FindString(key)`: only a string value is found.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    match dict.get(key) {
        Some(Value::String(value)) => Some(value.as_str()),
        _ => None,
    }
}

/// `FindStringIfNonEmpty`: a string that is not empty, else `None`.
fn find_string_if_non_empty<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    find_string(dict, key).filter(|value| !value.is_empty())
}

/// `dict.FindInt(key)`: only an integer value is found.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    dict.get(key).and_then(Value::as_int)
}

/// `dict.FindBool(key)`: only a boolean value is found.
fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key).and_then(Value::as_bool)
}

/// `dict.FindList(key)`.
fn find_list<'a>(dict: &'a Dict, key: &str) -> Option<&'a List> {
    match dict.get(key) {
        Some(Value::List(list)) => Some(list),
        _ => None,
    }
}

/// `dict.FindDict(key)`.
fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    match dict.get(key) {
        Some(Value::Dict(inner)) => Some(inner),
        _ => None,
    }
}

/// `AccountInfoFromUserInfo`: builds an `AccountInfo` from the user info of
/// the Gaia servers, or `None` when the Gaia ID or the email is missing or
/// empty.
pub fn account_info_from_user_info(
    user_info: &Dict,
    features: &FeatureList,
) -> Option<AccountInfo<AccountCapabilities>> {
    // Both the Gaia ID and the email are required. The Gaia ID may come in
    // the `sub` property instead, depending on the endpoint.
    let gaia_id_value = match find_string_if_non_empty(user_info, SERVER_GAIA_ID_KEY) {
        Some(value) => value,
        None => find_string_if_non_empty(user_info, SERVER_SUB_KEY)?,
    };
    let email_value = find_string_if_non_empty(user_info, SERVER_EMAIL_KEY)?;

    let mut builder = AccountInfoBuilder::new(&GaiaId::new(gaia_id_value.to_owned()), email_value);

    // These fields stay unknown in `AccountInfo` when they are missing or empty.
    if let Some(full_name) = find_string_if_non_empty(user_info, SERVER_FULL_NAME_KEY) {
        builder = builder.set_full_name(full_name);
    }
    if let Some(given_name) = find_string_if_non_empty(user_info, SERVER_GIVEN_NAME_KEY) {
        builder = builder.set_given_name(given_name);
    }
    if let Some(locale) = find_string_if_non_empty(user_info, SERVER_LOCALE_KEY) {
        builder = builder.set_locale(locale);
    }

    // These fields are set to "empty" in `AccountInfo` when they are missing.
    builder =
        builder.set_hosted_domain(find_string(user_info, SERVER_HOSTED_DOMAIN_KEY).unwrap_or(""));
    builder = builder.set_avatar_url(find_string(user_info, SERVER_PICTURE_URL_KEY).unwrap_or(""));

    Some(builder.build(features))
}

/// `AccountCapabilitiesFromServerResponse`: the capabilities that the server
/// sent, if the list is there. Only the capabilities that Chrome supports are
/// kept, and the first entry of a name wins.
///
/// An entry that is not a dictionary rejects the whole response with `None`,
/// so the response data never causes a panic.
pub fn account_capabilities_from_server_response(
    account_capabilities: &Dict,
) -> Option<AccountCapabilities> {
    let list = find_list(account_capabilities, SERVER_ACCOUNT_CAPABILITIES_LIST_KEY)?;

    let mut capabilities_map: BTreeMap<String, bool> = BTreeMap::new();
    for capability_value in list {
        let Value::Dict(capability) = capability_value else {
            return None;
        };
        // The name is a required field.
        let name = find_string(capability, SERVER_ACCOUNT_CAPABILITY_NAME_KEY)?;

        // Only a capability with a boolean value is kept.
        let Some(boolean_value) =
            find_bool(capability, SERVER_ACCOUNT_CAPABILITY_BOOLEAN_VALUE_KEY)
        else {
            continue;
        };

        // Keep the capability only if Chrome supports it. `flat_map::insert`
        // does not replace an existing key.
        if supported_account_capability_names().contains(&name) {
            capabilities_map
                .entry(name.to_owned())
                .or_insert(boolean_value);
        }
    }

    Some(AccountCapabilities::from(capabilities_map))
}

/// `SerializeAccountCapabilities`: the fetched state of each supported
/// capability, as an integer tribool.
pub fn serialize_account_capabilities(account_capabilities: &AccountCapabilities) -> Dict {
    let mut dict = Dict::new();
    for name in supported_account_capability_names() {
        let capability_state = account_capabilities.get_fetched_capability_by_name(name);
        dict.insert(name.to_owned(), Value::Int(capability_state as i32));
    }
    dict
}

/// `DeserializeAccountCapabilities`: rebuilds the capabilities from the dict
/// of [`serialize_account_capabilities`] and the dict of
/// [`serialize_account_capability_overrides`].
pub fn deserialize_account_capabilities(
    capabilities_dict: &Dict,
    overrides_dict: &Dict,
) -> AccountCapabilities {
    let mut capabilities_map: BTreeMap<String, bool> = BTreeMap::new();
    for name in supported_account_capability_names() {
        let state = parse_tribool(find_int(capabilities_dict, name));
        if state != Tribool::Unknown {
            capabilities_map.insert(name.to_owned(), state == Tribool::True);
        }
    }
    let mut account_capabilities = AccountCapabilities::from(capabilities_map);

    // An override that is not an integer is stored as unknown.
    for (name, value) in overrides_dict {
        let state = parse_tribool(value.as_int());
        account_capabilities.set_capability_override(name, Some(state));
    }

    account_capabilities
}

/// `SerializeAccountCapabilityOverrides`.
pub fn serialize_account_capability_overrides(account_capabilities: &AccountCapabilities) -> Dict {
    let mut dict = Dict::new();
    for (name, value) in account_capabilities.get_capability_overrides() {
        dict.insert(name.clone(), Value::Int(*value as i32));
    }
    dict
}

/// `SerializeAccountInfo`: the dict that is stored on disk.
pub fn serialize_account_info(account_info: &AccountInfo<AccountCapabilities>) -> Dict {
    // A hosted domain or picture URL that is unknown is stored as empty. A
    // known "no value" is stored as its sentinel, so that it is not read as
    // unknown.
    let hosted_domain_to_set = match account_info.get_hosted_domain() {
        Some("") => NO_HOSTED_DOMAIN_FOUND.to_owned(),
        Some(hosted_domain) => hosted_domain.to_owned(),
        None => String::new(),
    };
    let avatar_url_to_set = match account_info.get_avatar_url() {
        Some("") => NO_PICTURE_URL_FOUND.to_owned(),
        Some(avatar_url) => avatar_url.to_owned(),
        None => String::new(),
    };

    let mut result = Dict::new();
    result.insert(
        ACCOUNT_ID_KEY.to_owned(),
        Value::String(account_info.get_account_id().to_string()),
    );
    result.insert(
        LOCAL_ACCOUNT_EMAIL_KEY.to_owned(),
        Value::String(account_info.get_email().to_owned()),
    );
    result.insert(
        LOCAL_ACCOUNT_GAIA_KEY.to_owned(),
        Value::String(account_info.get_gaia_id().to_string()),
    );
    result.insert(
        LOCAL_ACCOUNT_HOSTED_DOMAIN_KEY.to_owned(),
        Value::String(hosted_domain_to_set),
    );
    result.insert(
        LOCAL_ACCOUNT_FULL_NAME_KEY.to_owned(),
        Value::String(account_info.get_full_name().unwrap_or("").to_owned()),
    );
    result.insert(
        LOCAL_ACCOUNT_GIVEN_NAME_KEY.to_owned(),
        Value::String(account_info.get_given_name().unwrap_or("").to_owned()),
    );
    result.insert(
        LOCAL_ACCOUNT_LOCALE_KEY.to_owned(),
        Value::String(account_info.get_locale().unwrap_or("").to_owned()),
    );
    result.insert(
        LOCAL_ACCOUNT_PICTURE_URL_KEY.to_owned(),
        Value::String(avatar_url_to_set),
    );
    result.insert(
        LOCAL_ACCOUNT_CHILD_ATTRIBUTE_KEY.to_owned(),
        Value::Int(account_info.is_child_account() as i32),
    );
    result.insert(
        LOCAL_ADVANCED_PROTECTION_ACCOUNT_STATUS_KEY.to_owned(),
        Value::Bool(account_info.is_under_advanced_protection()),
    );
    result.insert(
        LAST_DOWNLOADED_IMAGE_URL_WITH_SIZE_KEY.to_owned(),
        Value::String(
            account_info
                .get_last_downloaded_avatar_url_with_size()
                .unwrap_or("")
                .to_owned(),
        ),
    );
    result.insert(
        LOCAL_ACCOUNT_CAPABILITIES_KEY.to_owned(),
        Value::Dict(serialize_account_capabilities(
            account_info.get_account_capabilities(),
        )),
    );
    result.insert(
        ACCOUNT_CAPABILITY_OVERRIDES_KEY.to_owned(),
        Value::Dict(serialize_account_capability_overrides(
            account_info.get_account_capabilities(),
        )),
    );
    if let Some(access_point) = account_info.get_last_authentication_access_point() {
        result.insert(
            LOCAL_ACCOUNT_ACCESS_POINT.to_owned(),
            Value::Int(access_point as i32),
        );
    }
    result
}

/// `DeserializeAccountInfo` on the Linux side. Returns `None` if the
/// dictionary is not valid.
///
/// The Gaia ID is required. The account ID is required until
/// `GaiaAccountIdEnforcement` is enabled.
pub fn deserialize_account_info(
    dict: &Dict,
    features: &FeatureList,
) -> Option<AccountInfo<AccountCapabilities>> {
    deserialize_account_info_impl(dict, features, false)
}

/// `DeserializeAccountInfo` on the ChromeOS side. The Gaia ID may be empty,
/// unless `GaiaAccountIdEnforcement` is enabled.
pub fn deserialize_account_info_for_chromeos(
    dict: &Dict,
    features: &FeatureList,
) -> Option<AccountInfo<AccountCapabilities>> {
    deserialize_account_info_impl(dict, features, true)
}

fn deserialize_account_info_impl(
    dict: &Dict,
    features: &FeatureList,
    is_chromeos: bool,
) -> Option<AccountInfo<AccountCapabilities>> {
    let account_id = find_string_if_non_empty(dict, ACCOUNT_ID_KEY);
    // Without an email, `AccountInfo` cannot be built.
    let email = find_string_if_non_empty(dict, LOCAL_ACCOUNT_EMAIL_KEY)?;

    let enforcement = features.is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT);
    if !enforcement && account_id.is_none() {
        // Before `GaiaAccountIdEnforcement`, the account ID is required.
        return None;
    }

    let gaia_id = find_string_if_non_empty(dict, LOCAL_ACCOUNT_GAIA_KEY);
    let mut builder = if is_chromeos {
        if enforcement && gaia_id.is_none() {
            return None;
        }
        AccountInfoBuilder::create_with_possibly_empty_gaia_id(
            &GaiaId::new(gaia_id.unwrap_or("").to_owned()),
            email,
            features,
        )
    } else {
        // The Gaia ID is required on all platforms except ChromeOS.
        let gaia_id = gaia_id?;
        AccountInfoBuilder::new(&GaiaId::new(gaia_id.to_owned()), email)
    };
    if !enforcement {
        if let Some(account_id) = account_id {
            builder = builder.set_account_id(&CoreAccountId::from_string(account_id));
        }
    }

    if let Some(hosted_domain) = find_string_if_non_empty(dict, LOCAL_ACCOUNT_HOSTED_DOMAIN_KEY) {
        builder = builder.set_hosted_domain(hosted_domain);
    }
    if let Some(full_name) = find_string_if_non_empty(dict, LOCAL_ACCOUNT_FULL_NAME_KEY) {
        builder = builder.set_full_name(full_name);
    }
    if let Some(given_name) = find_string_if_non_empty(dict, LOCAL_ACCOUNT_GIVEN_NAME_KEY) {
        builder = builder.set_given_name(given_name);
    }
    if let Some(locale) = find_string_if_non_empty(dict, LOCAL_ACCOUNT_LOCALE_KEY) {
        builder = builder.set_locale(locale);
    }
    if let Some(picture_url) = find_string_if_non_empty(dict, LOCAL_ACCOUNT_PICTURE_URL_KEY) {
        builder = builder.set_avatar_url(picture_url);
    }
    if let Some(last_downloaded) =
        find_string_if_non_empty(dict, LAST_DOWNLOADED_IMAGE_URL_WITH_SIZE_KEY)
    {
        builder = builder.set_last_downloaded_avatar_url_with_size(last_downloaded);
    }
    if let Some(is_under_advanced_protection) =
        find_bool(dict, LOCAL_ADVANCED_PROTECTION_ACCOUNT_STATUS_KEY)
    {
        builder = builder.set_is_under_advanced_protection(is_under_advanced_protection);
    }
    if let Some(access_point_value) = find_int(dict, LOCAL_ACCOUNT_ACCESS_POINT) {
        if let Some(access_point) = access_point_from_int(access_point_value) {
            builder = builder.set_last_authentication_access_point(access_point);
        }
    }
    builder = builder.set_is_child_account(parse_tribool(find_int(
        dict,
        LOCAL_ACCOUNT_CHILD_ATTRIBUTE_KEY,
    )));
    if let Some(capabilities) = find_dict(dict, LOCAL_ACCOUNT_CAPABILITIES_KEY) {
        let overrides = find_dict(dict, ACCOUNT_CAPABILITY_OVERRIDES_KEY);
        let default_overrides = Dict::new();
        builder = builder.update_account_capabilities_with(&deserialize_account_capabilities(
            capabilities,
            overrides.unwrap_or(&default_overrides),
        ));
    }
    Some(builder.build(features))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use components_signin_s1::account_capabilities_constants::{
        CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME as CAN_FETCH_FAMILY_MEMBER_INFO,
        CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME as CAN_SHOW_HISTORY,
        IS_SUBJECT_TO_PARENTAL_CONTROLS_CAPABILITY_NAME as IS_SUBJECT_TO_PARENTAL_CONTROLS,
    };
    use components_signin_s2::signin_metrics::AccessPoint;

    use super::*;

    /// A capabilities value with the given server values and no overrides.
    fn caps(entries: &[(&str, bool)]) -> AccountCapabilities {
        let map: BTreeMap<String, bool> = entries
            .iter()
            .map(|(name, value)| ((*name).to_owned(), *value))
            .collect();
        AccountCapabilities::from(map)
    }

    /// A dictionary from the pairs of keys and values.
    fn dict(entries: &[(&str, Value)]) -> Dict {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect()
    }

    /// The `base::DictValue` of the user info from the Gaia servers.
    fn user_info(entries: &[(&str, &str)]) -> Dict {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), Value::from(*value)))
            .collect()
    }

    /// The features with `GaiaAccountIdEnforcement` disabled.
    fn without_enforcement() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT, false);
        features
    }

    fn gaia(value: &str) -> GaiaId {
        GaiaId::new(value.to_owned())
    }

    fn capabilities_list(capabilities: &[(&str, bool)]) -> Dict {
        let list: Vec<Value> = capabilities
            .iter()
            .map(|(name, value)| {
                Value::from(dict(&[
                    ("name", Value::from(*name)),
                    ("booleanValue", Value::from(*value)),
                ]))
            })
            .collect();
        dict(&[("accountCapabilities", Value::from(list))])
    }

    fn full_user_info() -> Dict {
        user_info(&[
            ("email", "user@example.com"),
            ("id", "gaia_id_user_example_com"),
            ("hd", "example.com"),
            ("name", "full name"),
            ("given_name", "given name"),
            ("locale", "locale"),
            ("picture", "https://example.com/picture/user"),
        ])
    }

    #[test]
    fn from_user_info() {
        let info = account_info_from_user_info(&full_user_info(), &FeatureList::default())
            .expect("valid user info");
        assert_eq!(info.get_email(), "user@example.com");
        assert_eq!(info.get_gaia_id().as_str(), "gaia_id_user_example_com");
        assert_eq!(info.get_hosted_domain(), Some("example.com"));
        assert_eq!(info.get_full_name(), Some("full name"));
        assert_eq!(info.get_given_name(), Some("given name"));
        assert_eq!(info.get_locale(), Some("locale"));
        assert_eq!(
            info.get_avatar_url(),
            Some("https://example.com/picture/user")
        );
    }

    #[test]
    fn from_user_info_with_sub() {
        let mut user = full_user_info();
        user.remove("id");
        user.insert("sub".to_owned(), Value::from("gaia_id_user_example_com"));
        let info =
            account_info_from_user_info(&user, &FeatureList::default()).expect("valid user info");
        assert_eq!(info.get_gaia_id().as_str(), "gaia_id_user_example_com");
        assert_eq!(info.get_hosted_domain(), Some("example.com"));
    }

    #[test]
    fn from_user_info_with_id_and_sub() {
        let mut user = full_user_info();
        user.insert("sub".to_owned(), Value::from("gaia_sub_user_example_com"));
        let info =
            account_info_from_user_info(&user, &FeatureList::default()).expect("valid user info");
        // The `id` wins over the `sub`.
        assert_eq!(info.get_gaia_id().as_str(), "gaia_id_user_example_com");
    }

    #[test]
    fn from_user_info_empty_values() {
        let user = user_info(&[
            ("email", "user@example.com"),
            ("id", "gaia_id_user_example_com"),
            ("hd", ""),
            ("name", ""),
            ("given_name", ""),
            ("locale", ""),
            ("picture", ""),
        ]);
        let info =
            account_info_from_user_info(&user, &FeatureList::default()).expect("valid user info");
        assert_eq!(info.get_email(), "user@example.com");
        assert_eq!(info.get_gaia_id().as_str(), "gaia_id_user_example_com");
        assert_eq!(info.get_hosted_domain(), Some(""));
        assert_eq!(info.get_full_name(), None);
        assert_eq!(info.get_given_name(), None);
        assert_eq!(info.get_locale(), None);
        assert_eq!(info.get_avatar_url(), Some(""));
    }

    #[test]
    fn from_user_info_no_hosted_domain() {
        let mut user = full_user_info();
        user.remove("hd");
        let info =
            account_info_from_user_info(&user, &FeatureList::default()).expect("valid user info");
        assert_eq!(info.get_hosted_domain(), Some(""));
    }

    #[test]
    fn from_user_info_no_picture_url() {
        let mut user = full_user_info();
        user.remove("picture");
        let info =
            account_info_from_user_info(&user, &FeatureList::default()).expect("valid user info");
        assert_eq!(info.get_avatar_url(), Some(""));
    }

    #[test]
    fn from_user_info_no_email() {
        let mut user = full_user_info();
        user.remove("email");
        assert!(account_info_from_user_info(&user, &FeatureList::default()).is_none());
    }

    #[test]
    fn from_user_info_empty_email() {
        let mut user = full_user_info();
        user.insert("email".to_owned(), Value::from(""));
        assert!(account_info_from_user_info(&user, &FeatureList::default()).is_none());
    }

    #[test]
    fn from_user_info_no_gaia_id() {
        let mut user = full_user_info();
        user.remove("id");
        assert!(account_info_from_user_info(&user, &FeatureList::default()).is_none());
    }

    #[test]
    fn from_user_info_empty_gaia_id() {
        let mut user = full_user_info();
        user.insert("id".to_owned(), Value::from(""));
        assert!(account_info_from_user_info(&user, &FeatureList::default()).is_none());
    }

    #[test]
    fn server_response_gives_capabilities() {
        let response = capabilities_list(&[(CAN_SHOW_HISTORY, true)]);
        let capabilities =
            account_capabilities_from_server_response(&response).expect("has the list");
        assert_eq!(
            capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
            Tribool::True
        );
    }

    #[test]
    fn server_response_empty_list() {
        let response = capabilities_list(&[]);
        let capabilities =
            account_capabilities_from_server_response(&response).expect("has the list");
        assert_eq!(
            capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
            Tribool::Unknown
        );
    }

    #[test]
    fn server_response_several_capabilities() {
        let response = capabilities_list(&[("testcapability", true), (CAN_SHOW_HISTORY, false)]);
        let capabilities =
            account_capabilities_from_server_response(&response).expect("has the list");
        assert_eq!(
            capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
            Tribool::False
        );
    }

    #[test]
    fn server_response_non_boolean_value() {
        let response = dict(&[(
            "accountCapabilities",
            Value::from(vec![Value::from(dict(&[
                ("name", Value::from(CAN_SHOW_HISTORY)),
                ("intValue", Value::from(42)),
            ]))]),
        )]);
        let capabilities =
            account_capabilities_from_server_response(&response).expect("has the list");
        assert_eq!(
            capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
            Tribool::Unknown
        );
    }

    #[test]
    fn server_response_does_not_contain_list() {
        let response = dict(&[("accountCapabilities", Value::from(Dict::new()))]);
        assert!(account_capabilities_from_server_response(&response).is_none());
    }

    #[test]
    fn server_response_name_not_found() {
        let response = dict(&[(
            "accountCapabilities",
            Value::from(vec![Value::from(dict(&[(
                "booleanValue",
                Value::from(true),
            )]))]),
        )]);
        assert!(account_capabilities_from_server_response(&response).is_none());
    }

    #[test]
    fn serialize_and_deserialize_account_capabilities() {
        let capabilities = caps(&[
            (IS_SUBJECT_TO_PARENTAL_CONTROLS, true),
            (CAN_SHOW_HISTORY, false),
        ]);
        let serialized = serialize_account_capabilities(&capabilities);
        let deserialized = deserialize_account_capabilities(&serialized, &Dict::new());
        assert_eq!(
            deserialized.is_subject_to_parental_controls(),
            Tribool::True
        );
        assert_eq!(
            deserialized.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
            Tribool::False
        );
        assert_eq!(
            deserialized.can_fetch_family_member_info(),
            Tribool::Unknown
        );
    }

    #[test]
    fn deserialize_account_capabilities_empty() {
        let capabilities = deserialize_account_capabilities(&Dict::new(), &Dict::new());
        assert!(!capabilities.are_any_capabilities_known());
    }

    #[test]
    fn deserialize_account_capabilities_unknown_capability() {
        let stored = dict(&[("unknown_capability", Value::from(1))]);
        let capabilities = deserialize_account_capabilities(&stored, &Dict::new());
        assert!(!capabilities.are_any_capabilities_known());
    }

    #[test]
    fn deserialize_account_capabilities_format_stability() {
        let stored = dict(&[
            ("accountcapabilities/guydolldmfya", Value::from(0)),
            ("accountcapabilities/gi2tklldmfya", Value::from(1)),
        ]);
        let capabilities = deserialize_account_capabilities(&stored, &Dict::new());
        assert_eq!(
            capabilities.is_subject_to_parental_controls(),
            Tribool::False
        );
        assert_eq!(
            capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
            Tribool::True
        );
        assert_eq!(
            capabilities.can_fetch_family_member_info(),
            Tribool::Unknown
        );
    }

    #[test]
    fn serialize_and_deserialize_account_info() {
        let capabilities = caps(&[
            (IS_SUBJECT_TO_PARENTAL_CONTROLS, true),
            (CAN_SHOW_HISTORY, false),
        ]);
        let features = FeatureList::default();
        let account_info = AccountInfoBuilder::new(&gaia("test_gaia_id"), "test_email@example.com")
            .set_account_id(&CoreAccountId::from_string("test_account_id"))
            .set_is_under_advanced_protection(true)
            .set_full_name("Test Full Name")
            .set_given_name("Test Given Name")
            .set_hosted_domain("example.com")
            .set_locale("en-US")
            .set_avatar_url("https://example.com/picture.jpg")
            .set_is_child_account(Tribool::True)
            .set_last_downloaded_avatar_url_with_size("https://example.com/picture_with_size.jpg")
            .set_last_authentication_access_point(AccessPoint::ProfileMenuPrimaryButton)
            .update_account_capabilities_with(&capabilities)
            .build(&features);

        let serialized = serialize_account_info(&account_info);
        let deserialized =
            deserialize_account_info(&serialized, &features).expect("valid dictionary");

        assert_eq!(account_info.get_account_id(), deserialized.get_account_id());
        assert_eq!(account_info.get_gaia_id(), deserialized.get_gaia_id());
        assert_eq!(account_info.get_email(), deserialized.get_email());
        assert_eq!(
            account_info.is_under_advanced_protection(),
            deserialized.is_under_advanced_protection()
        );
        assert_eq!(account_info.get_full_name(), deserialized.get_full_name());
        assert_eq!(account_info.get_given_name(), deserialized.get_given_name());
        assert_eq!(
            account_info.get_hosted_domain(),
            deserialized.get_hosted_domain()
        );
        assert_eq!(account_info.get_locale(), deserialized.get_locale());
        assert_eq!(account_info.get_avatar_url(), deserialized.get_avatar_url());
        assert_eq!(
            account_info.is_child_account(),
            deserialized.is_child_account()
        );
        assert_eq!(
            account_info.get_last_downloaded_avatar_url_with_size(),
            deserialized.get_last_downloaded_avatar_url_with_size()
        );
        assert_eq!(
            account_info.get_last_authentication_access_point(),
            deserialized.get_last_authentication_access_point()
        );
        let deserialized_caps = deserialized.get_account_capabilities();
        assert_eq!(
            deserialized_caps.can_fetch_family_member_info(),
            Tribool::Unknown
        );
        assert_eq!(
            deserialized_caps.is_subject_to_parental_controls(),
            Tribool::True
        );
        assert_eq!(
            deserialized_caps.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
            Tribool::False
        );
    }

    #[test]
    fn deserialize_account_info_format_stability() {
        let stored = dict(&[
            ("access_point", Value::from(31)),
            ("account_id", Value::from("test_account_id")),
            (
                "accountcapabilities",
                Value::from(dict(&[
                    ("accountcapabilities/guydolldmfya", Value::from(0)),
                    ("accountcapabilities/gi2tklldmfya", Value::from(1)),
                ])),
            ),
            ("email", Value::from("test@example.com")),
            ("full_name", Value::from("Test Name")),
            ("gaia", Value::from("test_gaia_id")),
            ("given_name", Value::from("Test")),
            ("hd", Value::from("example.com")),
            ("is_supervised_child", Value::from(0)),
            ("is_under_advanced_protection", Value::from(false)),
            (
                "last_downloaded_image_url_with_size",
                Value::from("https://example.com/a/my_pic=s256-c-ns"),
            ),
            ("locale", Value::from("en")),
            (
                "picture_url",
                Value::from("https://example.com/a/my_pic=s96-c"),
            ),
        ]);
        let features = FeatureList::default();
        let info = deserialize_account_info(&stored, &features).expect("valid dictionary");
        assert_eq!(info.get_gaia_id(), &gaia("test_gaia_id"));
        assert_eq!(info.get_email(), "test@example.com");
        // The builder derives the account ID from the Gaia ID.
        assert_eq!(
            info.get_account_id(),
            &CoreAccountId::from_gaia_id(&gaia("test_gaia_id"))
        );
        assert!(!info.is_under_advanced_protection());
        assert_eq!(info.get_full_name(), Some("Test Name"));
        assert_eq!(info.get_given_name(), Some("Test"));
        assert_eq!(info.get_hosted_domain(), Some("example.com"));
        assert_eq!(info.is_child_account(), Tribool::False);
        assert_eq!(
            info.get_last_downloaded_avatar_url_with_size(),
            Some("https://example.com/a/my_pic=s256-c-ns")
        );
        assert_eq!(
            info.get_avatar_url(),
            Some("https://example.com/a/my_pic=s96-c")
        );
        assert_eq!(info.get_locale(), Some("en"));
        let caps = info.get_account_capabilities();
        assert_eq!(caps.is_subject_to_parental_controls(), Tribool::False);
        assert_eq!(
            caps.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
            Tribool::True
        );
        assert_eq!(caps.can_fetch_family_member_info(), Tribool::Unknown);
        assert_eq!(
            info.get_last_authentication_access_point(),
            Some(AccessPoint::WebSignin)
        );
    }

    #[test]
    fn deserialize_account_info_minimal() {
        let stored = dict(&[
            ("account_id", Value::from("test_account_id")),
            ("gaia", Value::from("gaia_id")),
            ("email", Value::from("test@example.org")),
        ]);
        let info =
            deserialize_account_info(&stored, &FeatureList::default()).expect("valid dictionary");
        assert_eq!(info.get_gaia_id(), &gaia("gaia_id"));
        assert_eq!(info.get_email(), "test@example.org");
        assert_eq!(
            info.get_account_id(),
            &CoreAccountId::from_gaia_id(&gaia("gaia_id"))
        );
        // All other fields are unknown.
        assert_eq!(info.get_full_name(), None);
        assert!(!info.get_account_capabilities().are_any_capabilities_known());
        assert_eq!(info.get_last_authentication_access_point(), None);
    }

    #[test]
    fn deserialize_account_info_empty_dict() {
        assert!(deserialize_account_info(&Dict::new(), &FeatureList::default()).is_none());
    }

    #[test]
    fn deserialize_account_info_no_account_id_without_enforcement() {
        let stored = dict(&[
            ("account_id", Value::from("")),
            ("gaia", Value::from("gaia_id")),
            ("email", Value::from("test@example.org")),
        ]);
        assert!(deserialize_account_info(&stored, &without_enforcement()).is_none());
    }

    #[test]
    fn deserialize_account_info_no_account_id() {
        let stored = dict(&[
            ("account_id", Value::from("")),
            ("gaia", Value::from("gaia_id")),
            ("email", Value::from("test@example.org")),
        ]);
        let info =
            deserialize_account_info(&stored, &FeatureList::default()).expect("valid dictionary");
        assert_eq!(info.get_gaia_id(), &gaia("gaia_id"));
        assert_eq!(info.get_email(), "test@example.org");
    }

    #[test]
    fn deserialize_account_info_no_gaia_without_enforcement() {
        let stored = dict(&[
            ("account_id", Value::from("test_account_id")),
            ("gaia", Value::from("")),
            ("email", Value::from("test@example.org")),
        ]);
        // The Linux side needs the Gaia ID. The ChromeOS side accepts it empty.
        assert!(deserialize_account_info(&stored, &without_enforcement()).is_none());
        let info = deserialize_account_info_for_chromeos(&stored, &without_enforcement())
            .expect("ChromeOS accepts an empty Gaia ID");
        assert_eq!(info.get_gaia_id(), &gaia(""));
        assert_eq!(info.get_email(), "test@example.org");
        assert_eq!(
            info.get_account_id(),
            &CoreAccountId::from_string("test_account_id")
        );
    }

    #[test]
    fn deserialize_account_info_no_gaia() {
        let stored = dict(&[
            ("account_id", Value::from("test_account_id")),
            ("gaia", Value::from("")),
            ("email", Value::from("test@example.org")),
        ]);
        assert!(deserialize_account_info(&stored, &FeatureList::default()).is_none());
        assert!(deserialize_account_info_for_chromeos(&stored, &FeatureList::default()).is_none());
    }

    #[test]
    fn deserialize_account_info_no_email() {
        let stored = dict(&[
            ("account_id", Value::from("test_account_id")),
            ("gaia", Value::from("gaia_id")),
            ("email", Value::from("")),
        ]);
        assert!(deserialize_account_info(&stored, &FeatureList::default()).is_none());
    }

    #[test]
    fn deserialize_account_info_empty_string_values() {
        // Empty strings in the dictionary are ignored.
        let stored = dict(&[
            ("account_id", Value::from("test_account_id")),
            ("gaia", Value::from("gaia_id")),
            ("email", Value::from("test@example.org")),
            ("full_name", Value::from("")),
            ("given_name", Value::from("")),
            ("locale", Value::from("")),
            ("last_downloaded_image_url_with_size", Value::from("")),
            ("hd", Value::from("")),
            ("picture_url", Value::from("")),
        ]);
        let info =
            deserialize_account_info(&stored, &FeatureList::default()).expect("valid dictionary");
        assert_eq!(info.get_gaia_id(), &gaia("gaia_id"));
        assert_eq!(info.get_email(), "test@example.org");
        assert_eq!(info.get_full_name(), None);
        assert_eq!(info.get_given_name(), None);
        assert_eq!(info.get_locale(), None);
        assert_eq!(info.get_last_downloaded_avatar_url_with_size(), None);
        assert_eq!(info.get_hosted_domain(), None);
        assert_eq!(info.get_avatar_url(), None);
    }

    #[test]
    fn deserialize_account_info_sentinel_values() {
        let stored = dict(&[
            ("account_id", Value::from("test_account_id")),
            ("gaia", Value::from("gaia_id")),
            ("email", Value::from("test@example.org")),
            ("hd", Value::from("NO_HOSTED_DOMAIN")),
            ("picture_url", Value::from("NO_PICTURE_URL")),
        ]);
        let info =
            deserialize_account_info(&stored, &FeatureList::default()).expect("valid dictionary");
        assert_eq!(info.get_gaia_id(), &gaia("gaia_id"));
        assert_eq!(info.get_email(), "test@example.org");
        assert_eq!(info.get_hosted_domain(), Some(""));
        assert_eq!(info.get_avatar_url(), Some(""));
    }

    #[test]
    fn deserialize_account_info_invalid_access_point() {
        // An access point that is no longer listed is ignored.
        let deprecated_access_point = 1;
        let stored = dict(&[
            ("account_id", Value::from("test_account_id")),
            ("gaia", Value::from("gaia_id")),
            ("email", Value::from("test@example.org")),
            ("access_point", Value::from(deprecated_access_point)),
        ]);
        let info =
            deserialize_account_info(&stored, &FeatureList::default()).expect("valid dictionary");
        assert_eq!(info.get_gaia_id(), &gaia("gaia_id"));
        assert_eq!(info.get_email(), "test@example.org");
        assert_eq!(
            info.get_account_id(),
            &CoreAccountId::from_gaia_id(&gaia("gaia_id"))
        );
        assert_eq!(info.get_last_authentication_access_point(), None);
    }

    #[test]
    fn serialize_and_deserialize_account_capability_overrides() {
        let mut capabilities = AccountCapabilities::default();
        capabilities.set_capability_override(CAN_SHOW_HISTORY, Some(Tribool::True));
        capabilities.set_capability_override(CAN_FETCH_FAMILY_MEMBER_INFO, Some(Tribool::False));

        let overrides = serialize_account_capability_overrides(&capabilities);
        assert_eq!(
            overrides.get(CAN_SHOW_HISTORY),
            Some(&Value::Int(Tribool::True as i32))
        );
        assert_eq!(
            overrides.get(CAN_FETCH_FAMILY_MEMBER_INFO),
            Some(&Value::Int(Tribool::False as i32))
        );

        let capabilities_dict = serialize_account_capabilities(&capabilities);
        let deserialized = deserialize_account_capabilities(&capabilities_dict, &overrides);
        // The overrides are private in the C++, so check the round trip.
        let reserialized = serialize_account_capability_overrides(&deserialized);
        assert_eq!(overrides, reserialized);
    }

    #[test]
    fn serialize_and_deserialize_account_info_with_capability_overrides() {
        let mut capabilities = AccountCapabilities::default();
        capabilities.set_capability_override(CAN_SHOW_HISTORY, Some(Tribool::True));
        capabilities.set_capability_override(CAN_FETCH_FAMILY_MEMBER_INFO, Some(Tribool::False));
        let features = FeatureList::default();
        let account_info = AccountInfoBuilder::new(&gaia("test_gaia_id"), "test_email@example.com")
            .set_account_id(&CoreAccountId::from_string("test_account_id"))
            .update_account_capabilities_with(&capabilities)
            .build(&features);

        let stored = serialize_account_info(&account_info);
        let overrides = match stored.get(ACCOUNT_CAPABILITY_OVERRIDES_KEY) {
            Some(Value::Dict(overrides)) => overrides.clone(),
            other => panic!("the overrides are a dictionary, not {other:?}"),
        };
        assert_eq!(
            overrides.get(CAN_SHOW_HISTORY),
            Some(&Value::Int(Tribool::True as i32))
        );
        assert_eq!(
            overrides.get(CAN_FETCH_FAMILY_MEMBER_INFO),
            Some(&Value::Int(Tribool::False as i32))
        );

        let deserialized = deserialize_account_info(&stored, &features).expect("valid dictionary");
        assert_eq!(account_info.get_account_id(), deserialized.get_account_id());
        assert_eq!(account_info.get_gaia_id(), deserialized.get_gaia_id());
        assert_eq!(account_info.get_email(), deserialized.get_email());

        // Round trip through `serialize_account_info`.
        let reserialized = serialize_account_info(&deserialized);
        assert_eq!(
            reserialized.get(ACCOUNT_CAPABILITY_OVERRIDES_KEY),
            Some(&Value::Dict(overrides))
        );
    }

    #[test]
    fn deserialize_account_info_format_stability_with_overrides() {
        let stored = dict(&[
            ("access_point", Value::from(31)),
            ("account_id", Value::from("test_account_id")),
            (
                "accountcapabilities",
                Value::from(dict(&[
                    ("accountcapabilities/guydolldmfya", Value::from(0)),
                    ("accountcapabilities/gi2tklldmfya", Value::from(1)),
                ])),
            ),
            (
                "accountcapability_overrides",
                Value::from(dict(&[
                    ("accountcapabilities/guydolldmfya", Value::from(1)),
                    ("accountcapabilities/gi2tklldmfya", Value::from(0)),
                ])),
            ),
            ("email", Value::from("test@example.com")),
            ("full_name", Value::from("Test Name")),
            ("gaia", Value::from("test_gaia_id")),
            ("given_name", Value::from("Test")),
            ("hd", Value::from("example.com")),
            ("is_supervised_child", Value::from(0)),
            ("is_under_advanced_protection", Value::from(false)),
            (
                "last_downloaded_image_url_with_size",
                Value::from("https://example.com/a/my_pic=s256-c-ns"),
            ),
            ("locale", Value::from("en")),
            (
                "picture_url",
                Value::from("https://example.com/a/my_pic=s96-c"),
            ),
        ]);
        let info =
            deserialize_account_info(&stored, &FeatureList::default()).expect("valid dictionary");
        assert_eq!(info.get_gaia_id(), &gaia("test_gaia_id"));
        assert_eq!(info.get_email(), "test@example.com");
        assert_eq!(
            info.get_account_id(),
            &CoreAccountId::from_gaia_id(&gaia("test_gaia_id"))
        );
        assert!(!info.is_under_advanced_protection());
        assert_eq!(info.get_full_name(), Some("Test Name"));
        assert_eq!(info.get_given_name(), Some("Test"));
        assert_eq!(info.get_hosted_domain(), Some("example.com"));
        assert_eq!(info.is_child_account(), Tribool::False);
        assert_eq!(
            info.get_last_downloaded_avatar_url_with_size(),
            Some("https://example.com/a/my_pic=s256-c-ns")
        );
        assert_eq!(
            info.get_avatar_url(),
            Some("https://example.com/a/my_pic=s96-c")
        );
        assert_eq!(info.get_locale(), Some("en"));

        // The overrides are read back when serialized again.
        let reserialized = serialize_account_info(&info);
        let overrides = match reserialized.get(ACCOUNT_CAPABILITY_OVERRIDES_KEY) {
            Some(Value::Dict(overrides)) => overrides,
            other => panic!("the overrides are a dictionary, not {other:?}"),
        };
        assert_eq!(
            overrides.get(IS_SUBJECT_TO_PARENTAL_CONTROLS),
            Some(&Value::Int(Tribool::True as i32))
        );
        assert_eq!(
            overrides.get(CAN_SHOW_HISTORY),
            Some(&Value::Int(Tribool::False as i32))
        );
    }
}
