// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/cmtg_key_response.h` and `.cc`: the CMTG public keys and
//! signatures of the CMTG keys extension.

use components_cbor_s1::values::Value;

/// A CMTG key and the signature over the WebAuthn signed data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CmtgKeyResponse {
    /// The CMTG public key, in the same format as the credential public key.
    pub key: Vec<u8>,
    /// The CMTG key signature over the WebAuthn signed data.
    pub signature: Vec<u8>,
}

impl CmtgKeyResponse {
    /// `CmtgKeyResponse::CmtgKeyResponse`.
    pub fn new(key: Vec<u8>, signature: Vec<u8>) -> Self {
        Self { key, signature }
    }
}

/// `CmtgSignaturesAsCbor`: the signatures as an array of byte strings.
pub fn cmtg_signatures_as_cbor(cmtg_keys: &[CmtgKeyResponse]) -> Value {
    let array: Vec<Value> = cmtg_keys
        .iter()
        .map(|cmtg_key| Value::from(cmtg_key.signature.clone()))
        .collect();
    Value::from(array)
}

/// `IsValidCmtgKeysExtensionOutput`: a non-empty array of byte strings.
pub fn is_valid_cmtg_keys_extension_output(value: &Value) -> bool {
    match value {
        Value::Array(elements) => !elements.is_empty() && elements.iter().all(Value::is_bytestring),
        _ => false,
    }
}

/// `ParseCmtgKeyResponses`: pairs the keys with their signatures. Returns
/// `None` if either array is not valid, or if the lengths differ.
pub fn parse_cmtg_key_responses(
    public_keys: &Value,
    signatures: &Value,
) -> Option<Vec<CmtgKeyResponse>> {
    if !is_valid_cmtg_keys_extension_output(public_keys)
        || !is_valid_cmtg_keys_extension_output(signatures)
    {
        return None;
    }
    let (Value::Array(keys), Value::Array(signatures)) = (public_keys, signatures) else {
        return None;
    };
    if keys.len() != signatures.len() {
        return None;
    }
    keys.iter()
        .zip(signatures.iter())
        .map(|(key, signature)| match (key, signature) {
            (Value::ByteString(key), Value::ByteString(signature)) => {
                Some(CmtgKeyResponse::new(key.clone(), signature.clone()))
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_pairs_keys_and_signatures() {
        let keys = Value::from(vec![Value::from(vec![1u8]), Value::from(vec![2u8])]);
        let signatures = Value::from(vec![Value::from(vec![3u8]), Value::from(vec![4u8])]);
        let parsed = parse_cmtg_key_responses(&keys, &signatures);
        assert_eq!(
            parsed,
            Some(vec![
                CmtgKeyResponse::new(vec![1], vec![3]),
                CmtgKeyResponse::new(vec![2], vec![4]),
            ])
        );
    }

    #[test]
    fn parse_rejects_mismatched_lengths_and_empty_arrays() {
        let one = Value::from(vec![Value::from(vec![1u8])]);
        let empty = Value::from(Vec::<Value>::new());
        assert_eq!(parse_cmtg_key_responses(&one, &empty), None);
        assert_eq!(parse_cmtg_key_responses(&empty, &empty), None);
        assert!(!is_valid_cmtg_keys_extension_output(&Value::Integer(1)));
    }

    #[test]
    fn signatures_as_cbor_are_the_signatures() {
        let keys = vec![CmtgKeyResponse::new(vec![1], vec![5])];
        assert_eq!(
            cmtg_signatures_as_cbor(&keys),
            Value::from(vec![Value::from(vec![5u8])])
        );
    }
}
