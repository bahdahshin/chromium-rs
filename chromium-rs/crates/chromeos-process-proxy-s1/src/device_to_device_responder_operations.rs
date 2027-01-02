// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/device_to_device_responder_operations.h`
//! and `.cc`.
//!
//! The C++ uses the messages of `third_party/securemessage` and
//! `third_party/ukey2`, which are not in the source tree. The `securemessage`
//! enums and the `Header` are associated items of
//! [`SecureMessageSchemes`], which the caller gives. The ukey2 messages are
//! read and written by the small wire codec in this file, with the field
//! numbers of `device_to_device_messages.proto`.
//!
//! Messages are bytes here, so they stay `Vec<u8>`. The decryption key id of
//! the delegate is text in `chromeos-ash-s17`, so the serialized
//! `ResponderHello` is put into it one byte per character (see
//! `bytes_as_key_id`).

use std::rc::Rc;

use chromeos_ash_s1::pa_log;
use chromeos_ash_s17::secure_message_delegate::{
    CreateOptions, SecureMessageDelegate, UnwrapOptions,
};
use chromeos_ash_s41::session_keys::SessionKeys;
use chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_api::{
    GcmMetadata, MessageType,
};
use chromium_proto::wire::Message as _;
use crypto_s1::primitives::Primitives;

/// `kPayloadFiller`: the payload of the innermost message.
const PAYLOAD_FILLER: &[u8] = b"\xae";
/// `kGcmMetadataVersion`.
const GCM_METADATA_VERSION: i32 = 1;
/// `kD2DProtocolVersion`.
const D2D_PROTOCOL_VERSION: i32 = 1;

/// The schemes and the header of the `securemessage` library. The values are
/// the ones that the C++ uses.
pub trait SecureMessageSchemes: SecureMessageDelegate {
    /// `securemessage::NONE`.
    fn encryption_none() -> Self::EncScheme;
    /// `securemessage::AES_256_CBC`.
    fn encryption_aes_256_cbc() -> Self::EncScheme;
    /// `securemessage::HMAC_SHA256`.
    fn signature_hmac_sha256() -> Self::SigScheme;
    /// `securemessage::ECDSA_P256_SHA256`.
    fn signature_ecdsa_p256_sha256() -> Self::SigScheme;
    /// `securemessage::Header::public_metadata()`.
    fn public_metadata(header: &Self::Header) -> &[u8];
}

/// `DeviceToDeviceResponderOperations::ValidationCallback`.
pub type ValidationCallback = Box<dyn FnOnce(bool)>;
/// `DeviceToDeviceResponderOperations::MessageCallback`. It gets the serialized
/// message, or nothing on failure.
pub type MessageCallback = Box<dyn FnOnce(Vec<u8>)>;
/// `DeviceToDeviceResponderOperations::ValidateHelloCallback`. It gets the
/// validation outcome, and the initiator's public key if the outcome is true.
pub type ValidateHelloCallback = Box<dyn FnOnce(bool, Vec<u8>)>;

/// One field of a protocol buffer message, as read from the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WireValue<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

/// Reads the fields of a protocol buffer in order. Fields of another wire type
/// are skipped, as unknown fields are. Returns `None` if the data is cut off or
/// not valid. Group fields are not valid here.
fn read_fields(data: &[u8]) -> Option<Vec<(u32, WireValue<'_>)>> {
    let mut fields = Vec::new();
    let mut rest = data;
    while !rest.is_empty() {
        let (tag, after_tag) = read_varint(rest)?;
        rest = after_tag;
        let number = u32::try_from(tag >> 3).ok()?;
        if number == 0 {
            return None;
        }
        match tag & 7 {
            0 => {
                let (value, after) = read_varint(rest)?;
                rest = after;
                fields.push((number, WireValue::Varint(value)));
            }
            1 => {
                rest = rest.get(8..)?;
            }
            2 => {
                let (length, after) = read_varint(rest)?;
                let length = usize::try_from(length).ok()?;
                let bytes = after.get(..length)?;
                rest = &after[length..];
                fields.push((number, WireValue::Bytes(bytes)));
            }
            5 => {
                rest = rest.get(4..)?;
            }
            _ => return None,
        }
    }
    Some(fields)
}

/// Reads a base-128 varint. Returns the value and the rest of the data.
fn read_varint(data: &[u8]) -> Option<(u64, &[u8])> {
    let mut value: u64 = 0;
    for (index, byte) in data.iter().enumerate().take(10) {
        let shift = 7 * index as u32;
        value |= u64::from(byte & 0x7f).checked_shl(shift)?;
        if byte & 0x80 == 0 {
            return Some((value, &data[index + 1..]));
        }
    }
    None
}

/// Writes a varint.
fn write_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Writes a length-delimited field.
fn write_bytes_field(out: &mut Vec<u8>, number: u32, bytes: &[u8]) {
    write_varint(out, u64::from(number) << 3 | 2);
    write_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

/// Writes a varint field.
fn write_varint_field(out: &mut Vec<u8>, number: u32, value: i32) {
    write_varint(out, u64::from(number) << 3);
    // int32 fields are written as the 64-bit two's complement of their value.
    write_varint(out, i64::from(value) as u64);
}

/// The last varint of a field, as an `int32`. The default is 0.
fn last_int32(fields: &[(u32, WireValue<'_>)], number: u32) -> i32 {
    fields
        .iter()
        .rev()
        .find_map(|(n, value)| match value {
            WireValue::Varint(v) if *n == number => Some(*v as i64 as i32),
            _ => None,
        })
        .unwrap_or(0)
}

/// The last bytes of a field. The default is empty, and it is also what a
/// field that is present and empty gives.
fn last_bytes<'a>(fields: &[(u32, WireValue<'a>)], number: u32) -> Option<&'a [u8]> {
    fields.iter().rev().find_map(|(n, value)| match value {
        WireValue::Bytes(b) if *n == number => Some(*b),
        _ => None,
    })
}

/// `InitiatorHello`: the protocol version, and the public key, which is a
/// `GenericPublicKey` message (field 2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct InitiatorHello {
    protocol_version: i32,
    public_dh_key: Vec<u8>,
}

impl InitiatorHello {
    /// `ParseFromString`. Returns `None` if the data is not valid.
    fn parse(data: &[u8]) -> Option<Self> {
        let fields = read_fields(data)?;
        Some(Self {
            protocol_version: last_int32(&fields, 1),
            public_dh_key: last_bytes(&fields, 2).unwrap_or_default().to_vec(),
        })
    }
}

/// Builds a `ResponderHello` from its serialized key. Returns `None` if the key
/// is not a valid message, as `mutable_public_dh_key()->ParseFromString` fails.
fn serialize_responder_hello(session_public_key: &[u8]) -> Option<Vec<u8>> {
    read_fields(session_public_key)?;
    let mut out = Vec::new();
    write_varint_field(&mut out, 1, D2D_PROTOCOL_VERSION);
    // Setting a message field makes it present, even when it is empty.
    write_bytes_field(&mut out, 2, session_public_key);
    Some(out)
}

/// `DeviceToDeviceMessage`: the message (field 1) and the sequence number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct DeviceToDeviceMessage {
    message: Vec<u8>,
    sequence_number: i32,
}

impl DeviceToDeviceMessage {
    /// `ParseFromString`. Returns `None` if the data is not valid.
    fn parse(data: &[u8]) -> Option<Self> {
        let fields = read_fields(data)?;
        Some(Self {
            message: last_bytes(&fields, 1).unwrap_or_default().to_vec(),
            sequence_number: last_int32(&fields, 2),
        })
    }

    /// `SerializeAsString()`.
    fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::new();
        write_bytes_field(&mut out, 1, &self.message);
        write_varint_field(&mut out, 2, self.sequence_number);
        out
    }
}

/// Stores serialized bytes in the text field of the delegate, one byte per
/// character, so that every byte is kept.
fn bytes_as_key_id(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

/// `GcmMetadata` of `cryptauth_api`, serialized.
fn serialize_gcm_metadata(message_type: MessageType) -> Vec<u8> {
    let metadata = GcmMetadata {
        r#type: Some(message_type),
        version: Some(GCM_METADATA_VERSION),
        ..Default::default()
    };
    metadata.encode()
}

/// `OnHelloMessageUnwrapped`.
fn on_hello_message_unwrapped(
    callback: ValidateHelloCallback,
    verified: bool,
    header_public_metadata: &[u8],
) {
    match InitiatorHello::parse(header_public_metadata) {
        Some(hello) if verified && hello.protocol_version == D2D_PROTOCOL_VERSION => {
            callback(true, hello.public_dh_key)
        }
        _ => callback(false, Vec::new()),
    }
}

/// `CreateResponderAuthMessageContext`.
struct CreateResponderAuthMessageContext<D> {
    hello_message: Vec<u8>,
    session_public_key: Vec<u8>,
    session_private_key: Vec<u8>,
    persistent_private_key: Vec<u8>,
    persistent_symmetric_key: Vec<u8>,
    secure_message_delegate: Rc<D>,
    primitives: Rc<dyn Primitives>,
    hello_public_key: Vec<u8>,
    middle_message: Vec<u8>,
}

/// `ValidateInitiatorAuthMessageContext`.
struct ValidateInitiatorAuthMessageContext<D> {
    persistent_symmetric_key: Vec<u8>,
    responder_auth_message: Vec<u8>,
    secure_message_delegate: Rc<D>,
}

/// `DeviceToDeviceResponderOperations`. Every operation is a function of the
/// delegate, which it owns while the operation is pending.
pub struct DeviceToDeviceResponderOperations;

impl DeviceToDeviceResponderOperations {
    /// `ValidateHelloMessage()`. Checks that the [Hello] message, from the
    /// initiator, is signed and encrypted. `callback` gets the outcome, and the
    /// initiator's public key.
    pub fn validate_hello_message<D>(
        hello_message: &[u8],
        persistent_symmetric_key: &[u8],
        secure_message_delegate: Rc<D>,
        callback: ValidateHelloCallback,
    ) where
        D: SecureMessageSchemes + 'static,
    {
        // The [Hello] message has the structure:
        // {
        //   header: <session_public_key>,
        //           Sig(<session_public_key>, persistent_symmetric_key)
        //   payload: ""
        // }
        let unwrap_options = UnwrapOptions {
            encryption_scheme: D::encryption_none(),
            signature_scheme: D::signature_hmac_sha256(),
            associated_data: Vec::new(),
        };
        secure_message_delegate.unwrap_secure_message(
            hello_message,
            persistent_symmetric_key,
            &unwrap_options,
            Box::new(move |verified, _payload, header| {
                on_hello_message_unwrapped(callback, verified, D::public_metadata(&header))
            }),
        );
    }

    /// `CreateResponderAuthMessage()`. Creates the [Responder Auth] message.
    /// `callback` gets the serialized message, or nothing on failure.
    #[allow(clippy::too_many_arguments)]
    pub fn create_responder_auth_message<D>(
        hello_message: &[u8],
        session_public_key: &[u8],
        session_private_key: &[u8],
        persistent_private_key: &[u8],
        persistent_symmetric_key: &[u8],
        secure_message_delegate: Rc<D>,
        primitives: Rc<dyn Primitives>,
        callback: MessageCallback,
    ) where
        D: SecureMessageSchemes + 'static,
    {
        // The [Responder Auth] message has the structure:
        // {
        //   header: <responder_public_key>,
        //           Sig(<responder_public_key> + payload1,
        //               session_symmetric_key),
        //   payload1: Enc({
        //     header: Sig(payload2 + <hello_message>, persistent_symmetric_key),
        //     payload2: {
        //       sequence_number: 1,
        //       body: Enc({
        //         header: Sig(payload3 + <hello_message>,
        //                     persistent_responder_public_key),
        //         payload3: ""
        //       }, persistent_symmetric_key)
        //     }
        //   }, session_symmetric_key),
        // }
        let context = CreateResponderAuthMessageContext {
            hello_message: hello_message.to_vec(),
            session_public_key: session_public_key.to_vec(),
            session_private_key: session_private_key.to_vec(),
            persistent_private_key: persistent_private_key.to_vec(),
            persistent_symmetric_key: persistent_symmetric_key.to_vec(),
            secure_message_delegate: Rc::clone(&secure_message_delegate),
            primitives,
            hello_public_key: Vec::new(),
            middle_message: Vec::new(),
        };
        // To create the [Responder Auth] message, we first parse the
        // initiator's [Hello] message and extract the initiator's session
        // public key.
        Self::validate_hello_message(
            hello_message,
            persistent_symmetric_key,
            secure_message_delegate,
            Box::new(move |valid, hello_public_key| {
                on_hello_message_validated_for_responder_auth(
                    context,
                    callback,
                    valid,
                    hello_public_key,
                )
            }),
        );
    }

    /// `ValidateInitiatorAuthMessage()`. Checks that the [Initiator Auth]
    /// message, from the initiator, is signed and encrypted. `callback` gets the
    /// outcome.
    pub fn validate_initiator_auth_message<D>(
        initiator_auth_message: &[u8],
        session_keys: &SessionKeys,
        persistent_symmetric_key: &[u8],
        responder_auth_message: &[u8],
        secure_message_delegate: Rc<D>,
        callback: ValidationCallback,
    ) where
        D: SecureMessageSchemes + 'static,
    {
        // The [Initiator Auth] message has the structure:
        // {
        //   header: Sig(payload1, session_symmetric_key)
        //   payload1: Enc({
        //     sequence_number: 2,
        //     body: {
        //       header: Sig(payload2 + responder_auth_message,
        //       persistent_symmetric_key)
        //       payload2: ""
        //     }
        //   }, session_symmetric_key)
        // }
        let context = ValidateInitiatorAuthMessageContext {
            persistent_symmetric_key: persistent_symmetric_key.to_vec(),
            responder_auth_message: responder_auth_message.to_vec(),
            secure_message_delegate: Rc::clone(&secure_message_delegate),
        };
        let unwrap_options = UnwrapOptions {
            encryption_scheme: D::encryption_aes_256_cbc(),
            signature_scheme: D::signature_hmac_sha256(),
            associated_data: Vec::new(),
        };
        secure_message_delegate.unwrap_secure_message(
            initiator_auth_message,
            &session_keys.initiator_encode_key(),
            &unwrap_options,
            Box::new(move |verified, payload, _header| {
                on_outer_message_unwrapped_for_initiator_auth(context, callback, verified, &payload)
            }),
        );
    }
}

/// `OnHelloMessageValidatedForResponderAuth`.
fn on_hello_message_validated_for_responder_auth<D>(
    mut context: CreateResponderAuthMessageContext<D>,
    callback: MessageCallback,
    hello_message_validated: bool,
    hello_public_key: Vec<u8>,
) where
    D: SecureMessageSchemes + 'static,
{
    if !hello_message_validated {
        pa_log!(Verbose, "Invalid [Hello] while creating [Responder Auth]");
        callback(Vec::new());
        return;
    }
    context.hello_public_key = hello_public_key;

    // Create the inner most wrapped message of [Responder Auth].
    let public_metadata = serialize_gcm_metadata(MessageType::UNLOCK_KEY_SIGNED_CHALLENGE);
    let create_options = CreateOptions {
        encryption_scheme: D::encryption_none(),
        signature_scheme: D::signature_ecdsa_p256_sha256(),
        public_metadata,
        associated_data: context.hello_message.clone(),
        ..Default::default()
    };
    let delegate = Rc::clone(&context.secure_message_delegate);
    let persistent_private_key = context.persistent_private_key.clone();
    delegate.create_secure_message(
        PAYLOAD_FILLER,
        &persistent_private_key,
        &create_options,
        Box::new(move |inner_message| {
            on_inner_message_created_for_responder_auth(context, callback, &inner_message)
        }),
    );
}

/// `OnInnerMessageCreatedForResponderAuth`.
fn on_inner_message_created_for_responder_auth<D>(
    context: CreateResponderAuthMessageContext<D>,
    callback: MessageCallback,
    inner_message: &[u8],
) where
    D: SecureMessageSchemes + 'static,
{
    if inner_message.is_empty() {
        pa_log!(
            Verbose,
            "Failed to create middle message for [Responder Auth]"
        );
        callback(Vec::new());
        return;
    }

    // Create the middle message.
    let create_options = CreateOptions {
        encryption_scheme: D::encryption_aes_256_cbc(),
        signature_scheme: D::signature_hmac_sha256(),
        associated_data: context.hello_message.clone(),
        ..Default::default()
    };
    let delegate = Rc::clone(&context.secure_message_delegate);
    let persistent_symmetric_key = context.persistent_symmetric_key.clone();
    delegate.create_secure_message(
        inner_message,
        &persistent_symmetric_key,
        &create_options,
        Box::new(move |middle_message| {
            on_middle_message_created_for_responder_auth(context, callback, &middle_message)
        }),
    );
}

/// `OnMiddleMessageCreatedForResponderAuth`.
fn on_middle_message_created_for_responder_auth<D>(
    mut context: CreateResponderAuthMessageContext<D>,
    callback: MessageCallback,
    middle_message: &[u8],
) where
    D: SecureMessageSchemes + 'static,
{
    if middle_message.is_empty() {
        pa_log!(Error, "Error inner message while creating [Responder Auth]");
        callback(Vec::new());
        return;
    }

    // Before the outer-most message layer can be created, a key agreement for
    // the session symmetric key is needed.
    context.middle_message = middle_message.to_vec();
    let delegate = Rc::clone(&context.secure_message_delegate);
    let session_private_key = context.session_private_key.clone();
    let hello_public_key = context.hello_public_key.clone();
    delegate.derive_key(
        &session_private_key,
        &hello_public_key,
        Box::new(move |session_symmetric_key| {
            on_session_symmetric_key_derived_for_responder_auth(
                context,
                callback,
                &session_symmetric_key,
            )
        }),
    );
}

/// `OnSessionSymmetricKeyDerivedForResponderAuth`.
fn on_session_symmetric_key_derived_for_responder_auth<D>(
    context: CreateResponderAuthMessageContext<D>,
    callback: MessageCallback,
    session_symmetric_key: &[u8],
) where
    D: SecureMessageSchemes + 'static,
{
    if session_symmetric_key.is_empty() {
        pa_log!(Error, "Error inner message while creating [Responder Auth]");
        callback(Vec::new());
        return;
    }

    let public_metadata =
        serialize_gcm_metadata(MessageType::DEVICE_TO_DEVICE_RESPONDER_HELLO_PAYLOAD);

    // Store the responder's session public key in plaintext in the header.
    let Some(responder_hello) = serialize_responder_hello(&context.session_public_key) else {
        pa_log!(
            Error,
            "Error parsing public key while creating [Responder Auth]"
        );
        callback(Vec::new());
        return;
    };

    // Create the outer most message, wrapping the other messages created
    // previously.
    let device_to_device_message = DeviceToDeviceMessage {
        message: context.middle_message.clone(),
        sequence_number: 1,
    };
    let session_keys = SessionKeys::new(&*context.primitives, session_symmetric_key);
    let create_options = CreateOptions {
        encryption_scheme: D::encryption_aes_256_cbc(),
        signature_scheme: D::signature_hmac_sha256(),
        public_metadata,
        decryption_key_id: bytes_as_key_id(&responder_hello),
        ..Default::default()
    };
    let delegate = Rc::clone(&context.secure_message_delegate);
    delegate.create_secure_message(
        &device_to_device_message.serialize(),
        &session_keys.responder_encode_key(),
        &create_options,
        callback,
    );
}

/// `OnInnerMessageUnwrappedForInitiatorAuth`.
fn on_inner_message_unwrapped_for_initiator_auth(callback: ValidationCallback, verified: bool) {
    if !verified {
        pa_log!(Verbose, "Failed to inner [Initiator Auth] message.");
    }
    callback(verified);
}

/// `OnOuterMessageUnwrappedForInitiatorAuth`.
fn on_outer_message_unwrapped_for_initiator_auth<D>(
    context: ValidateInitiatorAuthMessageContext<D>,
    callback: ValidationCallback,
    verified: bool,
    payload: &[u8],
) where
    D: SecureMessageSchemes + 'static,
{
    if !verified {
        pa_log!(Verbose, "Failed to verify outer [Initiator Auth] message");
        callback(false);
        return;
    }

    // Parse the decrypted payload.
    let device_to_device_message = match DeviceToDeviceMessage::parse(payload) {
        Some(message) if message.sequence_number == 1 => message,
        _ => {
            pa_log!(Verbose, "Failed to validate DeviceToDeviceMessage payload.");
            callback(false);
            return;
        }
    };

    // Unwrap the inner message of [Initiator Auth].
    let unwrap_options = UnwrapOptions {
        encryption_scheme: D::encryption_aes_256_cbc(),
        signature_scheme: D::signature_hmac_sha256(),
        associated_data: context.responder_auth_message.clone(),
    };
    let delegate = Rc::clone(&context.secure_message_delegate);
    let persistent_symmetric_key = context.persistent_symmetric_key.clone();
    delegate.unwrap_secure_message(
        &device_to_device_message.message,
        &persistent_symmetric_key,
        &unwrap_options,
        Box::new(move |verified, _payload, _header| {
            on_inner_message_unwrapped_for_initiator_auth(callback, verified)
        }),
    );
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromeos_ash_s17::secure_message_delegate::{
        CreateSecureMessageCallback, DeriveKeyCallback, GenerateKeyPairCallback,
        UnwrapSecureMessageCallback,
    };
    use crypto_s1::reference::ReferencePrimitives;

    use super::*;

    /// The encryption scheme of the fake: none, or AES-256-CBC.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    enum FakeEnc {
        #[default]
        None,
        Aes256Cbc,
    }

    /// The signature scheme of the fake: none, HMAC-SHA256, or ECDSA.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    enum FakeSig {
        #[default]
        None,
        HmacSha256,
        EcdsaP256Sha256,
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct FakeHeader {
        public_metadata: Vec<u8>,
    }

    /// A delegate that makes a message by writing its scheme, key, associated
    /// data, metadata and payload in one byte string. Unwrapping checks that
    /// every part is the one that is given, so a wrong key or a wrong scheme
    /// fails.
    #[derive(Default)]
    struct FakeDelegate {
        /// The keys of the last derivation, for tests that check them.
        derivations: RefCell<Vec<(Vec<u8>, Vec<u8>)>>,
    }

    fn encode_part(out: &mut Vec<u8>, part: &[u8]) {
        out.extend_from_slice(&(part.len() as u32).to_be_bytes());
        out.extend_from_slice(part);
    }

    fn decode_parts(data: &[u8]) -> Option<Vec<&[u8]>> {
        let mut parts = Vec::new();
        let mut rest = data;
        while !rest.is_empty() {
            let length = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
            let body = rest.get(4..4 + length)?;
            parts.push(body);
            rest = &rest[4 + length..];
        }
        Some(parts)
    }

    fn enc_name(enc: FakeEnc) -> &'static [u8] {
        match enc {
            FakeEnc::None => b"none",
            FakeEnc::Aes256Cbc => b"aes",
        }
    }

    fn sig_name(sig: FakeSig) -> &'static [u8] {
        match sig {
            FakeSig::None => b"none",
            FakeSig::HmacSha256 => b"hmac",
            FakeSig::EcdsaP256Sha256 => b"ecdsa",
        }
    }

    impl SecureMessageDelegate for FakeDelegate {
        type EncScheme = FakeEnc;
        type SigScheme = FakeSig;
        type Header = FakeHeader;

        fn generate_key_pair(&self, callback: GenerateKeyPairCallback) {
            callback(b"public".to_vec(), b"private".to_vec());
        }

        fn derive_key(&self, private_key: &[u8], public_key: &[u8], callback: DeriveKeyCallback) {
            self.derivations
                .borrow_mut()
                .push((private_key.to_vec(), public_key.to_vec()));
            let mut key = b"derived:".to_vec();
            key.extend_from_slice(private_key);
            key.extend_from_slice(public_key);
            callback(key);
        }

        fn create_secure_message(
            &self,
            payload: &[u8],
            key: &[u8],
            create_options: &CreateOptions<FakeEnc, FakeSig>,
            callback: CreateSecureMessageCallback,
        ) {
            let mut message = Vec::new();
            encode_part(&mut message, enc_name(create_options.encryption_scheme));
            encode_part(&mut message, sig_name(create_options.signature_scheme));
            encode_part(&mut message, key);
            encode_part(&mut message, &create_options.associated_data);
            encode_part(&mut message, &create_options.public_metadata);
            encode_part(&mut message, payload);
            callback(message);
        }

        fn unwrap_secure_message(
            &self,
            serialized_message: &[u8],
            key: &[u8],
            unwrap_options: &UnwrapOptions<FakeEnc, FakeSig>,
            callback: UnwrapSecureMessageCallback<FakeHeader>,
        ) {
            let parts = decode_parts(serialized_message).filter(|parts| parts.len() == 6);
            let accepted = parts.as_ref().is_some_and(|parts| {
                parts[0] == enc_name(unwrap_options.encryption_scheme)
                    && parts[1] == sig_name(unwrap_options.signature_scheme)
                    && parts[2] == key
                    && parts[3] == unwrap_options.associated_data
            });
            match (accepted, parts) {
                (true, Some(parts)) => callback(
                    true,
                    parts[5].to_vec(),
                    FakeHeader {
                        public_metadata: parts[4].to_vec(),
                    },
                ),
                _ => callback(false, Vec::new(), FakeHeader::default()),
            }
        }
    }

    impl SecureMessageSchemes for FakeDelegate {
        fn encryption_none() -> FakeEnc {
            FakeEnc::None
        }

        fn encryption_aes_256_cbc() -> FakeEnc {
            FakeEnc::Aes256Cbc
        }

        fn signature_hmac_sha256() -> FakeSig {
            FakeSig::HmacSha256
        }

        fn signature_ecdsa_p256_sha256() -> FakeSig {
            FakeSig::EcdsaP256Sha256
        }

        fn public_metadata(header: &FakeHeader) -> &[u8] {
            &header.public_metadata
        }
    }

    const PERSISTENT_KEY: &[u8] = b"persistent-symmetric";
    const SESSION_KEY: &[u8] = b"session-symmetric";
    /// A serialized message, which the responder parses as its public key: field
    /// 1 with the value 2.
    const RESPONDER_SESSION_PUBLIC_KEY: &[u8] = &[0x08, 0x02];

    /// An `InitiatorHello` with protocol version 1 and a public key, as the
    /// initiator writes it.
    fn initiator_hello_metadata(protocol_version: i32, public_key: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        write_varint_field(&mut out, 1, protocol_version);
        write_bytes_field(&mut out, 2, public_key);
        out
    }

    /// Makes a message the way the fake delegate does.
    fn make_message(
        delegate: &FakeDelegate,
        payload: &[u8],
        key: &[u8],
        enc: FakeEnc,
        sig: FakeSig,
        associated: &[u8],
        metadata: &[u8],
    ) -> Vec<u8> {
        let output = Rc::new(RefCell::new(Vec::new()));
        let options = CreateOptions {
            encryption_scheme: enc,
            signature_scheme: sig,
            associated_data: associated.to_vec(),
            public_metadata: metadata.to_vec(),
            ..Default::default()
        };
        delegate.create_secure_message(
            payload,
            key,
            &options,
            Box::new({
                let output = Rc::clone(&output);
                move |message| *output.borrow_mut() = message
            }),
        );
        output.take()
    }

    #[test]
    fn wire_codec_round_trips_device_to_device_message() {
        let message = DeviceToDeviceMessage {
            message: vec![0, 1, 255],
            sequence_number: 1,
        };
        let bytes = message.serialize();
        // Field 1 is bytes, field 2 is a varint.
        assert_eq!(bytes, vec![0x0a, 3, 0, 1, 255, 0x10, 1]);
        assert_eq!(DeviceToDeviceMessage::parse(&bytes), Some(message));
    }

    #[test]
    fn wire_codec_rejects_cut_data() {
        assert!(read_fields(&[0x0a, 5, 1, 2]).is_none());
        assert!(read_fields(&[0x08]).is_none());
        assert!(read_fields(&[0x00]).is_none());
        // A varint of eleven bytes is not valid.
        assert!(read_fields(&[
            0x08, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01
        ])
        .is_none());
    }

    #[test]
    fn initiator_hello_parses_version_and_key() {
        let metadata = initiator_hello_metadata(1, b"key-bytes");
        let hello = InitiatorHello::parse(&metadata).expect("valid");
        assert_eq!(hello.protocol_version, 1);
        assert_eq!(hello.public_dh_key, b"key-bytes".to_vec());
        let empty = InitiatorHello::parse(b"").expect("valid");
        assert_eq!(empty, InitiatorHello::default());
    }

    #[test]
    fn responder_hello_keeps_the_session_key() {
        let hello = serialize_responder_hello(RESPONDER_SESSION_PUBLIC_KEY).expect("valid");
        let fields = read_fields(&hello).expect("valid");
        assert_eq!(last_int32(&fields, 1), 1);
        assert_eq!(last_bytes(&fields, 2), Some(RESPONDER_SESSION_PUBLIC_KEY));
        // An empty key is still a present field.
        let empty = serialize_responder_hello(b"").expect("valid");
        assert_eq!(empty, vec![0x08, 0x01, 0x12, 0x00]);
        // A key that is not a message is refused.
        assert!(serialize_responder_hello(&[0x0a, 9]).is_none());
    }

    #[test]
    fn validate_hello_message_accepts_a_signed_hello() {
        let delegate = Rc::new(FakeDelegate::default());
        let metadata = initiator_hello_metadata(1, b"initiator-public");
        let hello = make_message(
            &delegate,
            b"",
            PERSISTENT_KEY,
            FakeEnc::None,
            FakeSig::HmacSha256,
            b"",
            &metadata,
        );
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        DeviceToDeviceResponderOperations::validate_hello_message(
            &hello,
            PERSISTENT_KEY,
            Rc::clone(&delegate),
            Box::new(move |valid, key| *sink.borrow_mut() = Some((valid, key))),
        );
        assert_eq!(
            result.borrow().clone(),
            Some((true, b"initiator-public".to_vec()))
        );

        // A wrong key, or another protocol version, is refused.
        let wrong_key = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&wrong_key);
        DeviceToDeviceResponderOperations::validate_hello_message(
            &hello,
            b"other-key",
            Rc::clone(&delegate),
            Box::new(move |valid, key| *sink.borrow_mut() = Some((valid, key))),
        );
        assert_eq!(wrong_key.borrow().clone(), Some((false, Vec::new())));

        let version_two = initiator_hello_metadata(2, b"initiator-public");
        let hello2 = make_message(
            &delegate,
            b"",
            PERSISTENT_KEY,
            FakeEnc::None,
            FakeSig::HmacSha256,
            b"",
            &version_two,
        );
        let refused = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&refused);
        DeviceToDeviceResponderOperations::validate_hello_message(
            &hello2,
            PERSISTENT_KEY,
            Rc::clone(&delegate),
            Box::new(move |valid, key| *sink.borrow_mut() = Some((valid, key))),
        );
        assert_eq!(refused.borrow().clone(), Some((false, Vec::new())));
    }

    #[test]
    fn responder_auth_is_accepted_by_the_initiator() {
        let delegate = Rc::new(FakeDelegate::default());
        let primitives: Rc<dyn Primitives> = Rc::new(ReferencePrimitives);
        let hello = make_message(
            &delegate,
            b"",
            PERSISTENT_KEY,
            FakeEnc::None,
            FakeSig::HmacSha256,
            b"",
            &initiator_hello_metadata(1, b"initiator-public"),
        );

        let responder_auth = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&responder_auth);
        DeviceToDeviceResponderOperations::create_responder_auth_message(
            &hello,
            RESPONDER_SESSION_PUBLIC_KEY,
            b"responder-session-private",
            b"responder-persistent-private",
            PERSISTENT_KEY,
            Rc::clone(&delegate),
            Rc::clone(&primitives),
            Box::new(move |message| *sink.borrow_mut() = Some(message)),
        );
        let responder_auth = responder_auth
            .borrow()
            .clone()
            .expect("the message is created");
        assert!(!responder_auth.is_empty());

        // The key agreement used the initiator's key and the responder's
        // private key, in that order.
        assert_eq!(
            delegate.derivations.borrow().clone(),
            vec![(
                b"responder-session-private".to_vec(),
                b"initiator-public".to_vec()
            )]
        );

        // The initiator makes the [Initiator Auth] message the same way: the
        // inner layer is under the persistent key, with the responder's auth
        // as associated data, and the outer layer under the session key.
        let session_keys = SessionKeys::new(&*primitives, SESSION_KEY);
        let inner = make_message(
            &delegate,
            b"",
            PERSISTENT_KEY,
            FakeEnc::Aes256Cbc,
            FakeSig::HmacSha256,
            &responder_auth,
            b"",
        );
        let device_message = DeviceToDeviceMessage {
            message: inner,
            sequence_number: 1,
        };
        let outer = make_message(
            &delegate,
            &device_message.serialize(),
            &session_keys.initiator_encode_key(),
            FakeEnc::Aes256Cbc,
            FakeSig::HmacSha256,
            b"",
            b"",
        );

        let accepted = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&accepted);
        DeviceToDeviceResponderOperations::validate_initiator_auth_message(
            &outer,
            &session_keys,
            PERSISTENT_KEY,
            &responder_auth,
            Rc::clone(&delegate),
            Box::new(move |valid| *sink.borrow_mut() = Some(valid)),
        );
        assert_eq!(*accepted.borrow(), Some(true));

        // A different responder auth message is refused by the inner layer.
        let refused = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&refused);
        DeviceToDeviceResponderOperations::validate_initiator_auth_message(
            &outer,
            &session_keys,
            PERSISTENT_KEY,
            b"another responder auth",
            Rc::clone(&delegate),
            Box::new(move |valid| *sink.borrow_mut() = Some(valid)),
        );
        assert_eq!(*refused.borrow(), Some(false));
    }

    #[test]
    fn initiator_auth_with_wrong_sequence_number_is_refused() {
        let delegate = Rc::new(FakeDelegate::default());
        let session_keys = SessionKeys::new(&ReferencePrimitives, SESSION_KEY);
        let device_message = DeviceToDeviceMessage {
            message: Vec::new(),
            sequence_number: 2,
        };
        let outer = make_message(
            &delegate,
            &device_message.serialize(),
            &session_keys.initiator_encode_key(),
            FakeEnc::Aes256Cbc,
            FakeSig::HmacSha256,
            b"",
            b"",
        );
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        DeviceToDeviceResponderOperations::validate_initiator_auth_message(
            &outer,
            &session_keys,
            PERSISTENT_KEY,
            b"",
            delegate,
            Box::new(move |valid| *sink.borrow_mut() = Some(valid)),
        );
        assert_eq!(*result.borrow(), Some(false));
    }
}
