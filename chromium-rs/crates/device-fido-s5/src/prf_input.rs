// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/prf_input.h` and `device/fido/prf_input.cc`: the inputs of the
//! PRF extension, and the HMAC-SHA-256 evaluation over their salts.

use components_cbor_s1::values::{MapValue, Value};
use crypto_s1::hash::sha256;
use crypto_s1::hmac::sign_sha256;
use crypto_s1::primitives::Primitives;
use device_fido_s1::fido_constants::{EXTENSION_PRF_FIRST, EXTENSION_PRF_SECOND};

/// The length of a PRF salt, and of each `salt1` and `salt2`.
const PRF_VALUE_LENGTH: usize = 32;

/// `HashPRFValue`: SHA-256 of "WebAuthn PRF" followed by its terminating NUL,
/// then `value`. The C++ code hashes the NUL too.
fn hash_prf_value(primitives: &dyn Primitives, value: &[u8]) -> [u8; PRF_VALUE_LENGTH] {
    // This deliberately includes the terminating NUL.
    const PREFIX: &[u8] = b"WebAuthn PRF\0";
    let mut buffer = Vec::with_capacity(PREFIX.len() + value.len());
    buffer.extend_from_slice(PREFIX);
    buffer.extend_from_slice(value);
    sha256(primitives, &buffer)
}

/// `CBORToPRFValue`: copies a 32-byte byte string into `out`. Returns false if
/// `v` is not a byte string of that length.
fn cbor_to_prf_value(v: &Value) -> Option<[u8; PRF_VALUE_LENGTH]> {
    if !v.is_bytestring() || v.get_bytestring().len() != PRF_VALUE_LENGTH {
        return None;
    }
    let mut out = [0u8; PRF_VALUE_LENGTH];
    out.copy_from_slice(v.get_bytestring());
    Some(out)
}

/// `device::PRFInput`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrfInput {
    pub credential_id: Option<Vec<u8>>,
    /// Input values are provided both unhashed (as `input1` and `input2`) and
    /// hashed (as `salt1` and `salt2`). Security keys use the hashed values
    /// but, e.g., iCloud Keychain needs unhashed values.
    pub input1: Vec<u8>,
    pub salt1: [u8; PRF_VALUE_LENGTH],
    pub input2: Option<Vec<u8>>,
    pub salt2: Option<[u8; PRF_VALUE_LENGTH]>,
}

impl PrfInput {
    /// `PRFInput::FromCBOR`. Returns `None` if `v` is not a map, if it has no
    /// `first` salt, or if a salt is not a 32-byte byte string.
    pub fn from_cbor(v: &Value) -> Option<PrfInput> {
        let Value::Map(map) = v else {
            return None;
        };
        let first = map.get(&Value::from(EXTENSION_PRF_FIRST))?;
        let mut ret = PrfInput {
            salt1: cbor_to_prf_value(first)?,
            ..PrfInput::default()
        };
        if let Some(second) = map.get(&Value::from(EXTENSION_PRF_SECOND)) {
            ret.salt2 = Some(cbor_to_prf_value(second)?);
        }
        Some(ret)
    }

    /// `PRFInput::FromUnhashedInputs`: stores the inputs and hashes them into
    /// the salts.
    pub fn from_unhashed_inputs(
        primitives: &dyn Primitives,
        input1: &[u8],
        input2: Option<&[u8]>,
    ) -> PrfInput {
        let mut ret = PrfInput {
            input1: input1.to_vec(),
            input2: input2.map(<[u8]>::to_vec),
            ..PrfInput::default()
        };
        ret.hash_inputs_into_salts(primitives);
        ret
    }

    /// `PRFInput::ToCBOR`.
    pub fn to_cbor(&self) -> MapValue {
        let mut ret = MapValue::new();
        ret.insert(
            Value::from(EXTENSION_PRF_FIRST),
            Value::from(self.salt1.as_slice()),
        );
        if let Some(salt2) = &self.salt2 {
            ret.insert(
                Value::from(EXTENSION_PRF_SECOND),
                Value::from(salt2.as_slice()),
            );
        }
        ret
    }

    /// `PRFInput::HashInputsIntoSalts`.
    pub fn hash_inputs_into_salts(&mut self, primitives: &dyn Primitives) {
        self.salt1 = hash_prf_value(primitives, &self.input1);
        if let Some(input2) = &self.input2 {
            self.salt2 = Some(hash_prf_value(primitives, input2));
        }
    }

    /// `PRFInput::EvaluateHMAC(hmac_key, hmac_salt1, hmac_salt2)`: the
    /// HMAC-SHA-256 of each salt, concatenated.
    pub fn evaluate_hmac_with_salts(
        primitives: &dyn Primitives,
        hmac_key: &[u8],
        hmac_salt1: &[u8; PRF_VALUE_LENGTH],
        hmac_salt2: Option<&[u8; PRF_VALUE_LENGTH]>,
    ) -> Vec<u8> {
        let mut outputs = sign_sha256(primitives, hmac_key, hmac_salt1).to_vec();
        if let Some(hmac_salt2) = hmac_salt2 {
            outputs.extend_from_slice(&sign_sha256(primitives, hmac_key, hmac_salt2));
        }
        outputs
    }

    /// `PRFInput::EvaluateHMAC(hmac_key)`: evaluates with this input's salts.
    pub fn evaluate_hmac(&self, primitives: &dyn Primitives, hmac_key: &[u8]) -> Vec<u8> {
        Self::evaluate_hmac_with_salts(primitives, hmac_key, &self.salt1, self.salt2.as_ref())
    }
}
