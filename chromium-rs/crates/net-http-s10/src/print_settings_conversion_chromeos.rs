// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/print_settings_conversion_chromeos.{h,cc}`: converts the
//! IPP client info between the mojom struct and the job setting list.

use chromium_base::value::{Dict, List, Value};
use chromium_mojom::printing::mojom::print::{IppClientInfo, IppClientInfo_ClientType};
use printing_s1::print_job_constants::{
    K_SETTING_IPP_CLIENT_NAME, K_SETTING_IPP_CLIENT_PATCHES, K_SETTING_IPP_CLIENT_STRING_VERSION,
    K_SETTING_IPP_CLIENT_TYPE, K_SETTING_IPP_CLIENT_VERSION,
};

/// `GetClientInfoFromDict`. The C++ checks (`.value()`, `CHECK_DEREF`) that the
/// type and the name and string version are present. A missing one makes this
/// return `None` here instead of crashing. A type number that is not an IPP
/// client type also gives `None`: the C++ casts it without checking.
fn get_client_info_from_dict(dict: &Dict) -> Option<IppClientInfo> {
    let client_type = dict.get(K_SETTING_IPP_CLIENT_TYPE)?.as_int()?;
    let client_name = dict.get(K_SETTING_IPP_CLIENT_NAME)?.as_str()?;
    let client_string_version = dict.get(K_SETTING_IPP_CLIENT_STRING_VERSION)?.as_str()?;

    let mut client_info = IppClientInfo {
        client_type: IppClientInfo_ClientType::from_i32(client_type)?,
        client_name: client_name.to_owned(),
        client_string_version: client_string_version.to_owned(),
        ..IppClientInfo::default()
    };
    if let Some(client_patches) = dict
        .get(K_SETTING_IPP_CLIENT_PATCHES)
        .and_then(Value::as_str)
    {
        client_info.client_patches = Some(client_patches.to_owned());
    }
    if let Some(client_version) = dict
        .get(K_SETTING_IPP_CLIENT_VERSION)
        .and_then(Value::as_str)
    {
        client_info.client_version = Some(client_version.to_owned());
    }
    Some(client_info)
}

/// `ConvertClientInfoToJobSetting`.
pub fn convert_client_info_to_job_setting(client_infos: &[IppClientInfo]) -> List {
    let mut client_info_list = List::with_capacity(client_infos.len());
    for client_info in client_infos {
        let mut dict = Dict::new();
        dict.insert(
            K_SETTING_IPP_CLIENT_TYPE.to_owned(),
            Value::Int(client_info.client_type as i32),
        );
        dict.insert(
            K_SETTING_IPP_CLIENT_NAME.to_owned(),
            Value::String(client_info.client_name.clone()),
        );
        dict.insert(
            K_SETTING_IPP_CLIENT_STRING_VERSION.to_owned(),
            Value::String(client_info.client_string_version.clone()),
        );
        if let Some(client_patches) = &client_info.client_patches {
            dict.insert(
                K_SETTING_IPP_CLIENT_PATCHES.to_owned(),
                Value::String(client_patches.clone()),
            );
        }
        if let Some(client_version) = &client_info.client_version {
            dict.insert(
                K_SETTING_IPP_CLIENT_VERSION.to_owned(),
                Value::String(client_version.clone()),
            );
        }
        client_info_list.push(Value::Dict(dict));
    }
    client_info_list
}

/// `ConvertJobSettingToClientInfo`. Returns `None` where the C++ fails a CHECK:
/// an item that is not a dictionary, or a missing key. A type number that is
/// not an IPP client type also gives `None`, where the C++ casts it.
pub fn convert_job_setting_to_client_info(client_info: &List) -> Option<Vec<IppClientInfo>> {
    let mut result = Vec::with_capacity(client_info.len());
    for client_info_value in client_info {
        result.push(get_client_info_from_dict(client_info_value.as_dict()?)?);
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::JsonOptions;

    fn client_info_job_setting() -> List {
        let json = r#"[
    {
      "ipp-client-name": "ChromeOS",
      "ipp-client-patches": "patch",
      "ipp-client-string-version": "str_version",
      "ipp-client-type": 4,
      "ipp-client-version": "version",
    },
    {
      "ipp-client-name": "chromebook-{DEVICE_ASSET_ID}",
      "ipp-client-string-version": "",
      "ipp-client-type": 6,
    }
  ]"#;
        let options = JsonOptions {
            trailing_commas: true,
            ..JsonOptions::default()
        };
        match Value::from_json_with(json, options) {
            Some(Value::List(list)) => list,
            other => panic!("the test JSON must parse to a list: {other:?}"),
        }
    }

    fn client_info() -> Vec<IppClientInfo> {
        vec![
            IppClientInfo {
                client_type: IppClientInfo_ClientType::kOperatingSystem,
                client_name: "ChromeOS".to_owned(),
                client_patches: Some("patch".to_owned()),
                client_string_version: "str_version".to_owned(),
                client_version: Some("version".to_owned()),
            },
            IppClientInfo {
                client_type: IppClientInfo_ClientType::kOther,
                client_name: "chromebook-{DEVICE_ASSET_ID}".to_owned(),
                client_patches: None,
                client_string_version: String::new(),
                client_version: None,
            },
        ]
    }

    #[test]
    fn convert_client_info_to_job_setting_test() {
        let job_setting = convert_client_info_to_job_setting(&client_info());
        assert_eq!(job_setting, client_info_job_setting());
    }

    #[test]
    fn convert_job_setting_to_client_info_test() {
        let info = convert_job_setting_to_client_info(&client_info_job_setting());
        assert_eq!(info, Some(client_info()));
    }
}
