// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/device_to_device_initiator_helper.h`
//! and `.cc`.
//!
//! The messages of `securegcm` (ukey2) and `securemessage` are not in the source
//! tree, and `chromium-proto` does not have them. They are taken as the trait
//! [`SecureGcmProtos`], which the caller supplies. `cryptauth::GcmMetadata` is
//! from `chromium-proto`.
//!
//! Every asynchronous step is a callback of the [`SecureMessageDelegate`]. As in
//! C++, a callback is not run once the helper has been dropped: it is dropped
//! without being called, as a `base::WeakPtr` bound callback is.

use std::rc::{Rc, Weak};

use chromeos_ash_s1::pa_log;
use chromeos_ash_s17::secure_message_delegate::{
    CreateOptions, CreateSecureMessageCallback, SecureMessageDelegate, UnwrapOptions,
};
use chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_api::{
    GcmMetadata, MessageType,
};
use chromium_proto::wire::Message as _;
use crypto_s1::primitives::Primitives;

use crate::session_keys::SessionKeys;

/// `kPayloadFiller`: a payload can not be empty, so this byte is used instead.
/// See crbug.com/512894.
const PAYLOAD_FILLER: [u8; 1] = [0xae];

/// The version to put in the `cryptauth::GcmMetadata` field.
const GCM_METADATA_VERSION: i32 = 1;

/// The D2D protocol version.
const D2D_PROTOCOL_VERSION: i32 = 1;

/// The messages of `securegcm` and `securemessage` that the helper reads and
/// writes. Each method returns `None` where the C++ `ParseFromString` fails.
pub trait SecureGcmProtos {
    /// `securemessage::EncScheme`.
    type EncScheme: Clone + Default;
    /// `securemessage::SigScheme`.
    type SigScheme: Clone + Default;
    /// `securemessage::Header`.
    type Header: Clone + Default;

    /// `securemessage::NONE`.
    fn enc_none(&self) -> Self::EncScheme;
    /// `securemessage::AES_256_CBC`.
    fn enc_aes_256_cbc(&self) -> Self::EncScheme;
    /// `securemessage::HMAC_SHA256`.
    fn sig_hmac_sha256(&self) -> Self::SigScheme;
    /// `securemessage::ECDSA_P256_SHA256`.
    fn sig_ecdsa_p256_sha256(&self) -> Self::SigScheme;

    /// Parses `public_dh_key` as a `securegcm::PublicDiffieHellman`, sets it as
    /// the `public_dh_key` of a new `securegcm::InitiatorHello` with
    /// `protocol_version`, and returns the serialized `InitiatorHello`.
    fn initiator_hello(&self, public_dh_key: &[u8], protocol_version: i32) -> Option<Vec<u8>>;

    /// Parses `responder_hello` as a `securegcm::ResponderHello` and returns the
    /// serialized `public_dh_key` of it. An unset field is the empty message.
    fn responder_hello_public_dh_key(&self, responder_hello: &[u8]) -> Option<Vec<u8>>;

    /// Serializes a `securegcm::DeviceToDeviceMessage` with `message` and
    /// `sequence_number`.
    fn device_to_device_message(&self, message: &[u8], sequence_number: i32) -> Vec<u8>;

    /// Parses a `securegcm::DeviceToDeviceMessage` into its `message` and
    /// `sequence_number`. An unset field is empty, or zero.
    fn parse_device_to_device_message(&self, data: &[u8]) -> Option<(Vec<u8>, i32)>;

    /// Parses a serialized `securemessage::SecureMessage`, then the
    /// `securemessage::HeaderAndBody` in its `header_and_body`, and returns the
    /// header.
    fn parse_secure_message_header(&self, serialized_message: &[u8]) -> Option<Self::Header>;

    /// `header.public_metadata()`.
    fn header_public_metadata(&self, header: &Self::Header) -> Vec<u8>;

    /// `header.decryption_key_id()`.
    fn header_decryption_key_id(&self, header: &Self::Header) -> Vec<u8>;
}

/// `DeviceToDeviceInitiatorHelper::MessageCallback`. Invoked with the serialized
/// SecureMessage, or the empty vector on failure.
pub type MessageCallback = CreateSecureMessageCallback;

/// `DeviceToDeviceInitiatorHelper::ValidateResponderAuthCallback`. Invoked with
/// the validation outcome and, if it succeeded, the session keys.
pub type ValidateResponderAuthCallback = Box<dyn FnOnce(bool, SessionKeys)>;

/// `ValidateResponderAuthMessageContext`.
pub struct ValidateResponderAuthMessageContext<D> {
    /// The bytes of the [Responder Auth] message.
    pub responder_auth_message: Vec<u8>,
    /// The long-term public key of the responder.
    pub persistent_responder_public_key: Vec<u8>,
    /// The long-term symmetric key shared by initiator and responder.
    pub persistent_symmetric_key: Vec<u8>,
    /// The session private key.
    pub session_private_key: Vec<u8>,
    /// The serialized [Hello] message.
    pub hello_message: Vec<u8>,
    /// Delegate for SecureMessage operations.
    pub secure_message_delegate: Rc<D>,
    /// The responder session public key, once it is extracted.
    pub responder_session_public_key: Vec<u8>,
    /// The session symmetric key, once it is derived.
    pub session_symmetric_key: Vec<u8>,
}

impl<D> Clone for ValidateResponderAuthMessageContext<D> {
    fn clone(&self) -> Self {
        Self {
            responder_auth_message: self.responder_auth_message.clone(),
            persistent_responder_public_key: self.persistent_responder_public_key.clone(),
            persistent_symmetric_key: self.persistent_symmetric_key.clone(),
            session_private_key: self.session_private_key.clone(),
            hello_message: self.hello_message.clone(),
            secure_message_delegate: Rc::clone(&self.secure_message_delegate),
            responder_session_public_key: self.responder_session_public_key.clone(),
            session_symmetric_key: self.session_symmetric_key.clone(),
        }
    }
}

/// The state that the callbacks need. A callback runs only while the helper
/// that made it is alive.
struct Shared<P> {
    protos: Rc<P>,
    primitives: Rc<dyn Primitives>,
    alive: Weak<()>,
}

impl<P> Clone for Shared<P> {
    fn clone(&self) -> Self {
        Self {
            protos: Rc::clone(&self.protos),
            primitives: Rc::clone(&self.primitives),
            alive: Weak::clone(&self.alive),
        }
    }
}

impl<P> Shared<P> {
    fn is_alive(&self) -> bool {
        self.alive.upgrade().is_some()
    }
}

/// `secure_channel::DeviceToDeviceInitiatorHelper`: the operations of the
/// DeviceToDevice protocol that the initiator performs. All of them are
/// asynchronous, since the delegate may be.
pub struct DeviceToDeviceInitiatorHelper<P> {
    shared: Shared<P>,
    // The callbacks hold a weak reference to this token.
    _alive: Rc<()>,
}

impl<P> DeviceToDeviceInitiatorHelper<P>
where
    P: SecureGcmProtos + 'static,
{
    /// The constructor. `primitives` derives the session keys, as the
    /// `crypto::kdf` of the C++ `SessionKeys` does.
    pub fn new(protos: Rc<P>, primitives: Rc<dyn Primitives>) -> Self {
        let alive = Rc::new(());
        Self {
            shared: Shared {
                protos,
                primitives,
                alive: Rc::downgrade(&alive),
            },
            _alive: alive,
        }
    }

    /// `CreateHelloMessage`: creates the [Hello] message, which is the first
    /// message that is sent.
    pub fn create_hello_message<D>(
        &self,
        session_public_key: &[u8],
        persistent_symmetric_key: &[u8],
        secure_message_delegate: Rc<D>,
        callback: MessageCallback,
    ) where
        D: SecureMessageDelegate<
                EncScheme = P::EncScheme,
                SigScheme = P::SigScheme,
                Header = P::Header,
            > + 'static,
    {
        let protos = &self.shared.protos;
        // Decode the public key into the `InitiatorHello` proto.
        let Some(initiator_hello) =
            protos.initiator_hello(session_public_key, D2D_PROTOCOL_VERSION)
        else {
            pa_log!(Error, "Unable to parse user's public key");
            callback(Vec::new());
            return;
        };
        // The [Hello] message has the structure:
        // {
        //   header: <session_public_key>,
        //           Sig(<session_public_key>, persistent_symmetric_key)
        //   payload: ""
        // }
        let create_options = CreateOptions {
            encryption_scheme: protos.enc_none(),
            signature_scheme: protos.sig_hmac_sha256(),
            public_metadata: initiator_hello,
            ..Default::default()
        };
        secure_message_delegate.create_secure_message(
            &PAYLOAD_FILLER,
            persistent_symmetric_key,
            &create_options,
            callback,
        );
    }

    /// `ValidateResponderAuthMessage`: validates that the [Responder Auth]
    /// message is properly signed and encrypted.
    #[allow(clippy::too_many_arguments)]
    pub fn validate_responder_auth_message<D>(
        &self,
        responder_auth_message: &[u8],
        persistent_responder_public_key: &[u8],
        persistent_symmetric_key: &[u8],
        session_private_key: &[u8],
        hello_message: &[u8],
        secure_message_delegate: Rc<D>,
        callback: ValidateResponderAuthCallback,
    ) where
        D: SecureMessageDelegate<
                EncScheme = P::EncScheme,
                SigScheme = P::SigScheme,
                Header = P::Header,
            > + 'static,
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
        let context = ValidateResponderAuthMessageContext {
            responder_auth_message: responder_auth_message.to_vec(),
            persistent_responder_public_key: persistent_responder_public_key.to_vec(),
            persistent_symmetric_key: persistent_symmetric_key.to_vec(),
            session_private_key: session_private_key.to_vec(),
            hello_message: hello_message.to_vec(),
            secure_message_delegate,
            responder_session_public_key: Vec::new(),
            session_symmetric_key: Vec::new(),
        };
        self.begin_responder_auth_validation(context, callback);
    }

    /// `CreateInitiatorAuthMessage`: creates the [Initiator Auth] message, which
    /// allows the responder to authenticate the initiator.
    pub fn create_initiator_auth_message<D>(
        &self,
        session_keys: &SessionKeys,
        persistent_symmetric_key: &[u8],
        responder_auth_message: &[u8],
        secure_message_delegate: Rc<D>,
        callback: MessageCallback,
    ) where
        D: SecureMessageDelegate<
                EncScheme = P::EncScheme,
                SigScheme = P::SigScheme,
                Header = P::Header,
            > + 'static,
    {
        // The [Initiator Auth] message has the structure:
        // {
        //   header: Sig(payload1, session_symmetric_key)
        //   payload1: Enc({
        //     sequence_number: 2,
        //     body: {
        //       header: Sig(payload2 + responder_auth_message,
        //                   persistent_symmetric_key)
        //       payload2: ""
        //     }
        //   }, session_symmetric_key)
        // }
        let protos = &self.shared.protos;
        let create_options = CreateOptions {
            encryption_scheme: protos.enc_aes_256_cbc(),
            signature_scheme: protos.sig_hmac_sha256(),
            associated_data: responder_auth_message.to_vec(),
            ..Default::default()
        };
        let shared = self.shared.clone();
        let session_keys = session_keys.clone();
        let delegate = Rc::clone(&secure_message_delegate);
        secure_message_delegate.create_secure_message(
            &PAYLOAD_FILLER,
            persistent_symmetric_key,
            &create_options,
            Box::new(move |inner_message| {
                if shared.is_alive() {
                    on_inner_message_created_for_initiator_auth(
                        &shared,
                        &session_keys,
                        delegate,
                        callback,
                        inner_message,
                    );
                }
            }),
        );
    }

    /// `BeginResponderAuthValidation`: begins the [Responder Auth] validation by
    /// validating the header.
    fn begin_responder_auth_validation<D>(
        &self,
        mut context: ValidateResponderAuthMessageContext<D>,
        callback: ValidateResponderAuthCallback,
    ) where
        D: SecureMessageDelegate<
                EncScheme = P::EncScheme,
                SigScheme = P::SigScheme,
                Header = P::Header,
            > + 'static,
    {
        let protos = &self.shared.protos;
        // Parse the encrypted SecureMessage so that the plaintext data of the
        // header can be read. The payload is encrypted.
        let Some(header) = protos.parse_secure_message_header(&context.responder_auth_message)
        else {
            pa_log!(Warning, "Failed to parse [Responder Hello] message");
            callback(false, SessionKeys::default());
            return;
        };

        // Check that the header's public metadata has the correct fields.
        let metadata_ok = GcmMetadata::decode(&protos.header_public_metadata(&header))
            .ok()
            .is_some_and(|metadata| {
                metadata.r#type() == MessageType::DEVICE_TO_DEVICE_RESPONDER_HELLO_PAYLOAD
                    && metadata.version() == GCM_METADATA_VERSION
            });
        if !metadata_ok {
            pa_log!(
                Warning,
                "Failed to validate cryptauth::GcmMetadata in [Responder Auth] header."
            );
            callback(false, SessionKeys::default());
            return;
        }

        // Extract the responder session public key from the `decryption_key_id`.
        let Some(responder_session_public_key) =
            protos.responder_hello_public_dh_key(&protos.header_decryption_key_id(&header))
        else {
            pa_log!(
                Error,
                "Failed to extract responder session public key in [Responder Auth] header."
            );
            callback(false, SessionKeys::default());
            return;
        };
        context.responder_session_public_key = responder_session_public_key;

        // A Diffie-Hellman key exchange gives the session symmetric key.
        let shared = self.shared.clone();
        let delegate = Rc::clone(&context.secure_message_delegate);
        let session_private_key = context.session_private_key.clone();
        let responder_session_public_key = context.responder_session_public_key.clone();
        delegate.derive_key(
            &session_private_key,
            &responder_session_public_key,
            Box::new(move |session_symmetric_key| {
                if shared.is_alive() {
                    shared.on_session_symmetric_key_derived(
                        context,
                        callback,
                        session_symmetric_key,
                    );
                }
            }),
        );
    }
}

impl<P> Shared<P>
where
    P: SecureGcmProtos + 'static,
{
    /// `OnSessionSymmetricKeyDerived`: unwraps the outer message, which uses the
    /// symmetric key for encryption and signature.
    fn on_session_symmetric_key_derived<D>(
        &self,
        mut context: ValidateResponderAuthMessageContext<D>,
        callback: ValidateResponderAuthCallback,
        session_symmetric_key: Vec<u8>,
    ) where
        D: SecureMessageDelegate<
                EncScheme = P::EncScheme,
                SigScheme = P::SigScheme,
                Header = P::Header,
            > + 'static,
    {
        let protos = &self.protos;
        let unwrap_options = UnwrapOptions {
            encryption_scheme: protos.enc_aes_256_cbc(),
            signature_scheme: protos.sig_hmac_sha256(),
            associated_data: Vec::new(),
        };
        let responder_encode_key =
            SessionKeys::new(self.primitives.as_ref(), &session_symmetric_key)
                .responder_encode_key();
        context.session_symmetric_key = session_symmetric_key;
        let shared = self.clone();
        let delegate = Rc::clone(&context.secure_message_delegate);
        let responder_auth_message = context.responder_auth_message.clone();
        delegate.unwrap_secure_message(
            &responder_auth_message,
            &responder_encode_key,
            &unwrap_options,
            Box::new(move |verified, payload, header| {
                if shared.is_alive() {
                    shared.on_outer_message_unwrapped_for_responder_auth(
                        context, callback, verified, payload, header,
                    );
                }
            }),
        );
    }

    /// `OnOuterMessageUnwrappedForResponderAuth`.
    fn on_outer_message_unwrapped_for_responder_auth<D>(
        &self,
        context: ValidateResponderAuthMessageContext<D>,
        callback: ValidateResponderAuthCallback,
        verified: bool,
        payload: Vec<u8>,
        _header: P::Header,
    ) where
        D: SecureMessageDelegate<
                EncScheme = P::EncScheme,
                SigScheme = P::SigScheme,
                Header = P::Header,
            > + 'static,
    {
        if !verified {
            pa_log!(Error, "Failed to unwrap outer [Responder Auth] message.");
            callback(false, SessionKeys::default());
            return;
        }
        // Parse the decrypted payload.
        let parsed = self.protos.parse_device_to_device_message(&payload);
        let Some((message, 1)) = parsed else {
            pa_log!(Error, "Failed to validate DeviceToDeviceMessage payload.");
            callback(false, SessionKeys::default());
            return;
        };

        // Unwrap the middle SecureMessage, which uses symmetric key encryption
        // and a signature.
        let unwrap_options = UnwrapOptions {
            encryption_scheme: self.protos.enc_aes_256_cbc(),
            signature_scheme: self.protos.sig_hmac_sha256(),
            associated_data: context.hello_message.clone(),
        };
        let shared = self.clone();
        let delegate = Rc::clone(&context.secure_message_delegate);
        let persistent_symmetric_key = context.persistent_symmetric_key.clone();
        delegate.unwrap_secure_message(
            &message,
            &persistent_symmetric_key,
            &unwrap_options,
            Box::new(move |verified, payload, header| {
                if shared.is_alive() {
                    shared.on_middle_message_unwrapped_for_responder_auth(
                        context, callback, verified, payload, header,
                    );
                }
            }),
        );
    }

    /// `OnMiddleMessageUnwrappedForResponderAuth`.
    fn on_middle_message_unwrapped_for_responder_auth<D>(
        &self,
        context: ValidateResponderAuthMessageContext<D>,
        callback: ValidateResponderAuthCallback,
        verified: bool,
        payload: Vec<u8>,
        _header: P::Header,
    ) where
        D: SecureMessageDelegate<
                EncScheme = P::EncScheme,
                SigScheme = P::SigScheme,
                Header = P::Header,
            > + 'static,
    {
        if !verified {
            pa_log!(Error, "Failed to unwrap middle [Responder Auth] message.");
            callback(false, SessionKeys::default());
            return;
        }
        // Unwrap the innermost SecureMessage, which uses no encryption and an
        // asymmetric key signature.
        let unwrap_options = UnwrapOptions {
            encryption_scheme: self.protos.enc_none(),
            signature_scheme: self.protos.sig_ecdsa_p256_sha256(),
            associated_data: context.hello_message.clone(),
        };
        let shared = self.clone();
        let delegate = Rc::clone(&context.secure_message_delegate);
        let persistent_responder_public_key = context.persistent_responder_public_key.clone();
        delegate.unwrap_secure_message(
            &payload,
            &persistent_responder_public_key,
            &unwrap_options,
            Box::new(move |verified, payload, header| {
                if shared.is_alive() {
                    shared.on_inner_message_unwrapped_for_responder_auth(
                        &context, callback, verified, payload, header,
                    );
                }
            }),
        );
    }

    /// `OnInnerMessageUnwrappedForResponderAuth`: the innermost layer is
    /// unwrapped, so the session keys are known.
    fn on_inner_message_unwrapped_for_responder_auth<D>(
        &self,
        context: &ValidateResponderAuthMessageContext<D>,
        callback: ValidateResponderAuthCallback,
        verified: bool,
        _payload: Vec<u8>,
        header: P::Header,
    ) {
        if !verified {
            pa_log!(Error, "Failed to unwrap inner [Responder Auth] message.");
            callback(false, SessionKeys::default());
            return;
        }
        // The GMS Core implementation does not set the metadata version
        // properly, so only the type UNLOCK_KEY_SIGNED_CHALLENGE is checked.
        let type_ok = GcmMetadata::decode(&self.protos.header_public_metadata(&header))
            .ok()
            .is_some_and(|metadata| metadata.r#type() == MessageType::UNLOCK_KEY_SIGNED_CHALLENGE);
        if !type_ok {
            pa_log!(
                Warning,
                "Failed to validate cryptauth::GcmMetadata in inner-most [Responder Auth] message."
            );
            callback(false, SessionKeys::default());
            return;
        }
        let session_keys =
            SessionKeys::new(self.primitives.as_ref(), &context.session_symmetric_key);
        callback(verified, session_keys);
    }
}

/// `OnInnerMessageCreatedForInitiatorAuth`.
fn on_inner_message_created_for_initiator_auth<P, D>(
    shared: &Shared<P>,
    session_keys: &SessionKeys,
    secure_message_delegate: Rc<D>,
    callback: MessageCallback,
    inner_message: Vec<u8>,
) where
    P: SecureGcmProtos + 'static,
    D: SecureMessageDelegate<
            EncScheme = P::EncScheme,
            SigScheme = P::SigScheme,
            Header = P::Header,
        > + 'static,
{
    if inner_message.is_empty() {
        pa_log!(
            Error,
            "Failed to create inner message for [Initiator Auth]."
        );
        callback(Vec::new());
        return;
    }
    let gcm_metadata = GcmMetadata {
        r#type: Some(MessageType::DEVICE_TO_DEVICE_MESSAGE),
        version: Some(GCM_METADATA_VERSION),
        ..Default::default()
    };

    // Store the inner message inside a DeviceToDeviceMessage proto, and create
    // the outer message that wraps it.
    let protos = &shared.protos;
    let device_to_device_message = protos.device_to_device_message(&inner_message, 1);
    let create_options = CreateOptions {
        encryption_scheme: protos.enc_aes_256_cbc(),
        signature_scheme: protos.sig_hmac_sha256(),
        public_metadata: gcm_metadata.encode(),
        ..Default::default()
    };
    secure_message_delegate.create_secure_message(
        &device_to_device_message,
        &session_keys.initiator_encode_key(),
        &create_options,
        callback,
    );
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromeos_ash_s17::secure_message_delegate::{
        CreateSecureMessageCallback, DeriveKeyCallback, GenerateKeyPairCallback,
        UnwrapSecureMessageCallback,
    };
    use crypto_s1::reference::ReferencePrimitives;

    use super::*;

    /// A fake header: the public metadata and the decryption key id.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct FakeHeader {
        public_metadata: Vec<u8>,
        decryption_key_id: Vec<u8>,
    }

    /// A fake of the `securegcm` and `securemessage` messages. The bytes are the
    /// fields of each message, in a form that the tests can read back.
    #[derive(Default)]
    struct FakeProtos;

    impl SecureGcmProtos for FakeProtos {
        type EncScheme = u8;
        type SigScheme = u8;
        type Header = FakeHeader;

        fn enc_none(&self) -> u8 {
            0
        }
        fn enc_aes_256_cbc(&self) -> u8 {
            1
        }
        fn sig_hmac_sha256(&self) -> u8 {
            0
        }
        fn sig_ecdsa_p256_sha256(&self) -> u8 {
            1
        }
        fn initiator_hello(&self, public_dh_key: &[u8], protocol_version: i32) -> Option<Vec<u8>> {
            if public_dh_key.is_empty() {
                return None;
            }
            let mut hello = public_dh_key.to_vec();
            hello.push(protocol_version as u8);
            Some(hello)
        }
        fn responder_hello_public_dh_key(&self, responder_hello: &[u8]) -> Option<Vec<u8>> {
            (!responder_hello.is_empty()).then(|| responder_hello.to_vec())
        }
        fn device_to_device_message(&self, message: &[u8], sequence_number: i32) -> Vec<u8> {
            let mut data = message.to_vec();
            data.push(sequence_number as u8);
            data
        }
        fn parse_device_to_device_message(&self, data: &[u8]) -> Option<(Vec<u8>, i32)> {
            let (&sequence_number, message) = data.split_last()?;
            Some((message.to_vec(), i32::from(sequence_number)))
        }
        fn parse_secure_message_header(&self, serialized_message: &[u8]) -> Option<FakeHeader> {
            (!serialized_message.is_empty()).then(|| FakeHeader {
                public_metadata: serialized_message.to_vec(),
                decryption_key_id: Vec::new(),
            })
        }
        fn header_public_metadata(&self, header: &FakeHeader) -> Vec<u8> {
            header.public_metadata.clone()
        }
        fn header_decryption_key_id(&self, header: &FakeHeader) -> Vec<u8> {
            header.decryption_key_id.clone()
        }
    }

    /// A fake delegate that calls each callback at once. It records the options
    /// of the last `create_secure_message`.
    #[derive(Default)]
    struct FakeDelegate {
        last_create: RefCell<Option<CreateOptions<u8, u8>>>,
    }

    impl SecureMessageDelegate for FakeDelegate {
        type EncScheme = u8;
        type SigScheme = u8;
        type Header = FakeHeader;

        fn generate_key_pair(&self, callback: GenerateKeyPairCallback) {
            callback(Vec::new(), Vec::new());
        }
        fn derive_key(&self, private_key: &[u8], public_key: &[u8], callback: DeriveKeyCallback) {
            callback([private_key, public_key].concat());
        }
        fn create_secure_message(
            &self,
            payload: &[u8],
            key: &[u8],
            create_options: &CreateOptions<u8, u8>,
            callback: CreateSecureMessageCallback,
        ) {
            *self.last_create.borrow_mut() = Some(create_options.clone());
            callback([payload, b"|", key].concat());
        }
        fn unwrap_secure_message(
            &self,
            serialized_message: &[u8],
            _key: &[u8],
            _unwrap_options: &UnwrapOptions<u8, u8>,
            callback: UnwrapSecureMessageCallback<FakeHeader>,
        ) {
            callback(true, serialized_message.to_vec(), FakeHeader::default());
        }
    }

    fn helper() -> DeviceToDeviceInitiatorHelper<FakeProtos> {
        DeviceToDeviceInitiatorHelper::new(Rc::new(FakeProtos), Rc::new(ReferencePrimitives))
    }

    #[test]
    fn hello_message_has_filler_payload_and_plain_metadata() {
        let delegate = Rc::new(FakeDelegate::default());
        let output = Rc::new(RefCell::new(None));
        let output_for_callback = Rc::clone(&output);
        helper().create_hello_message(
            b"pub",
            b"key",
            Rc::clone(&delegate),
            Box::new(move |message| *output_for_callback.borrow_mut() = Some(message)),
        );
        // The payload is the filler byte 0xae, and the key is the persistent key.
        assert_eq!(output.borrow().as_deref(), Some(&b"\xae|key"[..]));
        let options = delegate.last_create.borrow().clone();
        let options = options.expect("create_secure_message was called");
        // The metadata is the InitiatorHello: the public key and protocol version 1.
        assert_eq!(options.public_metadata, b"pub\x01".to_vec());
        assert_eq!(options.encryption_scheme, 0);
        assert_eq!(options.signature_scheme, 0);
        assert!(options.associated_data.is_empty());
    }

    #[test]
    fn hello_message_is_empty_when_public_key_does_not_parse() {
        let delegate = Rc::new(FakeDelegate::default());
        let output = Rc::new(RefCell::new(None));
        let output_for_callback = Rc::clone(&output);
        helper().create_hello_message(
            b"",
            b"key",
            Rc::clone(&delegate),
            Box::new(move |message| *output_for_callback.borrow_mut() = Some(message)),
        );
        assert_eq!(output.borrow().as_deref(), Some(&[][..]));
        assert!(delegate.last_create.borrow().is_none());
    }

    #[test]
    fn initiator_auth_callback_runs_while_helper_is_alive() {
        let delegate = Rc::new(FakeDelegate::default());
        let called = Rc::new(RefCell::new(false));
        let called_for_callback = Rc::clone(&called);
        let helper = helper();
        let session_keys = SessionKeys::default();
        helper.create_initiator_auth_message(
            &session_keys,
            b"key",
            b"responder auth",
            Rc::clone(&delegate),
            Box::new(move |_| *called_for_callback.borrow_mut() = true),
        );
        // The fake delegate ran the callback at once, while the helper was alive.
        assert!(*called.borrow());
    }
}
