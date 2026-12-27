// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/web_package/signed_web_bundles/types.h`.

use std::collections::BTreeMap;

use components_autofill_s7::ecdsa_p256_public_key::EcdsaP256PublicKey;
use components_autofill_s7::ed25519_public_key::Ed25519PublicKey;
use components_cbor_s1::values::Value as CborValue;

/// `web_package::PublicKey`: `std::variant<Ed25519PublicKey, EcdsaP256PublicKey>`.
#[derive(Clone, Debug, PartialEq)]
pub enum PublicKey {
    Ed25519(Ed25519PublicKey),
    EcdsaP256(EcdsaP256PublicKey),
}

/// `web_package::BinaryData`.
pub type BinaryData = Vec<u8>;

/// `web_package::AttributesMap`: a flat map of attribute names to CBOR values.
pub type AttributesMap = BTreeMap<String, CborValue>;
