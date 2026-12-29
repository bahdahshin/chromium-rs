// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/tachyon_utils.h` and `.cc`.

use chromeos_ash_s2::tachyon_constants::TACHYON_APP_NAME;
use chromium_base::token::SystemRandom;
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon_common::{
    ClientInfo, RequestHeader,
};
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon_enums::{
    ApiVersion_Value, Platform_Type,
};

/// `ash::babelorca::GetRequestHeaderTemplate`: a request header with a new
/// random request id, the Tachyon app name and the client info of the desktop.
pub fn get_request_header_template() -> RequestHeader {
    let request_id = components_metrics_s2::base_uuid::generate_random_v4_lowercase(&SystemRandom);
    RequestHeader {
        app: TACHYON_APP_NAME.to_string(),
        request_id,
        client_info: Some(ClientInfo {
            api_version: ApiVersion_Value::V4,
            platform_type: Platform_Type::DESKTOP,
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_has_app_name_and_client_info() {
        let header = get_request_header_template();
        assert_eq!(header.app, TACHYON_APP_NAME);
        assert_eq!(header.request_id.len(), 36);
        let client_info = header.client_info.as_ref();
        assert_eq!(
            client_info.map(|c| c.api_version),
            Some(ApiVersion_Value::V4)
        );
        assert_eq!(
            client_info.map(|c| c.platform_type),
            Some(Platform_Type::DESKTOP)
        );
    }

    #[test]
    fn request_ids_differ() {
        assert_ne!(
            get_request_header_template().request_id,
            get_request_header_template().request_id
        );
    }
}
