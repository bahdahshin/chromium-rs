// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/platform_keys/keystore_service_util.{h,cc}`.
//!
//! `base::DictValue` is a `base::Value` dictionary. The Rust `chromium_base`
//! value has no binary type, and `publicExponent` is a blob. The dictionary
//! here is therefore [`KeystoreDict`], whose values can be a string, an int or
//! a blob.

use std::collections::BTreeMap;

use chromeos_ash_s19::keystore_types::{
    KeystoreAlgorithm, KeystoreEcdsaParams, KeystoreRsaParams, RsaOaepParams, RsassaPkcs115Params,
};

/// `kWebCryptoEcdsa`.
pub const WEB_CRYPTO_ECDSA: &str = "ECDSA";
/// `kWebCryptoRsassaPkcs1v15`.
pub const WEB_CRYPTO_RSASSA_PKCS1V15: &str = "RSASSA-PKCS1-v1_5";
/// `kWebCryptoRsaOaep`.
pub const WEB_CRYPTO_RSA_OAEP: &str = "RSA-OAEP";
/// `kWebCryptoNamedCurveP256`.
pub const WEB_CRYPTO_NAMED_CURVE_P256: &str = "P-256";

/// A value of a [`KeystoreDict`]: the types that the dictionaries use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeystoreDictValue {
    /// A string, such as the name of the algorithm.
    String(String),
    /// An int, such as the modulus length.
    Int(i32),
    /// Binary data, such as the public exponent.
    Blob(Vec<u8>),
}

/// The `base::DictValue` of the algorithm, with the keys of the Web Crypto API.
pub type KeystoreDict = BTreeMap<String, KeystoreDictValue>;

/// Shared code of the RSA algorithms. Returns `None` where the C++ returns
/// `std::nullopt`.
fn make_rsa_dictionary(name: &str, params: &KeystoreRsaParams) -> Option<KeystoreDict> {
    let mut value = KeystoreDict::new();
    value.insert(
        "name".to_owned(),
        KeystoreDictValue::String(name.to_owned()),
    );
    let modulus_length = i32::try_from(params.modulus_length).ok()?;
    value.insert(
        "modulusLength".to_owned(),
        KeystoreDictValue::Int(modulus_length),
    );
    let public_exponent = params.public_exponent.as_ref()?;
    value.insert(
        "publicExponent".to_owned(),
        KeystoreDictValue::Blob(public_exponent.clone()),
    );
    Some(value)
}

/// `MakeDictionaryFromKeystoreAlgorithm`.
pub fn make_dictionary_from_keystore_algorithm(
    algorithm: &KeystoreAlgorithm,
) -> Option<KeystoreDict> {
    match algorithm {
        KeystoreAlgorithm::RsassaPkcs115(params) => {
            make_rsa_dictionary(WEB_CRYPTO_RSASSA_PKCS1V15, &params.rsa_params)
        }
        KeystoreAlgorithm::Ecdsa(params) => {
            let mut value = KeystoreDict::new();
            value.insert(
                "name".to_owned(),
                KeystoreDictValue::String(WEB_CRYPTO_ECDSA.to_owned()),
            );
            value.insert(
                "namedCurve".to_owned(),
                KeystoreDictValue::String(params.named_curve.clone()),
            );
            Some(value)
        }
        KeystoreAlgorithm::RsaOaep(params) => {
            make_rsa_dictionary(WEB_CRYPTO_RSA_OAEP, &params.rsa_params)
        }
    }
}

/// `MakeKeystoreAlgorithmFromDictionary`.
pub fn make_keystore_algorithm_from_dictionary(
    dictionary: &KeystoreDict,
) -> Option<KeystoreAlgorithm> {
    let Some(KeystoreDictValue::String(name)) = dictionary.get("name") else {
        return None;
    };
    if name == WEB_CRYPTO_RSASSA_PKCS1V15 || name == WEB_CRYPTO_RSA_OAEP {
        let Some(KeystoreDictValue::Int(modulus_length)) = dictionary.get("modulusLength") else {
            return None;
        };
        let Some(KeystoreDictValue::Blob(public_exponent)) = dictionary.get("publicExponent")
        else {
            return None;
        };
        let modulus_length = u32::try_from(*modulus_length).ok()?;
        let rsa_params = KeystoreRsaParams {
            modulus_length,
            public_exponent: Some(public_exponent.clone()),
            sw_backed: false,
        };
        return Some(if name == WEB_CRYPTO_RSASSA_PKCS1V15 {
            KeystoreAlgorithm::RsassaPkcs115(RsassaPkcs115Params { rsa_params })
        } else {
            KeystoreAlgorithm::RsaOaep(RsaOaepParams { rsa_params })
        });
    }
    if name == WEB_CRYPTO_ECDSA {
        let Some(KeystoreDictValue::String(named_curve)) = dictionary.get("namedCurve") else {
            return None;
        };
        return Some(KeystoreAlgorithm::Ecdsa(KeystoreEcdsaParams {
            named_curve: named_curve.clone(),
        }));
    }
    None
}

/// `MakeRsassaPkcs1v15KeystoreAlgorithm`.
pub fn make_rsassa_pkcs1v15_keystore_algorithm(
    modulus_length: u32,
    sw_backed: bool,
) -> KeystoreAlgorithm {
    KeystoreAlgorithm::RsassaPkcs115(RsassaPkcs115Params {
        rsa_params: KeystoreRsaParams {
            modulus_length,
            public_exponent: None,
            sw_backed,
        },
    })
}

/// `MakeEcdsaKeystoreAlgorithm`.
pub fn make_ecdsa_keystore_algorithm(named_curve: &str) -> KeystoreAlgorithm {
    KeystoreAlgorithm::Ecdsa(KeystoreEcdsaParams {
        named_curve: named_curve.to_owned(),
    })
}

/// `MakeRsaOaepKeystoreAlgorithm`.
pub fn make_rsa_oaep_keystore_algorithm(modulus_length: u32, sw_backed: bool) -> KeystoreAlgorithm {
    KeystoreAlgorithm::RsaOaep(RsaOaepParams {
        rsa_params: KeystoreRsaParams {
            modulus_length,
            public_exponent: None,
            sw_backed,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s19::keystore_types::KeystoreAlgorithm;

    const MODULUS_LENGTH: u32 = 1024;
    const SOFTWARE_BACKED: bool = true;
    const DEFAULT_PUBLIC_EXPONENT: [u8; 3] = [0x01, 0x00, 0x01];

    fn rsa_dictionary(name: &str) -> KeystoreDict {
        let mut value = KeystoreDict::new();
        value.insert(
            "name".to_owned(),
            KeystoreDictValue::String(name.to_owned()),
        );
        value.insert(
            "modulusLength".to_owned(),
            KeystoreDictValue::Int(MODULUS_LENGTH as i32),
        );
        value.insert(
            "publicExponent".to_owned(),
            KeystoreDictValue::Blob(DEFAULT_PUBLIC_EXPONENT.to_vec()),
        );
        value
    }

    fn round_trip(value: &KeystoreDict) -> Option<KeystoreDict> {
        let algorithm = make_keystore_algorithm_from_dictionary(value)?;
        make_dictionary_from_keystore_algorithm(&algorithm)
    }

    #[test]
    fn ecdsa_dictionary() {
        let mut value = KeystoreDict::new();
        value.insert(
            "name".to_owned(),
            KeystoreDictValue::String(WEB_CRYPTO_ECDSA.to_owned()),
        );
        value.insert(
            "namedCurve".to_owned(),
            KeystoreDictValue::String(WEB_CRYPTO_NAMED_CURVE_P256.to_owned()),
        );
        let algorithm = make_keystore_algorithm_from_dictionary(&value);
        assert!(algorithm.is_some());
        assert_eq!(round_trip(&value), Some(value));
    }

    #[test]
    fn rsassa_pkcs1v15_dictionary() {
        let value = rsa_dictionary(WEB_CRYPTO_RSASSA_PKCS1V15);
        assert!(make_keystore_algorithm_from_dictionary(&value).is_some());
        assert_eq!(round_trip(&value), Some(value));
    }

    #[test]
    fn rsa_oaep_dictionary() {
        let value = rsa_dictionary(WEB_CRYPTO_RSA_OAEP);
        assert!(make_keystore_algorithm_from_dictionary(&value).is_some());
        assert_eq!(round_trip(&value), Some(value));
    }

    #[test]
    fn dictionary_with_wrong_types_or_unknown_name_is_rejected() {
        let mut value = rsa_dictionary(WEB_CRYPTO_RSA_OAEP);
        value.insert(
            "modulusLength".to_owned(),
            KeystoreDictValue::String("1024".to_owned()),
        );
        assert!(make_keystore_algorithm_from_dictionary(&value).is_none());

        let mut negative = rsa_dictionary(WEB_CRYPTO_RSA_OAEP);
        negative.insert("modulusLength".to_owned(), KeystoreDictValue::Int(-1));
        assert!(make_keystore_algorithm_from_dictionary(&negative).is_none());

        let unknown = rsa_dictionary("AES-GCM");
        assert!(make_keystore_algorithm_from_dictionary(&unknown).is_none());
        assert!(make_keystore_algorithm_from_dictionary(&KeystoreDict::new()).is_none());
    }

    #[test]
    fn make_rsassa_pkcs1v15_keystore_algorithm_sets_fields() {
        let algorithm = make_rsassa_pkcs1v15_keystore_algorithm(MODULUS_LENGTH, SOFTWARE_BACKED);
        let KeystoreAlgorithm::RsassaPkcs115(params) = algorithm else {
            panic!("wrong algorithm");
        };
        assert_eq!(params.rsa_params.modulus_length, MODULUS_LENGTH);
        assert!(params.rsa_params.sw_backed);
    }

    #[test]
    fn make_rsa_oaep_keystore_algorithm_sets_fields() {
        let algorithm = make_rsa_oaep_keystore_algorithm(MODULUS_LENGTH, SOFTWARE_BACKED);
        let KeystoreAlgorithm::RsaOaep(params) = algorithm else {
            panic!("wrong algorithm");
        };
        assert_eq!(params.rsa_params.modulus_length, MODULUS_LENGTH);
        assert!(params.rsa_params.sw_backed);
    }

    #[test]
    fn make_ecdsa_keystore_algorithm_sets_curve() {
        let algorithm = make_ecdsa_keystore_algorithm(WEB_CRYPTO_NAMED_CURVE_P256);
        let KeystoreAlgorithm::Ecdsa(params) = algorithm else {
            panic!("wrong algorithm");
        };
        assert_eq!(params.named_curve, WEB_CRYPTO_NAMED_CURVE_P256);
    }
}
