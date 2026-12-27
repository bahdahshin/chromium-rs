// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the virtual authenticator with a fake key library. The expected
//! values come from reading `device/fido/virtual_fido_device.cc`. The C++ file
//! has no unit tests of its own.

use super::*;
use std::cell::{Cell, RefCell};

use chromium_base::time::TestClock;
use crypto_s1::reference::ReferencePrimitives;

/// A fake key library. A key is a number, and its PKCS#8 form is one byte.
#[derive(Default)]
struct FakeKeys {
    next: Cell<u32>,
    attestation_extensions: RefCell<Vec<Vec<Extension>>>,
    attestation_subjects: RefCell<Vec<String>>,
}

impl VirtualKeys<u32> for FakeKeys {
    fn generate(&self, _kind: KeyKind) -> Option<u32> {
        let key = self.next.get();
        self.next.set(key + 1);
        Some(key)
    }

    fn key_kind(&self, _key: &u32) -> Option<KeyKind> {
        Some(KeyKind::EcP256)
    }

    fn parse_pkcs8(&self, pkcs8: &[u8]) -> Option<u32> {
        pkcs8.first().map(|byte| u32::from(*byte))
    }

    fn to_pkcs8(&self, key: &u32) -> Vec<u8> {
        vec![*key as u8]
    }

    fn to_x962_point(&self, _key: &u32) -> Vec<u8> {
        vec![4, 5, 6]
    }

    fn sign(&self, _kind: KeyKind, key: &u32, message: &[u8]) -> Vec<u8> {
        let mut out = vec![b's', b'i', b'g', *key as u8];
        out.extend_from_slice(message);
        out
    }

    fn public_key_encodings(&self, key: &u32) -> (Vec<u8>, Vec<u8>) {
        (vec![1, *key as u8], vec![2, *key as u8])
    }

    fn attestation_certificate(
        &self,
        _key: &u32,
        subject: &str,
        serial_number: u32,
        _not_valid_before: Time,
        _not_valid_after: Time,
        extensions: &[Extension],
    ) -> Option<Vec<u8>> {
        assert_eq!(serial_number, 1);
        self.attestation_extensions
            .borrow_mut()
            .push(extensions.to_vec());
        self.attestation_subjects
            .borrow_mut()
            .push(subject.to_string());
        Some(subject.as_bytes().to_vec())
    }
}

/// A random source that always gives 7.
struct SevenRandom;

impl SecureRandom for SevenRandom {
    fn fill(&self, out: &mut [u8]) {
        out.fill(7);
    }
}

#[test]
fn key_algorithm_support() {
    assert!(PrivateKey::<u32>::is_algorithm_supported(-7));
    assert!(PrivateKey::<u32>::is_algorithm_supported(-35));
    assert!(PrivateKey::<u32>::is_algorithm_supported(-257));
    assert!(PrivateKey::<u32>::is_algorithm_supported(-8));
    assert!(PrivateKey::<u32>::is_algorithm_supported(-48));
    assert!(PrivateKey::<u32>::is_algorithm_supported(-49));
    assert!(PrivateKey::<u32>::is_algorithm_supported(-50));
    assert!(PrivateKey::<u32>::is_algorithm_supported(146919568));
    // Es512 is not supported.
    assert!(!PrivateKey::<u32>::is_algorithm_supported(-36));
    assert!(!PrivateKey::<u32>::is_algorithm_supported(12345));
}

#[test]
fn invalid_for_testing_key_signs_sig_and_has_no_pkcs8() {
    let keys = FakeKeys::default();
    let key = PrivateKey::<u32>::new(&keys, CoseAlgorithmIdentifier::InvalidForTesting);
    assert_eq!(key.sign(&keys, b"abc"), b"sig".to_vec());
    assert!(key.get_pkcs8_private_key(&keys).is_empty());
    assert_eq!(key.algorithm(), CoseAlgorithmIdentifier::InvalidForTesting);
}

#[test]
fn private_key_from_pkcs8_maps_the_key_kind_to_its_algorithm() {
    let keys = FakeKeys::default();
    let key = PrivateKey::<u32>::from_pkcs8(&keys, &[9]).expect("parses");
    assert_eq!(key.algorithm(), CoseAlgorithmIdentifier::Es256);
    assert_eq!(key.get_pkcs8_private_key(&keys), vec![9]);
    assert!(PrivateKey::<u32>::from_pkcs8(&keys, &[]).is_none());
}

#[test]
fn invalid_for_testing_public_key_is_a_cbor_map_of_the_invalid_value() {
    let keys = FakeKeys::default();
    let key = PrivateKey::<u32>::new(&keys, CoseAlgorithmIdentifier::InvalidForTesting);
    let public_key = key.get_public_key(&keys).expect("has a public key");
    assert_eq!(public_key.algorithm, 146919568);
    assert!(public_key.der_bytes.is_none());
    // A map of two entries, 0xa2: the key 1 (kKty) and the key 3 (kAlg), each
    // with the value 146919568 = 0x08c1d090 as a 4-byte unsigned integer.
    assert_eq!(
        public_key.cose_key_bytes,
        vec![0xa2, 0x01, 0x1a, 0x08, 0xc1, 0xd0, 0x90, 0x03, 0x1a, 0x08, 0xc1, 0xd0, 0x90]
    );
}

#[test]
fn ec_key_public_key_uses_the_library_encodings() {
    let keys = FakeKeys::default();
    let key = PrivateKey::<u32>::new(&keys, CoseAlgorithmIdentifier::Es256);
    let public_key = key.get_public_key(&keys).expect("has a public key");
    assert_eq!(public_key.algorithm, -7);
    assert_eq!(public_key.cose_key_bytes, vec![1, 0]);
    assert_eq!(public_key.der_bytes, Some(vec![2, 0]));
}

#[test]
fn generate_attestation_certificate_encodes_the_transport() {
    let keys = FakeKeys::default();
    let clock = TestClock::default();
    let device = VirtualFidoDevice::<u32>::new(&SevenRandom);
    let cases = [
        (FidoTransportProtocol::Hybrid, [3, 2, 6, 0x40]),
        (FidoTransportProtocol::BluetoothLowEnergy, [3, 2, 6, 0x40]),
        (
            FidoTransportProtocol::UsbHumanInterfaceDevice,
            [3, 2, 5, 0x20],
        ),
        (
            FidoTransportProtocol::NearFieldCommunication,
            [3, 2, 4, 0x10],
        ),
        (FidoTransportProtocol::SmartCard, [3, 2, 4, 0x10]),
        (FidoTransportProtocol::Internal, [3, 2, 3, 0x08]),
    ];
    for (transport, _) in cases {
        device.mutable_state().transport = transport;
        let cert = device.generate_attestation_certificate(&keys, &clock, false, true);
        assert!(cert.is_some());
    }
    let recorded = keys.attestation_extensions.borrow();
    for (index, (_, expected)) in cases.iter().enumerate() {
        let extensions = &recorded[index];
        assert_eq!(extensions.len(), 2);
        assert_eq!(extensions[0].oid, vec![0x55, 0x1d, 0x13]);
        assert!(extensions[0].critical);
        assert_eq!(extensions[0].contents, vec![0x30, 0x00]);
        assert_eq!(
            extensions[1].oid,
            vec![0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0xe5, 0x1c, 0x02, 0x01, 0x01]
        );
        assert!(!extensions[1].critical);
        assert_eq!(extensions[1].contents, expected.to_vec());
    }
}

#[test]
fn generate_attestation_certificate_without_transports_has_one_extension() {
    let keys = FakeKeys::default();
    let clock = TestClock::default();
    let device = VirtualFidoDevice::<u32>::new(&SevenRandom);
    device
        .generate_attestation_certificate(&keys, &clock, true, false)
        .expect("certificate");
    let recorded = keys.attestation_extensions.borrow();
    assert_eq!(recorded[0].len(), 1);
    let subjects = keys.attestation_subjects.borrow();
    assert_eq!(
        subjects[0],
        "C=US, O=Chromium, OU=Authenticator Attestation, CN=Individual Certificate"
    );
}

#[test]
fn device_id_has_prefix_and_hex_suffix() {
    let device = VirtualFidoDevice::<u32>::new(&SevenRandom);
    let id = device.get_id();
    assert_eq!(id, format!("VirtualFidoDevice-{}", "07".repeat(32)));
    device.mutable_state().device_id_override = Some("override".to_string());
    assert_eq!(device.get_id(), "override");
}

#[test]
fn non_resident_registrations_are_found_erased_and_counted() {
    let keys = FakeKeys::default();
    let mut state = State::<u32>::new();
    assert!(state.inject_registration_for_rp_id(&keys, &ReferencePrimitives, &[1], "a.com"));
    assert!(!state.inject_registration_for_rp_id(&keys, &ReferencePrimitives, &[1], "b.com"));
    assert_eq!(state.num_registrations(), 1);
    assert_eq!(state.num_resident_registrations(), 0);
    let found = state.find_registration(&[1]).expect("found");
    assert_eq!(
        found.application_parameter,
        crypto_s1::hash::sha256(&ReferencePrimitives, b"a.com")
    );
    assert!(state.erase_registration(&[1]));
    assert!(!state.erase_registration(&[1]));
    assert_eq!(state.num_registrations(), 0);
}

#[test]
fn resident_limit_is_per_rp_and_user() {
    let keys = FakeKeys::default();
    let mut state = State::<u32>::new();
    assert!(state.inject_resident_key_from_values(
        &keys,
        &ReferencePrimitives,
        &[1],
        "a.com",
        &[9],
        None,
        None
    ));
    // The limit is one credential per (RP, user), so this one is refused.
    assert!(!state.inject_resident_key_from_values(
        &keys,
        &ReferencePrimitives,
        &[2],
        "a.com",
        &[9],
        None,
        None
    ));
    // A different user has its own limit.
    assert!(state.inject_resident_key_from_values(
        &keys,
        &ReferencePrimitives,
        &[3],
        "a.com",
        &[8],
        None,
        None
    ));
    assert_eq!(state.num_resident_registrations(), 2);
    assert_eq!(state.num_registrations(), 2);
}

#[test]
fn erasing_one_of_two_resident_credentials_keeps_the_user_entry() {
    let keys = FakeKeys::default();
    let mut state = State::<u32>::new();
    state.maximum_credential_count_per_rp_and_user = 2;
    assert!(state.inject_resident_key_from_values(
        &keys,
        &ReferencePrimitives,
        &[1],
        "a.com",
        &[9],
        None,
        None
    ));
    assert!(state.inject_resident_key_from_values(
        &keys,
        &ReferencePrimitives,
        &[2],
        "a.com",
        &[9],
        None,
        None
    ));
    assert!(state.erase_registration(&[1]));
    assert_eq!(state.resident_registrations.len(), 1);
    assert_eq!(state.num_resident_registrations(), 1);
    assert!(state.erase_registration(&[2]));
    assert!(state.resident_registrations.is_empty());
}

#[test]
fn get_all_registrations_lists_non_resident_before_resident() {
    let keys = FakeKeys::default();
    let mut state = State::<u32>::new();
    assert!(state.inject_resident_key_from_values(
        &keys,
        &ReferencePrimitives,
        &[5],
        "a.com",
        &[9],
        None,
        None
    ));
    assert!(state.inject_registration_for_rp_id(&keys, &ReferencePrimitives, &[4], "b.com"));
    let all = state.get_all_registrations();
    let ids: Vec<&[u8]> = all.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, vec![&[4u8][..], &[5u8][..]]);
    state.clear_registrations();
    assert_eq!(state.num_registrations(), 0);
}

#[test]
fn store_new_key_skips_dummy_registrations() {
    let keys = FakeKeys::default();
    let device = VirtualFidoDevice::<u32>::new(&SevenRandom);
    let bogus = RegistrationData::with_key(
        Box::new(PrivateKey::new(&keys, CoseAlgorithmIdentifier::Es256)),
        BOGUS_APP_PARAM,
        Some(0),
    );
    device.store_new_key(&ReferencePrimitives, &[1], bogus);
    assert_eq!(device.mutable_state().num_registrations(), 0);

    let stored = RegistrationData::for_rp_id(&keys, &ReferencePrimitives, "example.com");
    device.store_new_key(&ReferencePrimitives, &[2], stored);
    assert_eq!(device.mutable_state().num_registrations(), 1);
}

#[test]
fn store_new_key_notifies_observers_with_the_stored_credential() {
    struct Recorder {
        created: RefCell<Vec<(Vec<u8>, u64)>>,
    }
    impl Observer<u32> for Recorder {
        fn on_credential_created(&self, credential: Credential<'_, u32>) {
            self.created
                .borrow_mut()
                .push((credential.0.to_vec(), credential.1.creation_order));
        }
        fn on_credential_deleted(&self, _credential_id: &[u8]) {}
        fn on_credential_updated(&self, _credential: Credential<'_, u32>) {}
        fn on_assertion(&self, _credential: Credential<'_, u32>) {}
    }

    let keys = FakeKeys::default();
    let device = VirtualFidoDevice::<u32>::new(&SevenRandom);
    let concrete = Rc::new(Recorder {
        created: RefCell::new(Vec::new()),
    });
    let recorder: Rc<dyn Observer<u32>> = concrete.clone();
    device.mutable_state().add_observer(&recorder);

    let stored = RegistrationData::for_rp_id(&keys, &ReferencePrimitives, "example.com");
    device.store_new_key(&ReferencePrimitives, &[7], stored);
    let stored_again = RegistrationData::for_rp_id(&keys, &ReferencePrimitives, "example.com");
    device.store_new_key(&ReferencePrimitives, &[8], stored_again);

    // The creation order starts at 0 and is assigned per stored credential.
    assert_eq!(
        *concrete.created.borrow(),
        vec![(vec![7u8], 0), (vec![8u8], 1)]
    );
}

#[test]
fn simulate_press_uses_the_callback_and_defaults_to_a_press() {
    let device = VirtualFidoDevice::<u32>::new(&SevenRandom);
    assert!(device.simulate_press());
    device.mutable_state().simulate_press_callback =
        Some(Rc::new(|_device: &VirtualFidoDevice<u32>| false));
    assert!(!device.simulate_press());
}

#[test]
fn try_wink_runs_the_callback_at_once() {
    let device = VirtualFidoDevice::<u32>::new(&SevenRandom);
    let ran = Rc::new(Cell::new(false));
    let flag = Rc::clone(&ran);
    device.try_wink(Box::new(move || flag.set(true)));
    assert!(ran.get());
}

#[test]
fn device_transport_and_static_attestation_key() {
    let device = VirtualFidoDevice::<u32>::new(&SevenRandom);
    assert_eq!(
        device.device_transport(),
        FidoTransportProtocol::UsbHumanInterfaceDevice
    );
    assert_eq!(
        VirtualFidoDevice::<u32>::get_attestation_key().len(),
        ATTESTATION_KEY.len()
    );
    assert_eq!(ATTESTATION_KEY.len(), 138);
}

#[test]
fn default_state_values() {
    let state = State::<u32>::new();
    assert_eq!(state.attestation_cert_common_name, "Batch Certificate");
    assert_eq!(
        state.individual_attestation_cert_common_name,
        "Individual Certificate"
    );
    assert_eq!(state.pin_retries, 8);
    assert_eq!(state.uv_retries, 5);
    assert_eq!(state.min_pin_length, 4);
    assert_eq!(state.large_blob, DEFAULT_LARGE_BLOB_ARRAY.to_vec());
    assert_eq!(
        state.cancel_response_code,
        CtapDeviceResponseCode::Ctap2ErrKeepAliveCancel
    );
}

#[test]
fn registration_data_default_key_is_es256() {
    let keys = FakeKeys::default();
    let registration = RegistrationData::<u32>::new_default(&keys);
    assert_eq!(
        registration.private_key.algorithm(),
        CoseAlgorithmIdentifier::Es256
    );
    assert_eq!(registration.counter, Some(0));
    assert_eq!(registration.protection, CredProtect::UvOptional);
    assert!(!registration.is_resident);
}

#[test]
fn inject_opaque_large_blob_changes_the_array_and_clear_restores_it() {
    let mut state = State::<u32>::new();
    state.inject_opaque_large_blob(&ReferencePrimitives, Value::Integer(5));
    assert_ne!(state.large_blob, DEFAULT_LARGE_BLOB_ARRAY.to_vec());
    state.clear_large_blobs();
    assert_eq!(state.large_blob, DEFAULT_LARGE_BLOB_ARRAY.to_vec());
}
