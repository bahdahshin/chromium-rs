// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/json/value_conversions.{h,cc}`: the WebAuthn
//! JSON form of the credential options and responses.
//!
//! The C++ functions return `base::Value`, and the response parsers return a
//! pair of the message and an error string. Here the parsers return a
//! `Result`, whose `Err` holds the same error string.
//!
//! The parsers of responses take the [`KeyLibrary`] that the attestation
//! object is parsed with.

use chromium_base::strings::{base64url_decode, base64url_encode, Base64UrlDecodePolicy};
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, List, Value};
use chromium_mojom::third_party::blink::public::mojom::webauthn::authenticator as mojom;
use chromium_mojom::url::mojom::origin::Origin;
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{
    CoseAlgorithmIdentifier, EXTENSION_LARGE_BLOB_SUPPORT_PREFERRED,
    EXTENSION_LARGE_BLOB_SUPPORT_REQUIRED, MAX_REQUEST_TIMEOUT, MIN_REQUEST_TIMEOUT, PUBLIC_KEY,
};
use device_fido_s1::fido_transport_protocol::{
    self as transport, convert_to_fido_transport_protocol, FidoTransportProtocol,
};
use device_fido_s4::attestation_object::AttestationObject;

/// `Base64UrlEncode`: base64url without trailing `=` padding.
fn base64url(input: &[u8]) -> String {
    base64url_encode(input, false)
}

/// `Base64UrlDecode` with `DISALLOW_PADDING`.
fn base64url_strict(input: &str) -> Option<Vec<u8>> {
    base64url_decode(input, Base64UrlDecodePolicy::DisallowPadding)
}

/// `Base64UrlDecodeStringKey`: the decoded value of `key`, or `None` if the key
/// is absent or its value does not decode.
fn base64url_string_key(dict: &Dict, key: &str) -> Option<Vec<u8>> {
    let data = find_string(dict, key)?;
    base64url_strict(data)
}

/// `Base64UrlDecodeOptionalStringKey`. The value may be absent, which is
/// `Some(None)`. It may also be a string that decodes, which is `Some(Some(_))`.
/// `None` is an error: the value is `null`, is not a string, or does not decode.
///
/// The WebAuthn IDL used `null` for omitted values, and the omission of the key
/// is accepted too.
fn base64url_optional_string_key(dict: &Dict, key: &str) -> Option<Option<Vec<u8>>> {
    let Some(value) = dict.get(key) else {
        return Some(None);
    };
    match value {
        Value::String(text) => base64url_strict(text).map(Some),
        _ => None,
    }
}

fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    match dict.get(key) {
        Some(Value::String(text)) => Some(text),
        _ => None,
    }
}

fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    match dict.get(key) {
        Some(Value::Bool(flag)) => Some(*flag),
        _ => None,
    }
}

fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    match dict.get(key) {
        Some(Value::Int(number)) => Some(*number),
        _ => None,
    }
}

fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    match dict.get(key) {
        Some(Value::Dict(inner)) => Some(inner),
        _ => None,
    }
}

fn find_list<'a>(dict: &'a Dict, key: &str) -> Option<&'a List> {
    match dict.get(key) {
        Some(Value::List(inner)) => Some(inner),
        _ => None,
    }
}

fn set(dict: &mut Dict, key: &str, value: impl Into<Value>) {
    dict.insert(key.to_string(), value.into());
}

/// `ParseCmtgKeys`. `Ok(None)` if the extension is absent, and `Err` with the
/// name of the field that failed.
fn parse_cmtg_keys(
    client_extension_results: Option<&Dict>,
) -> Result<Option<Vec<mojom::CmtgKeyResponse>>, String> {
    let Some(results) = client_extension_results else {
        return Ok(None);
    };
    let Some(cmtg_keys_value) = results.get("cmtgKeys") else {
        return Ok(None);
    };
    let Value::List(cmtg_keys) = cmtg_keys_value else {
        return Err("cmtgKeys".to_string());
    };
    let mut result = Vec::new();
    for (i, entry) in cmtg_keys.iter().enumerate() {
        let field_prefix = format!("cmtgKeys[{i}]");
        let Value::Dict(cmtg_key) = entry else {
            return Err(field_prefix);
        };
        let Some(key_value) = base64url_string_key(cmtg_key, "cmtgKey") else {
            return Err(format!("{field_prefix}.cmtgKey"));
        };
        let Some(signature) = base64url_string_key(cmtg_key, "signature") else {
            return Err(format!("{field_prefix}.signature"));
        };
        result.push(mojom::CmtgKeyResponse {
            cmtg_key: key_value,
            signature,
        });
    }
    Ok(Some(result))
}

/// `base::Value ToValue(const device::PublicKeyCredentialRpEntity&)`. The name
/// is required in the IDL and is a string in the mojo struct too.
fn rp_entity_to_value(relying_party: &mojom::PublicKeyCredentialRpEntity) -> Value {
    let mut value = Dict::new();
    set(&mut value, "id", relying_party.id.as_str());
    set(&mut value, "name", relying_party.name.as_str());
    Value::Dict(value)
}

/// `ToValue(const device::PublicKeyCredentialUserEntity&)`.
fn user_entity_to_value(user: &mojom::PublicKeyCredentialUserEntity) -> Value {
    let mut value = Dict::new();
    set(&mut value, "id", base64url(&user.id));
    set(&mut value, "name", user.name.as_str());
    set(&mut value, "displayName", user.display_name.as_str());
    Value::Dict(value)
}

/// `ToValue(const device::PublicKeyCredentialParams::CredentialInfo&)`.
fn credential_info_to_value(params: &mojom::PublicKeyCredentialParameters) -> Value {
    let mut value = Dict::new();
    set(&mut value, "type", credential_type_name(params.r#type));
    set(&mut value, "alg", params.algorithm_identifier);
    Value::Dict(value)
}

fn credential_type_name(credential_type: mojom::PublicKeyCredentialType) -> &'static str {
    match credential_type {
        mojom::PublicKeyCredentialType::PUBLIC_KEY => PUBLIC_KEY,
    }
}

/// The string form of a transport, as `ToString(FidoTransportProtocol)`.
fn transport_name(authenticator_transport: mojom::AuthenticatorTransport) -> &'static str {
    match authenticator_transport {
        mojom::AuthenticatorTransport::USB => transport::USB_HUMAN_INTERFACE_DEVICE,
        mojom::AuthenticatorTransport::NFC => transport::NEAR_FIELD_COMMUNICATION,
        mojom::AuthenticatorTransport::BLE => transport::BLUETOOTH_LOW_ENERGY,
        mojom::AuthenticatorTransport::HYBRID => transport::HYBRID,
        mojom::AuthenticatorTransport::INTERNAL => transport::INTERNAL,
        mojom::AuthenticatorTransport::SMART_CARD => transport::SMART_CARD,
    }
}

/// The mojo transport of a FIDO transport. `DeprecatedAoa` is never returned by
/// the parser, so it has no mojo value.
fn authenticator_transport_from_fido(
    protocol: FidoTransportProtocol,
) -> Option<mojom::AuthenticatorTransport> {
    match protocol {
        FidoTransportProtocol::UsbHumanInterfaceDevice => Some(mojom::AuthenticatorTransport::USB),
        FidoTransportProtocol::NearFieldCommunication => Some(mojom::AuthenticatorTransport::NFC),
        FidoTransportProtocol::BluetoothLowEnergy => Some(mojom::AuthenticatorTransport::BLE),
        FidoTransportProtocol::Hybrid => Some(mojom::AuthenticatorTransport::HYBRID),
        FidoTransportProtocol::Internal => Some(mojom::AuthenticatorTransport::INTERNAL),
        FidoTransportProtocol::SmartCard => Some(mojom::AuthenticatorTransport::SMART_CARD),
        FidoTransportProtocol::DeprecatedAoa => None,
    }
}

/// `ToValue(const device::PublicKeyCredentialDescriptor&)`.
fn descriptor_to_value(descriptor: &mojom::PublicKeyCredentialDescriptor) -> Value {
    let mut value = Dict::new();
    set(&mut value, "type", credential_type_name(descriptor.r#type));
    set(&mut value, "id", base64url(&descriptor.id));
    let transports: List = descriptor
        .transports
        .iter()
        .map(|&t| Value::from(transport_name(t)))
        .collect();
    if !transports.is_empty() {
        set(&mut value, "transports", transports);
    }
    Value::Dict(value)
}

/// `ToValue(device::AuthenticatorAttachment)`. `NO_PREFERENCE` (kAny) has no
/// value: the caller omits the key, so `None` is returned for it.
fn authenticator_attachment_value(attachment: mojom::AuthenticatorAttachment) -> Option<Value> {
    match attachment {
        mojom::AuthenticatorAttachment::CROSS_PLATFORM => Some(Value::from("cross-platform")),
        mojom::AuthenticatorAttachment::PLATFORM => Some(Value::from("platform")),
        // C++ NOTREACHED(). Callers omit the key for kAny.
        mojom::AuthenticatorAttachment::NO_PREFERENCE => None,
    }
}

fn resident_key_value(requirement: mojom::ResidentKeyRequirement) -> Value {
    Value::from(match requirement {
        mojom::ResidentKeyRequirement::DISCOURAGED => "discouraged",
        mojom::ResidentKeyRequirement::PREFERRED => "preferred",
        mojom::ResidentKeyRequirement::REQUIRED => "required",
    })
}

/// `device::ToString(UserVerificationRequirement)`.
fn user_verification_value(requirement: mojom::UserVerificationRequirement) -> Value {
    Value::from(match requirement {
        mojom::UserVerificationRequirement::REQUIRED => "required",
        mojom::UserVerificationRequirement::PREFERRED => "preferred",
        mojom::UserVerificationRequirement::DISCOURAGED => "discouraged",
    })
}

/// `ToValue(const device::AuthenticatorSelectionCriteria&)`.
fn authenticator_selection_to_value(selection: &mojom::AuthenticatorSelectionCriteria) -> Value {
    let mut value = Dict::new();
    if selection.authenticator_attachment != mojom::AuthenticatorAttachment::NO_PREFERENCE {
        if let Some(attachment) = authenticator_attachment_value(selection.authenticator_attachment)
        {
            set(&mut value, "authenticatorAttachment", attachment);
        }
    }
    set(
        &mut value,
        "residentKey",
        resident_key_value(selection.resident_key),
    );
    set(
        &mut value,
        "userVerification",
        user_verification_value(selection.user_verification),
    );
    Value::Dict(value)
}

/// `ToValue(device::AttestationConveyancePreference)`.
fn attestation_value(preference: mojom::AttestationConveyancePreference) -> Value {
    Value::from(match preference {
        mojom::AttestationConveyancePreference::NONE => "none",
        mojom::AttestationConveyancePreference::INDIRECT => "indirect",
        mojom::AttestationConveyancePreference::DIRECT => "direct",
        mojom::AttestationConveyancePreference::ENTERPRISE => "enterprise",
    })
}

/// `ToValue(const blink::mojom::RemoteDesktopClientOverride&)`.
fn remote_desktop_override_to_value(
    remote_desktop_client_override: &mojom::RemoteDesktopClientOverride,
) -> Value {
    let mut value = Dict::new();
    set(
        &mut value,
        "origin",
        serialize_origin(&remote_desktop_client_override.origin),
    );
    set(
        &mut value,
        "sameOriginWithAncestors",
        remote_desktop_client_override.same_origin_with_ancestors,
    );
    Value::Dict(value)
}

/// `url::Origin::Serialize` of a mojo origin. An opaque origin is `null`. The
/// port is left out when it is the default one of the scheme.
fn serialize_origin(origin: &Origin) -> String {
    if origin.nonce_if_opaque.is_some() {
        return "null".to_string();
    }
    let default_port = match origin.scheme.as_str() {
        "http" | "ws" => 80,
        "https" | "wss" => 443,
        "ftp" => 21,
        _ => 0,
    };
    if origin.port == 0 || origin.port == default_port {
        format!("{}://{}", origin.scheme, origin.host)
    } else {
        format!("{}://{}:{}", origin.scheme, origin.host, origin.port)
    }
}

/// `ToValue(blink::mojom::ProtectionPolicy)`. `UNSPECIFIED` (C++ NOTREACHED())
/// has no value, and the caller does not pass it.
fn protection_policy_value(policy: mojom::ProtectionPolicy) -> Option<Value> {
    match policy {
        mojom::ProtectionPolicy::UNSPECIFIED => None,
        mojom::ProtectionPolicy::NONE => Some(Value::from("userVerificationOptional")),
        mojom::ProtectionPolicy::UV_OR_CRED_ID_REQUIRED => {
            Some(Value::from("userVerificationOptionalWithCredentialIDList"))
        }
        mojom::ProtectionPolicy::UV_REQUIRED => Some(Value::from("userVerificationRequired")),
    }
}

/// `ToValue(device::LargeBlobSupport)`. `NOT_REQUESTED` (C++ NOTREACHED()) has
/// no value, and the caller does not pass it.
fn large_blob_support_value(support: mojom::LargeBlobSupport) -> Option<Value> {
    match support {
        mojom::LargeBlobSupport::NOT_REQUESTED => None,
        mojom::LargeBlobSupport::REQUIRED => {
            Some(Value::from(EXTENSION_LARGE_BLOB_SUPPORT_REQUIRED))
        }
        mojom::LargeBlobSupport::PREFERRED => {
            Some(Value::from(EXTENSION_LARGE_BLOB_SUPPORT_PREFERRED))
        }
    }
}

fn strings_to_value(strings: &[String]) -> Value {
    Value::List(strings.iter().map(|s| Value::from(s.as_str())).collect())
}

/// `ToValue(const std::vector<blink::mojom::Hint>&)`.
fn hints_to_value(hints: &[mojom::Hint]) -> Value {
    Value::List(
        hints
            .iter()
            .map(|hint| {
                Value::from(match hint {
                    mojom::Hint::SECURITY_KEY => "security-key",
                    mojom::Hint::HYBRID => "hybrid",
                    mojom::Hint::CLIENT_DEVICE => "client-device",
                })
            })
            .collect(),
    )
}

/// `FidoTransportProtocolFromValue`: `None` for a value that is not a string or
/// not a known transport.
fn fido_transport_from_value(value: &Value) -> Option<FidoTransportProtocol> {
    match value {
        Value::String(text) => convert_to_fido_transport_protocol(text),
        _ => None,
    }
}

/// `OptionalAuthenticatorAttachmentFromValue`. `Some(NO_PREFERENCE)` if the key
/// is absent, and `None` for a value that is not one of the two attachments.
fn optional_attachment_from_value(value: Option<&Value>) -> Option<mojom::AuthenticatorAttachment> {
    let Some(value) = value else {
        // PublicKeyCredential.authenticatorAttachment can be omitted, which is
        // equivalent to `AuthenticatorAttachment::kAny`.
        return Some(mojom::AuthenticatorAttachment::NO_PREFERENCE);
    };
    match value {
        Value::String(name) if name == "platform" => Some(mojom::AuthenticatorAttachment::PLATFORM),
        Value::String(name) if name == "cross-platform" => {
            Some(mojom::AuthenticatorAttachment::CROSS_PLATFORM)
        }
        _ => None,
    }
}

/// `ToValue(const blink::mojom::PRFValuesPtr&)`.
fn prf_values_to_value(prf_input: &mojom::PRFValues) -> Value {
    let mut prf_value = Dict::new();
    set(&mut prf_value, "first", base64url(&prf_input.first));
    if let Some(second) = &prf_input.second {
        set(&mut prf_value, "second", base64url(second));
    }
    Value::Dict(prf_value)
}

/// `ToValue(const blink::mojom::AllAcceptedCredentialsOptions&)`.
fn all_accepted_credentials_to_value(options: &mojom::AllAcceptedCredentialsOptions) -> Dict {
    let mut value = Dict::new();
    set(&mut value, "userId", base64url(&options.user_id));
    let ids: List = options
        .all_accepted_credentials_ids
        .iter()
        .map(|id| Value::from(base64url(id)))
        .collect();
    set(&mut value, "allAcceptedCredentialIds", ids);
    value
}

/// `ToValue(const blink::mojom::CurrentUserDetailsOptions&)`.
fn current_user_details_to_value(options: &mojom::CurrentUserDetailsOptions) -> Dict {
    let mut value = Dict::new();
    set(&mut value, "userId", base64url(&options.user_id));
    set(&mut value, "name", options.name.as_str());
    set(&mut value, "displayName", options.display_name.as_str());
    value
}

/// `adjustTimeout`: clamps a timeout in milliseconds to the range of
/// `device::kMinRequestTimeout` and `device::kMaxRequestTimeout`.
fn adjust_timeout(timeout: i32) -> i32 {
    let min_timeout_ms = MIN_REQUEST_TIMEOUT.in_millis() as i32;
    let max_timeout_ms = MAX_REQUEST_TIMEOUT.in_millis() as i32;
    min_timeout_ms.max(max_timeout_ms.min(timeout))
}

/// The timeout field of the JSON: the timeout in milliseconds, clamped.
fn timeout_value(timeout: TimeDelta) -> Value {
    // The C++ converts the int64 milliseconds to int, which wraps the same way.
    Value::from(adjust_timeout(timeout.in_millis() as i32))
}

/// `ToValue(const blink::mojom::PublicKeyCredentialCreationOptionsPtr&)`.
pub fn creation_options_to_value(options: &mojom::PublicKeyCredentialCreationOptions) -> Value {
    let mut value = Dict::new();
    set(&mut value, "rp", rp_entity_to_value(&options.relying_party));
    set(&mut value, "user", user_entity_to_value(&options.user));
    set(&mut value, "challenge", base64url(&options.challenge));
    let public_key_parameters: List = options
        .public_key_parameters
        .iter()
        .map(credential_info_to_value)
        .collect();
    set(&mut value, "pubKeyCredParams", public_key_parameters);
    let exclude_credentials: List = options
        .exclude_credentials
        .iter()
        .map(descriptor_to_value)
        .collect();
    set(&mut value, "excludeCredentials", exclude_credentials);
    if let Some(selection) = &options.authenticator_selection {
        set(
            &mut value,
            "authenticatorSelection",
            authenticator_selection_to_value(selection),
        );
    }
    if !options.hints.is_empty() {
        set(&mut value, "hints", hints_to_value(&options.hints));
    }
    set(
        &mut value,
        "attestation",
        attestation_value(options.attestation),
    );

    if !options.attestation_formats.is_empty() {
        set(
            &mut value,
            "attestationFormats",
            strings_to_value(&options.attestation_formats),
        );
    }

    if let Some(timeout) = options.timeout {
        set(&mut value, "timeout", timeout_value(timeout));
    }

    let mut extensions = Dict::new();

    if options.hmac_create_secret {
        set(&mut extensions, "hmacCreateSecret", true);
    }

    if options.protection_policy != mojom::ProtectionPolicy::UNSPECIFIED {
        if let Some(policy) = protection_policy_value(options.protection_policy) {
            set(&mut extensions, "credentialProtectionPolicy", policy);
        }
        set(
            &mut extensions,
            "enforceCredentialProtectionPolicy",
            options.enforce_protection_policy,
        );
    }

    if let Some(appid_exclude) = &options.appid_exclude {
        set(&mut extensions, "appIdExclude", appid_exclude.as_str());
    }

    if options.cred_props {
        set(&mut extensions, "credProps", true);
    }

    if options.large_blob_enable != mojom::LargeBlobSupport::NOT_REQUESTED {
        if let Some(support) = large_blob_support_value(options.large_blob_enable) {
            let mut large_blob_value = Dict::new();
            set(&mut large_blob_value, "support", support);
            set(&mut extensions, "largeBlob", large_blob_value);
        }
    }

    if let Some(cred_blob) = &options.cred_blob {
        set(&mut extensions, "credBlob", base64url(cred_blob));
    }

    if options.min_pin_length_requested {
        set(&mut extensions, "minPinLength", true);
    }

    if let Some(override_value) = &options.remote_desktop_client_override {
        set(
            &mut extensions,
            "remoteDesktopClientOverride",
            remote_desktop_override_to_value(override_value),
        );
    }

    if options.prf_enable {
        let mut prf_value = Dict::new();
        if let Some(prf_input) = &options.prf_input {
            set(&mut prf_value, "eval", prf_values_to_value(prf_input));
        }
        set(&mut extensions, "prf", prf_value);
    }

    if options.cmtg_key {
        set(&mut extensions, "cmtgKeys", true);
    }

    // On Android, requests with the payments extension should not be forwarded
    // to CredMan, but they might still be sent to an enclave.
    if options.is_payment_credential_creation {
        let mut payments_value = Dict::new();
        set(&mut payments_value, "isPayment", true);
        set(&mut extensions, "payment", payments_value);
    }

    if !extensions.is_empty() {
        set(&mut value, "extensions", extensions);
    }

    Value::Dict(value)
}

/// `ToValue(const blink::mojom::PublicKeyCredentialRequestOptionsPtr&)`.
pub fn request_options_to_value(options: &mojom::PublicKeyCredentialRequestOptions) -> Value {
    let mut value = Dict::new();
    set(&mut value, "challenge", base64url(&options.challenge));
    set(&mut value, "rpId", options.relying_party_id.as_str());

    let allow_credentials: List = options
        .allow_credentials
        .iter()
        .map(descriptor_to_value)
        .collect();
    set(&mut value, "allowCredentials", allow_credentials);

    set(
        &mut value,
        "userVerification",
        user_verification_value(options.user_verification),
    );
    if !options.hints.is_empty() {
        set(&mut value, "hints", hints_to_value(&options.hints));
    }

    if let Some(timeout) = options.timeout {
        set(&mut value, "timeout", timeout_value(timeout));
    }

    let mut extensions = Dict::new();
    let inputs = &options.extensions;

    if let Some(appid) = &inputs.appid {
        set(&mut extensions, "appid", appid.as_str());
    }

    if inputs.get_cred_blob {
        set(&mut extensions, "getCredBlob", true);
    }

    if inputs.large_blob_read || inputs.large_blob_write.is_some() {
        let mut large_blob_value = Dict::new();
        if inputs.large_blob_read {
            set(&mut large_blob_value, "read", true);
        }
        if let Some(write) = &inputs.large_blob_write {
            set(&mut large_blob_value, "write", base64url(write));
        }
        set(&mut extensions, "largeBlob", large_blob_value);
    }

    if let Some(override_value) = &inputs.remote_desktop_client_override {
        set(
            &mut extensions,
            "remoteDesktopClientOverride",
            remote_desktop_override_to_value(override_value),
        );
    }

    if !inputs.prf_inputs.is_empty() {
        let mut prf_value = Dict::new();
        let mut eval_by_cred = Dict::new();
        let mut is_first = true;
        for prf_input in &inputs.prf_inputs {
            // The first element of `prf_inputs` may be a default, which applies
            // when no specific credential ID matches. All other values must
            // specify the credential ID that they apply to.
            match &prf_input.id {
                None => {
                    assert!(
                        is_first,
                        "CHECK failed: only the first PRF input may have no id"
                    );
                    set(&mut prf_value, "eval", prf_values_to_value(prf_input));
                }
                Some(id) => {
                    set(
                        &mut eval_by_cred,
                        &base64url(id),
                        prf_values_to_value(prf_input),
                    );
                }
            }
            is_first = false;
        }
        if !eval_by_cred.is_empty() {
            set(&mut prf_value, "evalByCredential", eval_by_cred);
        }
        set(&mut extensions, "prf", prf_value);
    }

    if let Some(url) = &inputs.cross_device_fallback_url {
        set(&mut extensions, "crossDeviceFallbackUrl", url.url.as_str());
    }

    if inputs.cmtg_key {
        set(&mut extensions, "cmtgKeys", true);
    }

    if !extensions.is_empty() {
        set(&mut value, "extensions", extensions);
    }

    Value::Dict(value)
}

/// `ToValue(const blink::mojom::PublicKeyCredentialReportOptionsPtr&)`. `None`
/// when no option is set, which the C++ does not allow (NOTREACHED()).
pub fn report_options_to_value(options: &mojom::PublicKeyCredentialReportOptions) -> Option<Value> {
    let mut value = if let Some(all_accepted) = &options.all_accepted_credentials {
        all_accepted_credentials_to_value(all_accepted)
    } else if let Some(current_user) = &options.current_user_details {
        current_user_details_to_value(current_user)
    } else if let Some(credential_id) = &options.unknown_credential_id {
        let mut value = Dict::new();
        set(&mut value, "credentialId", base64url(credential_id));
        value
    } else {
        return None;
    };
    set(&mut value, "rpId", options.relying_party_id.as_str());
    Some(Value::Dict(value))
}

/// `ParsePRFResults`. The `first` value must be 32 bytes, and `second` too if
/// it is present.
fn parse_prf_results(results: &Dict) -> Option<mojom::PRFValues> {
    let first = base64url_string_key(results, "first")?;
    if first.len() != 32 {
        return None;
    }
    let second = base64url_optional_string_key(results, "second")?;
    if second.as_ref().is_some_and(|bytes| bytes.len() != 32) {
        return None;
    }
    Some(mojom::PRFValues {
        id: None,
        first,
        second,
    })
}

/// `InvalidMakeCredentialField` and `InvalidGetAssertionField`.
fn invalid_field(field_name: &str) -> String {
    format!("field missing or invalid: {field_name}")
}

/// `MakeCredentialResponseFromValue`. The input is the WebAuthn
/// `RegistrationResponseJSON`. `Err` holds the error string of the C++ pair.
pub fn make_credential_response_from_value<L: KeyLibrary>(
    lib: &L,
    value: &Value,
) -> Result<mojom::MakeCredentialAuthenticatorResponse, String> {
    let Value::Dict(dict) = value else {
        return Err("value is not a dict".to_string());
    };

    let Some(kind) = find_string(dict, "type") else {
        return Err(invalid_field("type"));
    };
    if kind != PUBLIC_KEY {
        return Err(invalid_field("type"));
    }

    let mut response = mojom::MakeCredentialAuthenticatorResponse::default();
    let mut info = mojom::CommonCredentialInfo::default();

    let Some(id) = find_string(dict, "id") else {
        return Err(invalid_field("id"));
    };
    info.id = id.to_string();
    let Some(raw_id) = base64url_string_key(dict, "rawId") else {
        return Err(invalid_field("rawId"));
    };
    info.raw_id = raw_id;

    let Some(authenticator_attachment) =
        optional_attachment_from_value(dict.get("authenticatorAttachment"))
    else {
        return Err(invalid_field("authenticatorAttachment"));
    };
    response.authenticator_attachment = authenticator_attachment;

    let Some(attestation_response) = find_dict(dict, "response") else {
        return Err(invalid_field("response"));
    };

    let Some(attestation_object) = base64url_string_key(attestation_response, "attestationObject")
    else {
        return Err(invalid_field("attestationObject"));
    };

    let Some(fields) = AttestationObject::parse_for_response_fields(
        lib,
        attestation_object,
        /*attestation_acceptable=*/ true,
    ) else {
        return Err(invalid_field("attestationObject"));
    };
    response.attestation_object = fields.attestation_object_bytes;

    // These fields are checked against the calculated values to ensure that
    // bugs in providers don't sneak in.
    let Some(public_key_algo) = find_int(attestation_response, "publicKeyAlgorithm") else {
        return Err(invalid_field("publicKeyAlgorithm"));
    };
    if public_key_algo != fields.public_key_algo {
        return Err(invalid_field("publicKeyAlgorithm"));
    }
    response.public_key_algo = public_key_algo;

    let Some(authenticator_data) = base64url_string_key(attestation_response, "authenticatorData")
    else {
        return Err(invalid_field("authenticatorData"));
    };
    if authenticator_data != fields.authenticator_data {
        return Err(invalid_field("authenticatorData"));
    }
    info.authenticator_data = authenticator_data;

    let Some(opt_public_key) = base64url_optional_string_key(attestation_response, "publicKey")
    else {
        return Err(invalid_field("publicKey"));
    };
    if let Some(public_key) = &opt_public_key {
        response.public_key_der = Some(public_key.clone());
    }
    // For P-256 and Ed25519 keys, providers must be able to provide the
    // publicKey.
    let algo_needs_key = response.public_key_algo == CoseAlgorithmIdentifier::Es256 as i32
        || response.public_key_algo == CoseAlgorithmIdentifier::EdDsa as i32;
    if algo_needs_key && opt_public_key.is_none() {
        return Err(invalid_field("publicKey"));
    }
    // For any key, providers must calculate the same key as us.
    if let (Some(calculated), Some(provided)) = (&fields.public_key_der, &opt_public_key) {
        if calculated != provided {
            return Err(invalid_field("publicKey"));
        }
    }

    // Providers can return an empty clientDataJson when it knows it will be
    // overridden by the caller.
    if let Some(client_data_json) = base64url_string_key(attestation_response, "clientDataJSON") {
        info.client_data_json = client_data_json;
    }

    let Some(transports) = find_list(attestation_response, "transports") else {
        return Err(invalid_field("transports"));
    };
    for transport_name in transports {
        // Unknown transports are ignored because new transport values might be
        // introduced in the future.
        if let Some(protocol) = fido_transport_from_value(transport_name) {
            if let Some(mojo) = authenticator_transport_from_fido(protocol) {
                response.transports.push(mojo);
            }
        }
    }

    let Some(client_extension_results) = find_dict(dict, "clientExtensionResults") else {
        return Err(invalid_field("clientExtensionResults"));
    };
    if let Some(cred_blob) = find_bool(client_extension_results, "credBlob") {
        response.echo_cred_blob = true;
        response.cred_blob = cred_blob;
    }
    if let Some(cred_props) = find_dict(client_extension_results, "credProps") {
        response.echo_cred_props = true;
        if let Some(rk) = find_bool(cred_props, "rk") {
            response.has_cred_props_rk = true;
            response.cred_props_rk = rk;
        }
    }
    if let Some(hmac_create_secret) = find_bool(client_extension_results, "hmacCreateSecret") {
        response.echo_hmac_create_secret = true;
        response.hmac_create_secret = hmac_create_secret;
    }
    if let Some(large_blob) = find_dict(client_extension_results, "largeBlob") {
        response.echo_large_blob = true;
        let Some(supported) = find_bool(large_blob, "supported") else {
            return Err(invalid_field("largeBlob"));
        };
        response.supports_large_blob = supported;
    }
    if let Some(prf) = find_dict(client_extension_results, "prf") {
        response.echo_prf = true;
        let Some(enabled) = find_bool(prf, "enabled") else {
            return Err(invalid_field("prf"));
        };
        response.prf = enabled;

        if let Some(results) = find_dict(prf, "results") {
            let Some(prf_results) = parse_prf_results(results) else {
                return Err(invalid_field("prf"));
            };
            response.prf_results = Some(prf_results);
        }
    }

    let cmtg_keys =
        parse_cmtg_keys(Some(client_extension_results)).map_err(|field| invalid_field(&field))?;
    response.cmtg_keys = cmtg_keys;

    response.info = info;
    Ok(response)
}

/// `GetAssertionResponseFromValue`. The input is the WebAuthn
/// `AuthenticationResponseJSON`. `Err` holds the error string of the C++ pair.
pub fn get_assertion_response_from_value(
    value: &Value,
) -> Result<mojom::GetAssertionAuthenticatorResponse, String> {
    let Value::Dict(dict) = value else {
        return Err("value is not a dict".to_string());
    };

    let Some(kind) = find_string(dict, "type") else {
        return Err(invalid_field("type"));
    };
    if kind != PUBLIC_KEY {
        return Err(invalid_field("type"));
    }

    let mut response = mojom::GetAssertionAuthenticatorResponse::default();
    let mut info = mojom::CommonCredentialInfo::default();
    let mut extensions = mojom::AuthenticationExtensionsClientOutputs::default();

    let Some(id) = find_string(dict, "id") else {
        return Err(invalid_field("id"));
    };
    info.id = id.to_string();
    let Some(raw_id) = base64url_string_key(dict, "rawId") else {
        return Err(invalid_field("rawId"));
    };
    info.raw_id = raw_id;

    let Some(authenticator_attachment) =
        optional_attachment_from_value(dict.get("authenticatorAttachment"))
    else {
        return Err(invalid_field("authenticatorAttachment"));
    };
    response.authenticator_attachment = authenticator_attachment;

    let Some(assertion_response) = find_dict(dict, "response") else {
        return Err(invalid_field("response"));
    };

    // Providers can return an empty clientDataJson when it knows it will be
    // overridden by the caller.
    if let Some(client_data_json) = base64url_string_key(assertion_response, "clientDataJSON") {
        info.client_data_json = client_data_json;
    }

    let Some(authenticator_data) = base64url_string_key(assertion_response, "authenticatorData")
    else {
        return Err(invalid_field("authenticatorData"));
    };
    info.authenticator_data = authenticator_data;

    let Some(signature) = base64url_string_key(assertion_response, "signature") else {
        return Err(invalid_field("signature"));
    };
    response.signature = signature;

    let Some(opt_user_handle) = base64url_optional_string_key(assertion_response, "userHandle")
    else {
        return Err(invalid_field("userHandle"));
    };
    response.user_handle = opt_user_handle;

    let Some(client_extension_results) = find_dict(dict, "clientExtensionResults") else {
        return Err(invalid_field("clientExtensionResults"));
    };
    if let Some(app_id) = find_bool(client_extension_results, "appid") {
        extensions.echo_appid_extension = true;
        extensions.appid_extension = app_id;
    }
    if client_extension_results.contains_key("getCredBlob") {
        let Some(cred_blob) = base64url_string_key(client_extension_results, "getCredBlob") else {
            return Err(invalid_field("credBlob"));
        };
        extensions.get_cred_blob = Some(cred_blob);
    }
    if let Some(large_blob) = find_dict(client_extension_results, "largeBlob") {
        extensions.echo_large_blob = true;
        if large_blob.contains_key("blob") {
            let Some(blob) = base64url_string_key(large_blob, "blob") else {
                return Err(invalid_field("largeBlob"));
            };
            extensions.large_blob = Some(blob);
        }
        if let Some(written) = find_bool(large_blob, "written") {
            extensions.echo_large_blob_written = true;
            extensions.large_blob_written = written;
        }
    }
    if let Some(prf) = find_dict(client_extension_results, "prf") {
        if let Some(results) = find_dict(prf, "results") {
            let Some(prf_results) = parse_prf_results(results) else {
                return Err(invalid_field("prf"));
            };
            extensions.echo_prf = true;
            extensions.prf_results = Some(prf_results);
        }
    }

    if let Some(cross_device_fallback_url) =
        find_bool(client_extension_results, "crossDeviceFallbackUrl")
    {
        extensions.cross_device_fallback_url = Some(cross_device_fallback_url);
    }

    let cmtg_keys =
        parse_cmtg_keys(Some(client_extension_results)).map_err(|field| invalid_field(&field))?;
    extensions.cmtg_keys = cmtg_keys;

    response.info = info;
    response.extensions = extensions;
    Ok(response)
}

#[cfg(test)]
mod tests;
