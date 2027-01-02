// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/webid/delegation/sd_jwt.{h,cc}`: an SD-JWT library
//! for holders. It covers key material (JWK), JWS headers and payloads,
//! disclosures, selective disclosure and key binding.
//!
//! Signing and hashing are taken as closures, as the C++ `Signer`, `Verifier`
//! and `Hasher` are, so that the code can be tested without a cryptographic
//! library.

use std::collections::HashMap;

use chromium_base::strings::{base64url_decode, base64url_encode, Base64UrlDecodePolicy};
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use crypto_s1::random::rand_bytes_as_array;
use third_party_api::crypto::SecureRandom;

/// Returns the string value of `key`, as `base::DictValue::FindStr`.
fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key)?.as_str()
}

/// Sets `key` to `value`, as `base::DictValue::Set`.
fn set(dict: &mut Dict, key: &str, value: impl Into<Value>) {
    dict.insert(key.to_string(), value.into());
}

/// Base64url-encodes bytes without padding, as `base::Base64UrlEncode` with
/// `OMIT_PADDING`.
fn encode_bytes(bytes: &[u8]) -> String {
    base64url_encode(bytes, false)
}

/// Decodes base64url text that ignores padding. The decoded bytes must be
/// UTF-8, because they become JSON text. Otherwise the result is `None`.
fn decode_json_text(text: &str) -> Option<String> {
    let bytes = base64url_decode(text, Base64UrlDecodePolicy::IgnorePadding)?;
    String::from_utf8(bytes).ok()
}

/// A base64url string of JSON text, as `sdjwt::JSONString`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JsonString(String);

impl JsonString {
    /// Wraps JSON text.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The text.
    pub fn value(&self) -> &str {
        &self.0
    }
}

/// A base64url-encoded string, as `sdjwt::Base64String`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Base64String(String);

impl Base64String {
    /// Wraps base64url text.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The text.
    pub fn value(&self) -> &str {
        &self.0
    }
}

/// A JSON Web Key (RFC 7517), as `sdjwt::Jwk`.
#[derive(Clone, Debug)]
pub struct Jwk {
    dict: Dict,
}

impl Jwk {
    fn new(dict: Dict) -> Self {
        Self { dict }
    }

    /// An EC P-256 key with the ES256 algorithm.
    ///
    /// # Panics
    ///
    /// Panics if `x` or `y` is empty, as the C++ `CHECK` does.
    pub fn es256(x: &[u8], y: &[u8]) -> Self {
        assert!(!x.is_empty());
        assert!(!y.is_empty());
        let mut dict = Dict::new();
        set(&mut dict, "kty", "EC");
        set(&mut dict, "crv", "P-256");
        set(&mut dict, "alg", "ES256");
        set(&mut dict, "x", encode_bytes(x));
        set(&mut dict, "y", encode_bytes(y));
        Self::new(dict)
    }

    /// An RSA key with the RS256 algorithm.
    ///
    /// # Panics
    ///
    /// Panics if `n` or `e` is empty.
    pub fn rs256(n: &[u8], e: &[u8]) -> Self {
        assert!(!n.is_empty());
        assert!(!e.is_empty());
        let mut dict = Dict::new();
        set(&mut dict, "kty", "RSA");
        set(&mut dict, "alg", "RS256");
        set(&mut dict, "n", encode_bytes(n));
        set(&mut dict, "e", encode_bytes(e));
        Self::new(dict)
    }

    /// An Ed25519 key. RFC 9864 deprecated the polymorphic "EdDSA" name.
    ///
    /// # Panics
    ///
    /// Panics if `x` is empty.
    pub fn ed25519(x: &[u8]) -> Self {
        assert!(!x.is_empty());
        let mut dict = Dict::new();
        set(&mut dict, "kty", "OKP");
        set(&mut dict, "crv", "Ed25519");
        set(&mut dict, "alg", "Ed25519");
        set(&mut dict, "x", encode_bytes(x));
        Self::new(dict)
    }

    /// An ML-DSA-44 key, an AKP key (RFC 9964).
    ///
    /// # Panics
    ///
    /// Panics if `pub_key` is empty.
    pub fn mldsa44(pub_key: &[u8]) -> Self {
        Self::akp("ML-DSA-44", pub_key)
    }

    /// An ML-DSA-65 key, an AKP key (RFC 9964).
    ///
    /// # Panics
    ///
    /// Panics if `pub_key` is empty.
    pub fn mldsa65(pub_key: &[u8]) -> Self {
        Self::akp("ML-DSA-65", pub_key)
    }

    /// An ML-DSA-87 key, an AKP key (RFC 9964).
    ///
    /// # Panics
    ///
    /// Panics if `pub_key` is empty.
    pub fn mldsa87(pub_key: &[u8]) -> Self {
        Self::akp("ML-DSA-87", pub_key)
    }

    fn akp(alg: &str, pub_key: &[u8]) -> Self {
        assert!(!pub_key.is_empty());
        let mut dict = Dict::new();
        set(&mut dict, "kty", "AKP");
        set(&mut dict, "alg", alg);
        set(&mut dict, "pub", encode_bytes(pub_key));
        Self::new(dict)
    }

    /// Validates the parameters required for `kty` and takes ownership of
    /// `dict`. `From` in the C++.
    pub fn from_dict(dict: Dict) -> Option<Self> {
        match find_str(&dict, "kty")? {
            "EC" => {
                if find_str(&dict, "crv").is_none()
                    || find_str(&dict, "x").is_none()
                    || find_str(&dict, "y").is_none()
                {
                    return None;
                }
            }
            "RSA" => {
                if find_str(&dict, "n").is_none() || find_str(&dict, "e").is_none() {
                    return None;
                }
            }
            "OKP" => {
                if find_str(&dict, "crv").is_none() || find_str(&dict, "x").is_none() {
                    return None;
                }
            }
            "AKP" => {
                // RFC 9964 Section 3: AKP keys require both "alg" and "pub".
                let alg = find_str(&dict, "alg");
                let pub_key = find_str(&dict, "pub");
                if alg.is_none_or(str::is_empty) || pub_key.is_none_or(str::is_empty) {
                    return None;
                }
            }
            _ => return None,
        }
        Some(Self::new(dict))
    }

    /// The key type. Guaranteed present by [`Jwk::from_dict`].
    ///
    /// # Panics
    ///
    /// Panics if the key has no `kty`, which the constructors do not allow.
    pub fn kty(&self) -> &str {
        match find_str(&self.dict, "kty") {
            Some(kty) => kty,
            None => panic!("a Jwk always has kty"),
        }
    }

    /// The curve.
    pub fn crv(&self) -> Option<&str> {
        find_str(&self.dict, "crv")
    }

    /// The `x` coordinate.
    pub fn x(&self) -> Option<&str> {
        find_str(&self.dict, "x")
    }

    /// The `y` coordinate.
    pub fn y(&self) -> Option<&str> {
        find_str(&self.dict, "y")
    }

    /// The private part `d`.
    pub fn d(&self) -> Option<&str> {
        find_str(&self.dict, "d")
    }

    /// The algorithm.
    pub fn alg(&self) -> Option<&str> {
        find_str(&self.dict, "alg")
    }

    /// The RSA modulus.
    pub fn n(&self) -> Option<&str> {
        find_str(&self.dict, "n")
    }

    /// The RSA exponent.
    pub fn e(&self) -> Option<&str> {
        find_str(&self.dict, "e")
    }

    /// RFC 9964 Algorithm Key Pair ("AKP") public key parameter.
    pub fn pub_key(&self) -> Option<&str> {
        find_str(&self.dict, "pub")
    }

    /// A copy of the key as a dictionary.
    pub fn to_dict(&self) -> Dict {
        self.dict.clone()
    }

    /// The key as compact JSON.
    pub fn serialize(&self) -> String {
        Value::Dict(self.dict.clone()).to_json()
    }
}

/// Compares key material only. For EC, RSA and OKP keys `alg` is excluded,
/// because issuers need not echo it back in `cnf.jwk`. For AKP keys `alg` is
/// a key-identifying parameter and is compared.
impl PartialEq for Jwk {
    fn eq(&self, other: &Self) -> bool {
        if self.kty() != other.kty() {
            return false;
        }
        if self.kty() == "AKP" && self.alg() != other.alg() {
            return false;
        }
        self.crv() == other.crv()
            && self.x() == other.x()
            && self.y() == other.y()
            && self.d() == other.d()
            && self.n() == other.n()
            && self.e() == other.e()
            && self.pub_key() == other.pub_key()
    }
}

/// A JOSE header, as `sdjwt::Header`.
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    dict: Dict,
}

impl Header {
    /// A header with `alg` and `typ`, and optionally `kid` and `jwk`.
    pub fn new(alg: &str, typ: &str, kid: Option<&str>, jwk: Option<&Jwk>) -> Self {
        let mut dict = Dict::new();
        set(&mut dict, "alg", alg);
        set(&mut dict, "typ", typ);
        if let Some(kid) = kid {
            set(&mut dict, "kid", kid);
        }
        if let Some(jwk) = jwk {
            set(&mut dict, "jwk", jwk.to_dict());
        }
        Self { dict }
    }

    /// Validates `typ` and `alg`, and keeps `dict` as it is, so that other
    /// fields are kept by [`Header::to_json`]. `From` in the C++.
    pub fn from_dict(dict: Dict) -> Option<Self> {
        if find_str(&dict, "typ").is_none() || find_str(&dict, "alg").is_none() {
            return None;
        }
        Some(Self { dict })
    }

    /// The type. Always present on a valid header.
    ///
    /// # Panics
    ///
    /// Panics if the header has no `typ`, which the constructors do not allow.
    pub fn typ(&self) -> &str {
        match find_str(&self.dict, "typ") {
            Some(typ) => typ,
            None => panic!("a Header always has typ"),
        }
    }

    /// The algorithm. Always present on a valid header.
    ///
    /// # Panics
    ///
    /// Panics if the header has no `alg`, which the constructors do not allow.
    pub fn alg(&self) -> &str {
        match find_str(&self.dict, "alg") {
            Some(alg) => alg,
            None => panic!("a Header always has alg"),
        }
    }

    /// The key id.
    pub fn kid(&self) -> Option<&str> {
        find_str(&self.dict, "kid")
    }

    /// The public key in the header. `None` if absent or malformed.
    pub fn jwk(&self) -> Option<Jwk> {
        let jwk = self.dict.get("jwk")?.as_dict()?;
        Jwk::from_dict(jwk.clone())
    }

    /// The header as compact JSON.
    pub fn to_json(&self) -> JsonString {
        JsonString::new(Value::Dict(self.dict.clone()).to_json())
    }

    /// The header, base64url-encoded.
    pub fn serialize(&self) -> Base64String {
        Base64String::new(encode_bytes(self.to_json().value().as_bytes()))
    }
}

/// The `cnf` claim of a payload, as `sdjwt::ConfirmationKey`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfirmationKey {
    /// The key.
    pub jwk: Jwk,
}

impl ConfirmationKey {
    /// Wraps `jwk`.
    pub fn new(jwk: Jwk) -> Self {
        Self { jwk }
    }
}

/// The claims of a JWT, as `sdjwt::Payload`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Payload {
    /// `iss`.
    pub iss: String,
    /// `aud`.
    pub aud: String,
    /// `sub`.
    pub sub: String,
    /// `cnf`.
    pub cnf: Option<ConfirmationKey>,
    /// `iat`.
    pub iat: Option<Time>,
    /// `exp`.
    pub exp: Option<Time>,
    /// `nonce`.
    pub nonce: String,
    /// `vct`.
    pub vct: String,
    /// `_sd`, used in the issued JWT.
    pub sd: Vec<Base64String>,
    /// `_sd_alg`, used in the issued JWT.
    pub sd_alg: String,
    /// `sd_hash`, used in the key binding JWT.
    pub sd_hash: Base64String,
    /// `email`, a profile-specific parameter.
    pub email: String,
    /// `email_verified`, a profile-specific parameter.
    pub email_verified: bool,
}

impl Payload {
    /// Reads the claims of `json`. `From` in the C++.
    ///
    /// Returns `None` if an element of `_sd` is not a string.
    pub fn from_dict(json: &Dict) -> Option<Self> {
        let mut result = Self::default();

        if let Some(aud) = find_str(json, "aud") {
            result.aud = aud.to_string();
        }
        // `iat` is read as a double, so that it still works past 2038.
        // `as_double` also accepts whole numbers.
        if let Some(iat) = json.get("iat").and_then(Value::as_double) {
            result.iat = Some(Time::UNIX_EPOCH + TimeDelta::from_secs_f64(iat));
        }
        if let Some(exp) = json.get("exp").and_then(Value::as_int) {
            result.exp = Some(Time::from_time_t(i64::from(exp)));
        }
        if let Some(iss) = find_str(json, "iss") {
            result.iss = iss.to_string();
        }
        if let Some(sub) = find_str(json, "sub") {
            result.sub = sub.to_string();
        }
        if let Some(nonce) = find_str(json, "nonce") {
            result.nonce = nonce.to_string();
        }
        if let Some(vct) = find_str(json, "vct") {
            result.vct = vct.to_string();
        }
        if let Some(jwk) = json
            .get("cnf")
            .and_then(Value::as_dict)
            .and_then(|cnf| cnf.get("jwk"))
            .and_then(Value::as_dict)
            .and_then(|jwk| Jwk::from_dict(jwk.clone()))
        {
            result.cnf = Some(ConfirmationKey::new(jwk));
        }
        if let Some(sd_hash) = find_str(json, "sd_hash") {
            result.sd_hash = Base64String::new(sd_hash);
        }
        if let Some(sd_alg) = find_str(json, "_sd_alg") {
            result.sd_alg = sd_alg.to_string();
        }
        if let Some(list) = json.get("_sd").and_then(Value::as_list) {
            for element in list {
                result.sd.push(Base64String::new(element.as_str()?));
            }
        }
        if let Some(email) = find_str(json, "email") {
            result.email = email.to_string();
        }
        if let Some(Value::Bool(verified)) = json.get("email_verified") {
            result.email_verified = *verified;
        }
        Some(result)
    }

    /// The claims as compact JSON. Empty strings are left out.
    pub fn to_json(&self) -> JsonString {
        let mut dict = Dict::new();
        if !self.iss.is_empty() {
            set(&mut dict, "iss", self.iss.as_str());
        }
        if !self.aud.is_empty() {
            set(&mut dict, "aud", self.aud.as_str());
        }
        if !self.sub.is_empty() {
            set(&mut dict, "sub", self.sub.as_str());
        }
        if let Some(cnf) = &self.cnf {
            let mut cnf_dict = Dict::new();
            set(&mut cnf_dict, "jwk", cnf.jwk.to_dict());
            set(&mut dict, "cnf", cnf_dict);
        }
        if !self.nonce.is_empty() {
            set(&mut dict, "nonce", self.nonce.as_str());
        }
        if !self.vct.is_empty() {
            set(&mut dict, "vct", self.vct.as_str());
        }
        // Times are written as 32-bit integers, as the C++ `static_cast<int>`.
        if let Some(iat) = self.iat {
            set(&mut dict, "iat", iat.to_time_t() as i32);
        }
        if let Some(exp) = self.exp {
            set(&mut dict, "exp", exp.to_time_t() as i32);
        }
        if !self.sd_hash.value().is_empty() {
            set(&mut dict, "sd_hash", self.sd_hash.value());
        }
        if !self.sd.is_empty() {
            let list: List = self
                .sd
                .iter()
                .map(|disclosure| Value::String(disclosure.value().to_string()))
                .collect();
            set(&mut dict, "_sd", list);
        }
        if !self.sd_alg.is_empty() {
            set(&mut dict, "_sd_alg", self.sd_alg.as_str());
        }
        if !self.email.is_empty() {
            set(&mut dict, "email", self.email.as_str());
        }
        if self.email_verified {
            set(&mut dict, "email_verified", true);
        }
        JsonString::new(Value::Dict(dict).to_json())
    }

    /// The claims, base64url-encoded.
    pub fn serialize(&self) -> Base64String {
        Base64String::new(encode_bytes(self.to_json().value().as_bytes()))
    }
}

/// A JWS in compact form, as `sdjwt::Jwt`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Jwt {
    /// The header, as JSON text.
    pub header: JsonString,
    /// The payload, as JSON text.
    pub payload: JsonString,
    /// The signature, base64url-encoded.
    pub signature: Base64String,
}

impl Jwt {
    /// Builds a JWT from the list that [`Jwt::parse`] returns. `From` in the
    /// C++.
    pub fn from_list(list: &List) -> Option<Self> {
        match list.as_slice() {
            [Value::String(header), Value::String(payload), Value::String(signature)] => {
                Some(Self {
                    header: JsonString::new(header.as_str()),
                    payload: JsonString::new(payload.as_str()),
                    signature: Base64String::new(signature.as_str()),
                })
            }
            _ => None,
        }
    }

    /// Splits a compact JWT into its decoded header and payload, and the
    /// signature text. The list holds three strings.
    pub fn parse(jwt: &str) -> Option<List> {
        // The validations of RFC 7519 section 7.2 are not made, as in the C++:
        // https://www.rfc-editor.org/rfc/rfc7519.html#section-7.2
        let parts: Vec<&str> = jwt.split('.').collect();
        let [header, payload, signature] = parts.as_slice() else {
            return None;
        };
        if header.is_empty() || payload.is_empty() || signature.is_empty() {
            return None;
        }
        let header = decode_json_text(header)?;
        let payload = decode_json_text(payload)?;
        Some(vec![
            Value::String(header),
            Value::String(payload),
            Value::String((*signature).to_string()),
        ])
    }

    fn signing_input(&self) -> String {
        format!(
            "{}.{}",
            encode_bytes(self.header.value().as_bytes()),
            encode_bytes(self.payload.value().as_bytes())
        )
    }

    /// Signs the JWT with `signer`. Returns `false` if the signer refuses.
    pub fn sign<S>(&mut self, signer: S) -> bool
    where
        S: FnOnce(&str) -> Option<Vec<u8>>,
    {
        let message = self.signing_input();
        let Some(signature) = signer(&message) else {
            return false;
        };
        self.signature = Base64String::new(encode_bytes(&signature));
        true
    }

    /// Checks the signature with `verifier`. Returns `false` if the signature
    /// is not base64url.
    pub fn verify<V>(&self, verifier: V) -> bool
    where
        V: FnOnce(&str, &[u8]) -> bool,
    {
        let message = self.signing_input();
        let Some(signature) =
            base64url_decode(self.signature.value(), Base64UrlDecodePolicy::IgnorePadding)
        else {
            return false;
        };
        verifier(&message, &signature)
    }

    /// The compact form: header, payload and signature, joined by dots.
    pub fn serialize(&self) -> String {
        format!("{}.{}", self.signing_input(), self.signature.value())
    }
}

/// A selective disclosure, as `sdjwt::Disclosure`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Disclosure {
    /// The salt, base64url-encoded.
    pub salt: Base64String,
    /// The claim name.
    pub name: String,
    /// The claim value.
    pub value: String,
}

impl Disclosure {
    /// Reads `[salt, name, value]`. `From` in the C++.
    pub fn from_list(list: &List) -> Option<Self> {
        match list.as_slice() {
            [Value::String(salt), Value::String(name), Value::String(value)] => Some(Self {
                salt: Base64String::new(salt.as_str()),
                name: name.clone(),
                value: value.clone(),
            }),
            _ => None,
        }
    }

    /// A random salt of 32 bytes, base64url-encoded, from `rng`.
    pub fn create_salt(rng: &dyn SecureRandom) -> Base64String {
        Base64String::new(encode_bytes(&rand_bytes_as_array::<32>(rng)))
    }

    /// The disclosure as the JSON array `[salt, name, value]`. `WriteJson` of
    /// strings cannot fail, so the result is not optional.
    pub fn to_json(&self) -> JsonString {
        let list: List = vec![
            Value::String(self.salt.value().to_string()),
            Value::String(self.name.clone()),
            Value::String(self.value.clone()),
        ];
        JsonString::new(Value::List(list).to_json())
    }

    /// The disclosure, base64url-encoded.
    pub fn serialize(&self) -> Base64String {
        Base64String::new(encode_bytes(self.to_json().value().as_bytes()))
    }

    /// The base64url-encoded hash of the serialized disclosure.
    pub fn digest<H>(&self, hasher: H) -> Base64String
    where
        H: Fn(&str) -> Vec<u8>,
    {
        let disclosure = self.serialize();
        Base64String::new(encode_bytes(&hasher(disclosure.value())))
    }
}

/// An SD-JWT, as `sdjwt::SdJwt`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SdJwt {
    /// The issued JWT.
    pub jwt: Jwt,
    /// The disclosures, as JSON text.
    pub disclosures: Vec<JsonString>,
}

impl SdJwt {
    /// Builds an SD-JWT from the list that [`SdJwt::parse`] returns. `From`
    /// in the C++.
    pub fn from_list(list: &List) -> Option<Self> {
        let [Value::List(jwt), Value::List(disclosures)] = list.as_slice() else {
            return None;
        };
        let jwt = Jwt::from_list(jwt)?;
        let disclosures = disclosures
            .iter()
            .map(|disclosure| match disclosure {
                Value::String(text) => Some(JsonString::new(text.as_str())),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self { jwt, disclosures })
    }

    /// Splits an SD-JWT at its first `~`, and decodes the JWT and each
    /// disclosure. The list holds the JWT list and the disclosures.
    pub fn parse(sdjwt: &str) -> Option<List> {
        // First, split the token into the issued JWT and the disclosures.
        let (jwt, rest) = sdjwt.split_once('~')?;
        let jwt = Jwt::parse(jwt)?;

        let mut disclosures = List::new();
        if !rest.is_empty() {
            // The last `~` ends the last disclosure.
            let list = rest.strip_suffix('~')?;
            for disclosure in list.split('~') {
                if disclosure.is_empty() {
                    return None;
                }
                disclosures.push(Value::String(decode_json_text(disclosure)?));
            }
        }

        Some(vec![Value::List(jwt), Value::List(disclosures)])
    }

    /// Keeps the disclosures named in `selector`, in that order. Returns
    /// `None` if one of them is missing. If two disclosures have the same
    /// name, the first one wins.
    pub fn disclose(
        disclosures: &[(String, JsonString)],
        selector: &[String],
    ) -> Option<Vec<JsonString>> {
        // Implements the selective disclosure:
        // https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-13.html#name-disclosing-to-a-verifier
        let mut disclosures_by_name: HashMap<&str, &JsonString> = HashMap::new();
        for (name, json) in disclosures {
            disclosures_by_name.entry(name.as_str()).or_insert(json);
        }
        selector
            .iter()
            .map(|name| {
                disclosures_by_name
                    .get(name.as_str())
                    .map(|json| (*json).clone())
            })
            .collect()
    }

    /// The compact form: the JWT, then each disclosure, each followed by `~`.
    pub fn serialize(&self) -> String {
        let mut result = self.jwt.serialize();
        result.push('~');
        for disclosure in &self.disclosures {
            result.push_str(&encode_bytes(disclosure.value().as_bytes()));
            result.push('~');
        }
        result
    }

    /// Presents this SD-JWT to a verifier: keeps only the disclosures named in
    /// `fields`, and adds a key binding JWT for `aud`, `nonce` and `iat`,
    /// signed with `signer`. Returns `None` if one of `fields` is missing.
    pub fn present<H, S>(
        &self,
        fields: &[String],
        aud: &str,
        nonce: &str,
        iat: Time,
        hasher: H,
        signer: S,
    ) -> Option<SdJwtKb>
    where
        H: Fn(&str) -> Vec<u8>,
        S: FnOnce(&str) -> Option<Vec<u8>>,
    {
        // Disclosures that do not parse are skipped.
        let named_disclosures: Vec<(String, JsonString)> = self
            .disclosures
            .iter()
            .filter_map(|json| {
                let list = match Value::from_json(json.value())? {
                    Value::List(list) => list,
                    _ => return None,
                };
                let disclosure = Disclosure::from_list(&list)?;
                Some((disclosure.name, json.clone()))
            })
            .collect();

        let selected = Self::disclose(&named_disclosures, fields)?;
        let presentation = SdJwt {
            jwt: self.jwt.clone(),
            disclosures: selected,
        };
        SdJwtKb::create(&presentation, aud, nonce, iat, hasher, signer)
    }
}

/// An SD-JWT with a key binding JWT, as `sdjwt::SdJwtKb`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SdJwtKb {
    /// The SD-JWT.
    pub sd_jwt: SdJwt,
    /// The key binding JWT.
    pub kb_jwt: Jwt,
}

impl SdJwtKb {
    /// Splits the SD-JWT+KB at its last `~`, and parses both parts.
    pub fn parse(sdjwtkb: &str) -> Option<Self> {
        // The separator is also the end of the SD-JWT, so it is kept.
        let (sd_jwt, kb_jwt) = sdjwtkb.rsplit_once('~')?;
        let list = SdJwt::parse(&format!("{sd_jwt}~"))?;
        let sd_jwt = SdJwt::from_list(&list)?;
        let kb_list = Jwt::parse(kb_jwt)?;
        let kb_jwt = Jwt::from_list(&kb_list)?;
        Some(Self { sd_jwt, kb_jwt })
    }

    /// Creates the key binding JWT for `presentation`, and signs it with
    /// `signer`. `hasher` hashes the serialized presentation for `sd_hash`.
    pub fn create<H, S>(
        presentation: &SdJwt,
        aud: &str,
        nonce: &str,
        iat: Time,
        hasher: H,
        signer: S,
    ) -> Option<Self>
    where
        H: Fn(&str) -> Vec<u8>,
        S: FnOnce(&str) -> Option<Vec<u8>>,
    {
        let serialization = presentation.serialize();

        let header = Header::new("ES256", "kb+jwt", None, None);

        let payload = Payload {
            aud: aud.to_string(),
            nonce: nonce.to_string(),
            iat: Some(iat),
            sd_hash: Base64String::new(encode_bytes(&hasher(&serialization))),
            ..Payload::default()
        };

        let mut kb_jwt = Jwt {
            header: header.to_json(),
            payload: payload.to_json(),
            signature: Base64String::default(),
        };
        if !kb_jwt.sign(signer) {
            return None;
        }

        Some(Self {
            sd_jwt: presentation.clone(),
            kb_jwt,
        })
    }

    /// The compact form: the SD-JWT followed by the key binding JWT.
    pub fn serialize(&self) -> String {
        format!("{}{}", self.sd_jwt.serialize(), self.kb_jwt.serialize())
    }
}

#[cfg(test)]
mod tests;
