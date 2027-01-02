// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_ecies_encryptor.{h,cc}`.
//!
//! The C++ class is a base class with two pure virtual hooks, which a subclass
//! implements with the real ECIES operation. Here the hooks are the trait
//! [`EciesBackend`]. A backend that finishes later reports through an
//! [`AttemptFinisher`], which the C++ calls `OnAttemptFinished`.
//!
//! The payloads and keys are `Vec<u8>`, as the C++ strings hold binary data.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// The id that single-payload calls use for their one entry.
const SINGLE_PAYLOAD_ID: &str = "single_payload_id";

/// `CryptAuthEciesEncryptor::PayloadAndKey`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PayloadAndKey {
    pub payload: Vec<u8>,
    pub key: Vec<u8>,
}

impl PayloadAndKey {
    /// The constructor of the C++ struct.
    pub fn new(payload: &[u8], key: &[u8]) -> Self {
        Self {
            payload: payload.to_vec(),
            key: key.to_vec(),
        }
    }
}

/// `CryptAuthEciesEncryptor::IdToInputMap`: sorted by id, as `base::flat_map`.
pub type IdToInputMap = BTreeMap<String, PayloadAndKey>;

/// `CryptAuthEciesEncryptor::IdToOutputMap`. A `None` value is a failed entry.
pub type IdToOutputMap = BTreeMap<String, Option<Vec<u8>>>;

/// `CryptAuthEciesEncryptor::SingleInputCallback`.
pub type SingleInputCallback = Box<dyn FnOnce(&Option<Vec<u8>>)>;

/// `CryptAuthEciesEncryptor::BatchCallback`.
pub type BatchCallback = Box<dyn FnOnce(&IdToOutputMap)>;

/// The hooks that a subclass implements in C++
/// (`OnBatchEncryptionStarted` and `OnBatchDecryptionStarted`). The input is
/// the protected `id_to_input_map_` of the C++ class. The backend reports the
/// result through `finisher`, at once or later.
pub trait EciesBackend {
    fn on_batch_encryption_started(&mut self, input: &IdToInputMap, finisher: &AttemptFinisher);
    fn on_batch_decryption_started(&mut self, input: &IdToInputMap, finisher: &AttemptFinisher);
}

/// A handle for `CryptAuthEciesEncryptor::OnAttemptFinished`. It can be kept
/// by the backend and used after the call that started the attempt.
#[derive(Clone)]
pub struct AttemptFinisher {
    callback: Rc<RefCell<Option<BatchCallback>>>,
}

impl AttemptFinisher {
    /// `OnAttemptFinished`: runs the callback of the attempt with `output`.
    ///
    /// # Panics
    ///
    /// Panics when no attempt is waiting for a result, as the C++ CHECK does
    /// on an empty callback.
    pub fn on_attempt_finished(&self, output: &IdToOutputMap) {
        // The borrow ends before the callback runs, so the callback may start
        // a new attempt.
        let callback = self.callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("CryptAuthEciesEncryptor: no attempt is waiting for a result");
        };
        callback(output);
    }
}

/// `CryptAuthEciesEncryptor`: runs single and batch encryption and decryption
/// attempts through its backend.
pub struct CryptAuthEciesEncryptor<B: EciesBackend> {
    backend: B,
    /// `id_to_input_map_`: the input of the attempt in progress.
    id_to_input_map: IdToInputMap,
    finisher: AttemptFinisher,
}

impl<B: EciesBackend> CryptAuthEciesEncryptor<B> {
    /// The protected constructor of the C++ class, for a subclass.
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            id_to_input_map: IdToInputMap::new(),
            finisher: AttemptFinisher {
                callback: Rc::new(RefCell::new(None)),
            },
        }
    }

    /// The backend, for a caller that needs to reach it.
    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// The backend, mutable.
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    /// `id_to_input_map_`: the input of the attempt in progress.
    pub fn id_to_input_map(&self) -> &IdToInputMap {
        &self.id_to_input_map
    }

    /// Returns a handle for `OnAttemptFinished`.
    pub fn finisher(&self) -> AttemptFinisher {
        self.finisher.clone()
    }

    /// `Encrypt`: encrypts one payload with one public key.
    pub fn encrypt(
        &mut self,
        unencrypted_payload: &[u8],
        encrypting_public_key: &[u8],
        encryption_finished_callback: SingleInputCallback,
    ) {
        let mut input = IdToInputMap::new();
        input.insert(
            SINGLE_PAYLOAD_ID.to_owned(),
            PayloadAndKey::new(unencrypted_payload, encrypting_public_key),
        );
        self.batch_encrypt(
            &input,
            forward_result_to_single_input_callback(encryption_finished_callback),
        );
    }

    /// `Decrypt`: decrypts one payload with one private key.
    pub fn decrypt(
        &mut self,
        encrypted_payload: &[u8],
        decrypting_private_key: &[u8],
        decryption_finished_callback: SingleInputCallback,
    ) {
        let mut input = IdToInputMap::new();
        input.insert(
            SINGLE_PAYLOAD_ID.to_owned(),
            PayloadAndKey::new(encrypted_payload, decrypting_private_key),
        );
        self.batch_decrypt(
            &input,
            forward_result_to_single_input_callback(decryption_finished_callback),
        );
    }

    /// `BatchEncrypt`.
    pub fn batch_encrypt(
        &mut self,
        id_to_payload_and_key_map: &IdToInputMap,
        encryption_finished_callback: BatchCallback,
    ) {
        self.process_input(id_to_payload_and_key_map, encryption_finished_callback);
        self.backend
            .on_batch_encryption_started(&self.id_to_input_map, &self.finisher);
    }

    /// `BatchDecrypt`.
    pub fn batch_decrypt(
        &mut self,
        id_to_payload_and_key_map: &IdToInputMap,
        decryption_finished_callback: BatchCallback,
    ) {
        self.process_input(id_to_payload_and_key_map, decryption_finished_callback);
        self.backend
            .on_batch_decryption_started(&self.id_to_input_map, &self.finisher);
    }

    /// `ProcessInput`: stores the input and the callback of the attempt.
    fn process_input(&mut self, id_to_input_map: &IdToInputMap, callback: BatchCallback) {
        debug_assert!(!id_to_input_map.is_empty());
        for payload_and_key in id_to_input_map.values() {
            debug_assert!(!payload_and_key.key.is_empty());
        }
        debug_assert!(self.id_to_input_map.is_empty());
        self.id_to_input_map = id_to_input_map.clone();
        *self.finisher.callback.borrow_mut() = Some(callback);
    }
}

/// `ForwardResultToSingleInputCallback`: passes the entry of the single
/// payload to the single-input callback. A missing entry gives `None`.
fn forward_result_to_single_input_callback(
    single_input_callback: SingleInputCallback,
) -> BatchCallback {
    Box::new(move |id_to_output_map: &IdToOutputMap| {
        debug_assert!(id_to_output_map.contains_key(SINGLE_PAYLOAD_ID));
        let result = id_to_output_map.get(SINGLE_PAYLOAD_ID).cloned().flatten();
        single_input_callback(&result);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A backend that finishes at once. It answers each entry with its own
    /// payload reversed, and fails an entry whose key is `b"bad"`.
    struct ImmediateBackend {
        encryption_started: Rc<Cell<usize>>,
        decryption_started: Rc<Cell<usize>>,
    }

    fn respond(input: &IdToInputMap) -> IdToOutputMap {
        input
            .iter()
            .map(|(id, entry)| {
                let value = if entry.key == b"bad" {
                    None
                } else {
                    Some(entry.payload.iter().rev().copied().collect())
                };
                (id.clone(), value)
            })
            .collect()
    }

    impl EciesBackend for ImmediateBackend {
        fn on_batch_encryption_started(
            &mut self,
            input: &IdToInputMap,
            finisher: &AttemptFinisher,
        ) {
            self.encryption_started
                .set(self.encryption_started.get() + 1);
            finisher.on_attempt_finished(&respond(input));
        }

        fn on_batch_decryption_started(
            &mut self,
            input: &IdToInputMap,
            finisher: &AttemptFinisher,
        ) {
            self.decryption_started
                .set(self.decryption_started.get() + 1);
            finisher.on_attempt_finished(&respond(input));
        }
    }

    /// A backend that keeps the finisher and finishes when the test asks.
    struct DeferredBackend {
        pending: Rc<RefCell<Option<(IdToInputMap, AttemptFinisher)>>>,
    }

    impl EciesBackend for DeferredBackend {
        fn on_batch_encryption_started(
            &mut self,
            input: &IdToInputMap,
            finisher: &AttemptFinisher,
        ) {
            *self.pending.borrow_mut() = Some((input.clone(), finisher.clone()));
        }

        fn on_batch_decryption_started(
            &mut self,
            input: &IdToInputMap,
            finisher: &AttemptFinisher,
        ) {
            *self.pending.borrow_mut() = Some((input.clone(), finisher.clone()));
        }
    }

    fn immediate() -> (
        CryptAuthEciesEncryptor<ImmediateBackend>,
        Rc<Cell<usize>>,
        Rc<Cell<usize>>,
    ) {
        let encryption_started = Rc::new(Cell::new(0));
        let decryption_started = Rc::new(Cell::new(0));
        let encryptor = CryptAuthEciesEncryptor::new(ImmediateBackend {
            encryption_started: Rc::clone(&encryption_started),
            decryption_started: Rc::clone(&decryption_started),
        });
        (encryptor, encryption_started, decryption_started)
    }

    #[test]
    fn payload_and_key_defaults_and_equality() {
        assert_eq!(PayloadAndKey::default(), PayloadAndKey::new(b"", b""));
        let a = PayloadAndKey::new(b"p", b"k");
        assert_eq!(a.payload, b"p".to_vec());
        assert_eq!(a.key, b"k".to_vec());
        assert_ne!(a, PayloadAndKey::new(b"p", b"x"));
    }

    #[test]
    fn encrypt_forwards_single_result() {
        let (mut encryptor, encryption_started, _) = immediate();
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        encryptor.encrypt(
            b"abc",
            b"key",
            Box::new(move |out: &Option<Vec<u8>>| {
                *sink.borrow_mut() = Some(out.clone());
            }),
        );
        assert_eq!(encryption_started.get(), 1);
        assert_eq!(*result.borrow(), Some(Some(b"cba".to_vec())));
        // The input of the attempt stays in the encryptor, as in C++.
        assert_eq!(encryptor.id_to_input_map().len(), 1);
    }

    #[test]
    fn decrypt_uses_decryption_hook_and_reports_failure() {
        let (mut encryptor, _, decryption_started) = immediate();
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        encryptor.decrypt(
            b"xyz",
            b"bad",
            Box::new(move |out: &Option<Vec<u8>>| {
                *sink.borrow_mut() = Some(out.clone());
            }),
        );
        assert_eq!(decryption_started.get(), 1);
        assert_eq!(*result.borrow(), Some(None));
    }

    #[test]
    fn batch_encrypt_returns_every_entry() {
        let (mut encryptor, _, _) = immediate();
        let mut input = IdToInputMap::new();
        input.insert("b".to_owned(), PayloadAndKey::new(b"2", b"k"));
        input.insert("a".to_owned(), PayloadAndKey::new(b"12", b"bad"));
        let seen = Rc::new(RefCell::new(IdToOutputMap::new()));
        let sink = Rc::clone(&seen);
        encryptor.batch_encrypt(
            &input,
            Box::new(move |out: &IdToOutputMap| {
                *sink.borrow_mut() = out.clone();
            }),
        );
        let seen = seen.borrow();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen.get("a"), Some(&None));
        assert_eq!(seen.get("b"), Some(&Some(b"2".to_vec())));
    }

    #[test]
    fn deferred_backend_finishes_later() {
        let pending = Rc::new(RefCell::new(None));
        let mut encryptor = CryptAuthEciesEncryptor::new(DeferredBackend {
            pending: Rc::clone(&pending),
        });
        let called = Rc::new(Cell::new(false));
        let flag = Rc::clone(&called);
        encryptor.encrypt(
            b"p",
            b"k",
            Box::new(move |_: &Option<Vec<u8>>| flag.set(true)),
        );
        assert!(!called.get());
        let taken = pending.borrow_mut().take();
        let Some((input, finisher)) = taken else {
            panic!("the backend should have started an attempt");
        };
        assert!(input.contains_key(SINGLE_PAYLOAD_ID));
        finisher.on_attempt_finished(&IdToOutputMap::from([(
            SINGLE_PAYLOAD_ID.to_owned(),
            Some(b"out".to_vec()),
        )]));
        assert!(called.get());
    }

    #[test]
    #[should_panic(expected = "no attempt is waiting")]
    fn finishing_without_attempt_panics() {
        let finisher = AttemptFinisher {
            callback: Rc::new(RefCell::new(None)),
        };
        finisher.on_attempt_finished(&IdToOutputMap::new());
    }
}
