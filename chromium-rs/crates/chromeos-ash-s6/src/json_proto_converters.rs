// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/json_proto_converters.h`
//! and `.cc`.

use chromeos_ash_s1::boca_constants::{EMAIL, FULL_NAME, GAIA_ID, PHOTO_URL};
use chromium_base::value::Dict;
use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;

/// `ash::boca::ConvertUserIdentityJsonToProto`. Fields that are missing or
/// not strings are left unset.
pub fn convert_user_identity_json_to_proto(dict: &Dict) -> UserIdentity {
    let string_of = |key: &str| dict.get(key).and_then(|value| value.as_str());
    let mut user_identity = UserIdentity::default();
    if let Some(email) = string_of(EMAIL) {
        user_identity.email = email.to_string();
    }
    if let Some(gaia_id) = string_of(GAIA_ID) {
        user_identity.gaia_id = gaia_id.to_string();
    }
    if let Some(full_name) = string_of(FULL_NAME) {
        user_identity.full_name = full_name.to_string();
    }
    if let Some(photo_url) = string_of(PHOTO_URL) {
        user_identity.photo_url = photo_url.to_string();
    }
    user_identity
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;

    const EMAIL_VALUE: &str = "test@example.com";
    const GAIA_ID_VALUE: &str = "gaiaId";
    const FULL_NAME_VALUE: &str = "fullName";
    const PHOTO_URL_VALUE: &str = "photoUrl";

    #[test]
    fn convert_user_identity_json_to_proto_copies_all_fields() {
        let mut dict = Dict::new();
        dict.insert(EMAIL.to_string(), Value::from(EMAIL_VALUE));
        dict.insert(GAIA_ID.to_string(), Value::from(GAIA_ID_VALUE));
        dict.insert(FULL_NAME.to_string(), Value::from(FULL_NAME_VALUE));
        dict.insert(PHOTO_URL.to_string(), Value::from(PHOTO_URL_VALUE));

        let user_identity = convert_user_identity_json_to_proto(&dict);

        assert_eq!(user_identity.email, EMAIL_VALUE);
        assert_eq!(user_identity.gaia_id, GAIA_ID_VALUE);
        assert_eq!(user_identity.full_name, FULL_NAME_VALUE);
        assert_eq!(user_identity.photo_url, PHOTO_URL_VALUE);
    }
}
