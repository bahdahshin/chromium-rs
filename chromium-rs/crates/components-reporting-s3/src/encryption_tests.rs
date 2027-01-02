// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/encryption/encryption_unittest.cc`.

use std::sync::Arc;

use chromium_proto::components::reporting::proto::synced::record::EncryptedRecord;
use components_reporting_s1::status::{error, Status};
use components_skills_s1::statusor::StatusOr;

use crate::decryption::Decryptor;
use crate::encryption::{Callback, Encryptor, Handle, PublicKeyId, UmaSink};
use crate::fake_primitives::FakePrimitives;
use crate::rand_util::random_below;
use crate::sequenced_runner::post_to_thread_pool;
use crate::test_support_callbacks::TestEvent;
use crate::testing_primitives::generate_encryption_key_pair;

const KEY_SIZE: usize = components_services_s5::primitives::KEY_SIZE;

fn no_uma() -> UmaSink {
    Arc::new(|_: &str, _: i64| {})
}

/// The value of a result that the test expects to be OK.
fn value<T>(result: StatusOr<T>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{}", error.message()),
    }
}

struct Fixture {
    encryptor: Arc<Encryptor<FakePrimitives>>,
    decryptor: Arc<Decryptor<FakePrimitives>>,
}

impl Fixture {
    fn new() -> Self {
        let encryptor = value(Encryptor::create(Arc::new(FakePrimitives), no_uma()));
        let decryptor = Decryptor::create(Arc::new(FakePrimitives));
        Self {
            encryptor,
            decryptor,
        }
    }
}

/// Adds `data` to an open handle of the encryptor, and reports the status.
fn add_encrypt(handle: &mut Handle<FakePrimitives>, data: &[u8]) -> Status {
    let add = TestEvent::new();
    handle.add_to_record(data, add.cb());
    add.result()
}

fn add_decrypt(handle: &mut crate::decryption::Handle<FakePrimitives>, data: &[u8]) -> Status {
    let add = TestEvent::new();
    handle.add_to_record(data, add.cb());
    add.result()
}

fn encrypt_sync(
    encryptor: &Arc<Encryptor<FakePrimitives>>,
    data: &[u8],
) -> StatusOr<EncryptedRecord> {
    let open = TestEvent::new();
    encryptor.open_record(open.cb());
    let mut handle = open.result()?;

    let status = add_encrypt(&mut handle, data);
    if !status.ok() {
        return Err(status.into());
    }

    let close = TestEvent::new();
    handle.close_record(close.cb());
    close.result()
}

fn decrypt_sync(
    decryptor: &Arc<Decryptor<FakePrimitives>>,
    shared_secret: &[u8],
    encrypted: &[u8],
) -> StatusOr<Vec<u8>> {
    let open = TestEvent::new();
    decryptor.open_record(shared_secret, open.cb());
    let mut handle = open.result()?;

    let status = add_decrypt(&mut handle, encrypted);
    if !status.ok() {
        return Err(status.into());
    }

    let close = TestEvent::new();
    handle.close_record(close.cb());
    close.result()
}

fn decrypt_matching_secret(
    decryptor: &Arc<Decryptor<FakePrimitives>>,
    public_key_id: PublicKeyId,
    encrypted_key: &[u8],
) -> StatusOr<Vec<u8>> {
    // Retrieve private key that matches public key hash.
    let retrieve_private_key = TestEvent::new();
    decryptor.retrieve_matching_private_key(public_key_id, retrieve_private_key.cb());
    let private_key = retrieve_private_key.result()?;
    // Decrypt shared secret with that private key and peer public key.
    decryptor.decrypt_secret(&private_key, encrypted_key)
}

fn add_key_pair(fixture: &Fixture, private_key: &[u8], public_value: &[u8]) -> Status {
    let record_keys = TestEvent::new();
    fixture
        .decryptor
        .record_key_pair(private_key, public_value, record_keys.cb());
    let new_public_key_id = match record_keys.result() {
        Ok(id) => id,
        Err(error) => return error.into_status(),
    };
    let set_public_key = TestEvent::new();
    fixture
        .encryptor
        .update_asymmetric_key(public_value, new_public_key_id, set_public_key.cb());
    set_public_key.result()
}

fn add_new_key_pair(fixture: &Fixture) -> Status {
    // Generate new pair of private key and public value.
    let mut private_key = [0u8; KEY_SIZE];
    let mut public_value = [0u8; KEY_SIZE];
    generate_encryption_key_pair(&FakePrimitives, &mut private_key, &mut public_value);
    add_key_pair(fixture, &private_key, &public_value)
}

#[test]
fn encrypt_and_decrypt() {
    const TEST_STRING: &[u8] = b"ABCDEF";

    let fixture = Fixture::new();
    // Register new pair of private key and public value.
    let status = add_new_key_pair(&fixture);
    assert!(status.ok(), "{}", status.message());

    // Encrypt the test string using the last public value.
    let encrypted = value(encrypt_sync(&fixture.encryptor, TEST_STRING));

    // Decrypt shared secret with private asymmetric key.
    let shared_secret = value(decrypt_matching_secret(
        &fixture.decryptor,
        encrypted.encryption_info().public_key_id() as PublicKeyId,
        encrypted.encryption_info().encryption_key(),
    ));

    // Decrypt back.
    let decrypted = value(decrypt_sync(
        &fixture.decryptor,
        &shared_secret,
        encrypted.encrypted_wrapped_record(),
    ));

    assert_eq!(decrypted, TEST_STRING);
}

#[test]
fn no_public_key() {
    const TEST_STRING: &[u8] = b"ABCDEF";

    let fixture = Fixture::new();
    // Attempt to encrypt the test string.
    match encrypt_sync(&fixture.encryptor, TEST_STRING) {
        Ok(_) => panic!("encryption without a public key succeeded"),
        Err(error) => assert_eq!(error.code(), error::NOT_FOUND),
    }
}

#[test]
fn encrypt_and_decrypt_multiple() {
    const TEST_STRINGS: [&[u8]; 6] = [
        b"Rec1",
        b"Rec22",
        b"Rec333",
        b"Rec4444",
        b"Rec55555",
        b"Rec666666",
    ];
    // Encrypted records.
    let mut encrypted_records: Vec<EncryptedRecord> = Vec::new();

    let fixture = Fixture::new();

    // 1. Register first key pair.
    assert!(add_new_key_pair(&fixture).ok());

    // 2. Encrypt 3 test strings.
    for test_string in &TEST_STRINGS[0..3] {
        encrypted_records.push(value(encrypt_sync(&fixture.encryptor, test_string)));
    }

    // 3. Register second key pair.
    assert!(add_new_key_pair(&fixture).ok());

    // 4. Encrypt 2 test strings.
    for test_string in &TEST_STRINGS[3..5] {
        encrypted_records.push(value(encrypt_sync(&fixture.encryptor, test_string)));
    }

    // 3. Register third key pair.
    assert!(add_new_key_pair(&fixture).ok());

    // 4. Encrypt one more test strings.
    for test_string in &TEST_STRINGS[5..6] {
        encrypted_records.push(value(encrypt_sync(&fixture.encryptor, test_string)));
    }

    // For every encrypted record:
    for (i, encrypted) in encrypted_records.iter().enumerate() {
        // Decrypt encrypted_key with private asymmetric key.
        let shared_secret = value(decrypt_matching_secret(
            &fixture.decryptor,
            encrypted.encryption_info().public_key_id() as PublicKeyId,
            encrypted.encryption_info().encryption_key(),
        ));

        // Decrypt back.
        let decrypted = value(decrypt_sync(
            &fixture.decryptor,
            &shared_secret,
            encrypted.encrypted_wrapped_record(),
        ));

        // Verify match.
        assert_eq!(decrypted, TEST_STRINGS[i]);
    }
}

/// Starts the encryption of one string, as `SingleEncryptionContext::Start`.
/// Each step runs on a thread of the pool, and the response is called once.
fn start_single_encryption(
    test_string: Vec<u8>,
    public_key: Vec<u8>,
    public_key_id: PublicKeyId,
    encryptor: Arc<Encryptor<FakePrimitives>>,
    response: Callback<StatusOr<EncryptedRecord>>,
) {
    post_to_thread_pool(move || {
        let for_open = Arc::clone(&encryptor);
        encryptor.update_asymmetric_key(
            &public_key,
            public_key_id,
            Box::new(move |status: Status| {
                if !status.ok() {
                    response(Err(status.into()));
                    return;
                }
                post_to_thread_pool(move || {
                    for_open.open_record(Box::new(move |handle_result| {
                        let handle = match handle_result {
                            Ok(handle) => handle,
                            Err(error) => {
                                response(Err(error));
                                return;
                            }
                        };
                        post_to_thread_pool(move || add_and_close(handle, &test_string, response));
                    }));
                });
            }),
        );
    });
}

fn add_and_close(
    mut handle: Handle<FakePrimitives>,
    test_string: &[u8],
    response: Callback<StatusOr<EncryptedRecord>>,
) {
    let status = add_encrypt(&mut handle, test_string);
    if !status.ok() {
        response(Err(status.into()));
        return;
    }
    post_to_thread_pool(move || handle.close_record(response));
}

/// Starts the decryption of one record, as `SingleDecryptionContext::Start`.
fn start_single_decryption(
    encrypted_record: EncryptedRecord,
    decryptor: Arc<Decryptor<FakePrimitives>>,
    response: Callback<StatusOr<Vec<u8>>>,
) {
    post_to_thread_pool(move || {
        let for_secret = Arc::clone(&decryptor);
        let public_key_id = encrypted_record.encryption_info().public_key_id() as PublicKeyId;
        decryptor.retrieve_matching_private_key(
            public_key_id,
            Box::new(move |private_key_result: StatusOr<Vec<u8>>| {
                let private_key = match private_key_result {
                    Ok(private_key) => private_key,
                    Err(error) => {
                        response(Err(error));
                        return;
                    }
                };
                post_to_thread_pool(move || {
                    // Decrypt shared secret from private key and peer public key.
                    let shared_secret = match for_secret.decrypt_secret(
                        &private_key,
                        encrypted_record.encryption_info().encryption_key(),
                    ) {
                        Ok(shared_secret) => shared_secret,
                        Err(error) => {
                            response(Err(error));
                            return;
                        }
                    };
                    let for_open = Arc::clone(&for_secret);
                    post_to_thread_pool(move || {
                        for_open.open_record(
                            &shared_secret,
                            Box::new(move |handle_result| {
                                let handle = match handle_result {
                                    Ok(handle) => handle,
                                    Err(error) => {
                                        response(Err(error));
                                        return;
                                    }
                                };
                                let wrapped = encrypted_record.encrypted_wrapped_record().to_vec();
                                post_to_thread_pool(move || {
                                    add_and_close_decrypt(handle, wrapped, response)
                                });
                            }),
                        );
                    });
                });
            }),
        );
    });
}

fn add_and_close_decrypt(
    mut handle: crate::decryption::Handle<FakePrimitives>,
    wrapped: Vec<u8>,
    response: Callback<StatusOr<Vec<u8>>>,
) {
    let status = add_decrypt(&mut handle, &wrapped);
    if !status.ok() {
        response(Err(status.into()));
        return;
    }
    post_to_thread_pool(move || handle.close_record(response));
}

#[test]
fn encrypt_and_decrypt_multiple_parallel() {
    const TEST_STRINGS: [&[u8]; 6] = [
        b"Rec1",
        b"Rec22",
        b"Rec333",
        b"Rec4444",
        b"Rec55555",
        b"Rec666666",
    ];

    let fixture = Fixture::new();

    // Public and private key pairs in this test are reversed strings.
    let mut private_key_strings: Vec<Vec<u8>> = Vec::new();
    let mut public_value_strings: Vec<Vec<u8>> = Vec::new();
    for _ in 0..3 {
        // Generate new pair of private key and public value.
        let mut private_key = [0u8; KEY_SIZE];
        let mut public_value = [0u8; KEY_SIZE];
        generate_encryption_key_pair(&FakePrimitives, &mut private_key, &mut public_value);
        private_key_strings.push(private_key.to_vec());
        public_value_strings.push(public_value.to_vec());
    }

    // Register all key pairs for decryption.
    let record_results: Vec<TestEvent<StatusOr<PublicKeyId>>> = (0..public_value_strings.len())
        .map(|_| TestEvent::new())
        .collect();
    for (i, record_result) in record_results.iter().enumerate() {
        let decryptor = Arc::clone(&fixture.decryptor);
        let private_key = private_key_strings[i].clone();
        let public_value = public_value_strings[i].clone();
        let done_cb = record_result.cb();
        post_to_thread_pool(move || {
            decryptor.record_key_pair(&private_key, &public_value, done_cb);
        });
    }
    // Verify registration success.
    let mut public_value_ids: Vec<PublicKeyId> = Vec::new();
    for record_result in &record_results {
        public_value_ids.push(value(record_result.result()));
    }

    // Encrypt all records in parallel.
    let results: Vec<TestEvent<StatusOr<EncryptedRecord>>> =
        (0..TEST_STRINGS.len()).map(|_| TestEvent::new()).collect();
    for (i, test_string) in TEST_STRINGS.iter().enumerate() {
        // Choose random key pair.
        let i_key_pair = random_below(public_value_strings.len() as u64) as usize;
        start_single_encryption(
            test_string.to_vec(),
            public_value_strings[i_key_pair].clone(),
            public_value_ids[i_key_pair],
            Arc::clone(&fixture.encryptor),
            results[i].cb(),
        );
    }

    // Decrypt all records in parallel.
    let decryption_results: Vec<TestEvent<StatusOr<Vec<u8>>>> =
        (0..results.len()).map(|_| TestEvent::new()).collect();
    for (i, result) in results.iter().enumerate() {
        // Verify encryption success.
        let encrypted = value(result.result());
        // Decrypt and compare encrypted_record.
        start_single_decryption(
            encrypted,
            Arc::clone(&fixture.decryptor),
            decryption_results[i].cb(),
        );
    }

    // Verify decryption results.
    for (i, decryption_result) in decryption_results.iter().enumerate() {
        let decrypted = value(decryption_result.result());
        // Verify data match.
        assert_eq!(decrypted, TEST_STRINGS[i]);
    }
}
