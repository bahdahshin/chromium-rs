// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/ct_signed_certificate_timestamp_log_param.h` and
//! `net/cert/ct_signed_certificate_timestamp_log_param.cc`.
//!
//! `NetLogSignedCertificateTimestampParams` and `SCTListToPrintableValues` read
//! the fields of each SCT in a `SignedCertificateTimestampAndStatusList`. That
//! list holds the marker trait of `net-ssl-s1`, which has no fields, so those
//! two functions are not ported here. See the crate documentation.

use chromium_base::strings::base64_encode;
use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use net_ssl_s1::sct_status_flags::SctVerifyStatus;

use crate::ct_sct_to_string::{
    origin_to_string, signature_scheme_to_string, status_to_string, SignatureAlgorithmNames,
};
use crate::signed_certificate_timestamp::SignedCertificateTimestamp;

/// Stores `value` in base64, as `SetBinaryData`.
fn set_binary_data(key: &str, value: &[u8], dict: &mut Dict) {
    dict.insert(key.to_string(), Value::String(base64_encode(value)));
}

/// Converts one SCT with its status to a dictionary, as `SCTToDictionary`.
///
/// The signature scheme name uses the BoringSSL names of the caller, through
/// `names`.
pub fn sct_to_dictionary(
    sct: &SignedCertificateTimestamp,
    status: SctVerifyStatus,
    names: &dyn SignatureAlgorithmNames,
) -> Value {
    let mut dict = Dict::new();
    dict.insert(
        "origin".to_string(),
        Value::from(origin_to_string(sct.origin)),
    );
    dict.insert(
        "verification_status".to_string(),
        Value::from(status_to_string(status)),
    );
    dict.insert("version".to_string(), Value::Int(sct.version.0));
    set_binary_data("log_id", &sct.log_id, &mut dict);
    let time_since_unix_epoch = sct.timestamp - Time::UNIX_EPOCH;
    dict.insert(
        "timestamp".to_string(),
        Value::String(time_since_unix_epoch.in_millis().to_string()),
    );
    set_binary_data("extensions", &sct.extensions, &mut dict);
    dict.insert(
        "signature_scheme".to_string(),
        Value::String(signature_scheme_to_string(
            names,
            sct.signature.signature_scheme,
        )),
    );
    set_binary_data("signature_data", &sct.signature.signature_data, &mut dict);
    Value::Dict(dict)
}

/// The parameters of the raw SCT lists, as `NetLogRawSignedCertificateTimestampParams`.
pub fn net_log_raw_signed_certificate_timestamp_params(
    embedded_scts: &[u8],
    sct_list_from_tls_extension: &[u8],
) -> Dict {
    let mut dict = Dict::new();
    set_binary_data("embedded_scts", embedded_scts, &mut dict);
    set_binary_data(
        "scts_from_tls_extension",
        sct_list_from_tls_extension,
        &mut dict,
    );
    dict
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signed_certificate_timestamp::{DigitallySigned, Origin, Version};
    use chromium_base::time::TimeDelta;

    struct NoNames;

    impl SignatureAlgorithmNames for NoNames {
        fn signature_algorithm_name(&self, _scheme: u16, _include_curve: bool) -> Option<String> {
            None
        }
    }

    #[test]
    fn raw_params_are_base64() {
        let dict = net_log_raw_signed_certificate_timestamp_params(b"\x01\x02", b"ab");
        assert_eq!(
            dict.get("embedded_scts"),
            Some(&Value::String("AQI=".to_string()))
        );
        assert_eq!(
            dict.get("scts_from_tls_extension"),
            Some(&Value::String("YWI=".to_string()))
        );
    }

    #[test]
    fn sct_dictionary_fields() {
        let sct = SignedCertificateTimestamp {
            version: Version::V1,
            log_id: vec![1],
            timestamp: Time::UNIX_EPOCH + TimeDelta::from_millis(1500),
            extensions: vec![],
            signature: DigitallySigned {
                signature_scheme: 0x0403,
                signature_data: vec![0xFF],
            },
            origin: Origin::SCT_FROM_OCSP_RESPONSE,
            log_description: vec![],
        };
        let Value::Dict(dict) = sct_to_dictionary(&sct, SctVerifyStatus::Ok, &NoNames) else {
            panic!("expected a dictionary");
        };
        assert_eq!(dict.get("origin"), Some(&Value::String("OCSP".to_string())));
        assert_eq!(
            dict.get("verification_status"),
            Some(&Value::String("Verified".to_string()))
        );
        assert_eq!(dict.get("version"), Some(&Value::Int(0)));
        assert_eq!(dict.get("log_id"), Some(&Value::String("AQ==".to_string())));
        assert_eq!(
            dict.get("timestamp"),
            Some(&Value::String("1500".to_string()))
        );
        assert_eq!(dict.get("extensions"), Some(&Value::String(String::new())));
        assert_eq!(
            dict.get("signature_scheme"),
            Some(&Value::String("0x0403".to_string()))
        );
        assert_eq!(
            dict.get("signature_data"),
            Some(&Value::String("/w==".to_string()))
        );
    }
}
