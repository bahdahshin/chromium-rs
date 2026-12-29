// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/it2me/reconnect_params.{h,cc}`.
//!
//! The C++ `base::Uuid::ParseLowercase(...).is_valid()` is
//! `is_valid_lowercase_uuid` here. It accepts the canonical 36-character form
//! with lowercase hex digits and hyphens at 8, 13, 18 and 23, as `base::Uuid`
//! does.

use chromium_base::value::Dict;
use chromium_base::value::Value;
use remoting_signaling_4::signaling_id_util::is_valid_ftl_signaling_id;

use super::it2me_constants::{
    RECONNECT_CLIENT_FTL_ADDRESS, RECONNECT_FTL_DEVICE_ID, RECONNECT_HOST_SECRET,
    RECONNECT_PRIVATE_KEY, RECONNECT_SUPPORT_ID,
};

/// Parameters that let a host reconnect a session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReconnectParams {
    /// The 7 digit host identifier used for Directory registration and lookups.
    pub support_id: String,
    /// The 5 digit host secret used to establish a secure P2P connection.
    pub host_secret: String,
    /// A Base64 encoded string representing the host's private key.
    pub private_key: String,
    /// A UUID representing an endpoint in the FTL signaling service. It is used
    /// to generate the registration ID, which is used for endpoint targeting.
    pub ftl_device_id: String,
    /// Used to send a signaling message to notify the client that the host is
    /// ready for a reconnection attempt. The format is
    /// `user@domain.com/chromoting_ftl_<device_registration_uuid>`.
    pub client_ftl_address: String,
}

/// Returns true if `text` is a UUID in lowercase canonical form, as
/// `base::Uuid::ParseLowercase` accepts.
fn is_valid_lowercase_uuid(text: &str) -> bool {
    const UUID_LENGTH: usize = 36;
    let bytes = text.as_bytes();
    if bytes.len() != UUID_LENGTH {
        return false;
    }
    bytes.iter().enumerate().all(|(i, &b)| {
        if matches!(i, 8 | 13 | 18 | 23) {
            b == b'-'
        } else {
            b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
        }
    })
}

impl ReconnectParams {
    /// Converts `params` to a JSON dictionary.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `params` is not valid (`DCHECK`).
    pub fn to_dict(params: &ReconnectParams) -> Dict {
        debug_assert!(params.is_valid());
        let mut dict = Dict::new();
        dict.insert(
            RECONNECT_SUPPORT_ID.to_string(),
            Value::String(params.support_id.clone()),
        );
        dict.insert(
            RECONNECT_HOST_SECRET.to_string(),
            Value::String(params.host_secret.clone()),
        );
        dict.insert(
            RECONNECT_PRIVATE_KEY.to_string(),
            Value::String(params.private_key.clone()),
        );
        dict.insert(
            RECONNECT_FTL_DEVICE_ID.to_string(),
            Value::String(params.ftl_device_id.clone()),
        );
        dict.insert(
            RECONNECT_CLIENT_FTL_ADDRESS.to_string(),
            Value::String(params.client_ftl_address.clone()),
        );
        dict
    }

    /// Reads the parameters from a JSON dictionary. A missing or non-string
    /// field leaves the parameter empty.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the result is not valid (`DCHECK`).
    pub fn from_dict(dict: &Dict) -> ReconnectParams {
        let find_str = |key: &str| -> String {
            dict.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let params = ReconnectParams {
            support_id: find_str(RECONNECT_SUPPORT_ID),
            host_secret: find_str(RECONNECT_HOST_SECRET),
            private_key: find_str(RECONNECT_PRIVATE_KEY),
            ftl_device_id: find_str(RECONNECT_FTL_DEVICE_ID),
            client_ftl_address: find_str(RECONNECT_CLIENT_FTL_ADDRESS),
        };
        debug_assert!(params.is_valid());
        params
    }

    /// Verifies that the structure contains valid data. The C++ logs the first
    /// problem found, which is not ported.
    pub fn is_valid(&self) -> bool {
        // An empty field is also the wrong length, so one check covers both.
        if self.support_id.len() != 7 {
            return false;
        }

        if self.host_secret.len() != 5 {
            return false;
        }

        if self.private_key.is_empty() {
            return false;
        }

        // An empty string is not a valid UUID.
        if !is_valid_lowercase_uuid(&self.ftl_device_id) {
            return false;
        }

        if self.client_ftl_address.is_empty()
            || !is_valid_ftl_signaling_id(&self.client_ftl_address)
        {
            return false;
        }

        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> ReconnectParams {
        ReconnectParams {
            support_id: "1234567".to_string(),
            host_secret: "12345".to_string(),
            private_key: "a2V5".to_string(),
            ftl_device_id: "01234567-89ab-cdef-0123-456789abcdef".to_string(),
            client_ftl_address:
                "user@domain.com/chromoting_ftl_01234567-89ab-cdef-0123-456789abcdef".to_string(),
        }
    }

    #[test]
    fn round_trips_through_dict() {
        let params = valid();
        let dict = ReconnectParams::to_dict(&params);
        assert_eq!(ReconnectParams::from_dict(&dict), params);
    }

    #[test]
    fn rejects_bad_lengths_and_uuid() {
        let mut params = valid();
        params.support_id = "123456".to_string();
        assert!(!params.is_valid());

        let mut params = valid();
        params.host_secret = "1234".to_string();
        assert!(!params.is_valid());

        let mut params = valid();
        params.ftl_device_id = "01234567-89AB-cdef-0123-456789abcdef".to_string();
        assert!(!params.is_valid());

        let mut params = valid();
        params.private_key.clear();
        assert!(!params.is_valid());
    }
}
