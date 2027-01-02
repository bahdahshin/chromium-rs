// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `browser_bound_key_store_desktop_unittest.cc`: the tests that run on Linux
//! and ChromeOS. The two tests of the Windows `SelectAlgorithm` branch, and the
//! macOS and Windows branches of the other tests, are other-system.
//!
//! `MockUnexportableKeyProvider` is [`FakeKeyProvider`]: it records each call,
//! returns the key that the test set, and moves the clock forward by the latency
//! that the test set, as the C++ `FastForwardBy` does under mock time.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};
use device_fido_s1::fido_constants::CoseAlgorithmIdentifier;
use device_fido_s5::public_key_credential_params::CredentialInfo;

use super::*;

/// A signing key. The number says which key came back.
#[derive(Clone, Debug, PartialEq)]
struct FakeSigningKey {
    id: u32,
}

/// A fake for `MockUnexportableKeyProvider`.
struct FakeKeyProvider {
    /// The clock that the store reads. The calls of the provider move it on.
    ticks: Rc<Cell<TimeTicks>>,
    /// Returned by `FromWrappedSigningKeySlowly`, once.
    wrapped_key: RefCell<Option<FakeSigningKey>>,
    /// Moves the clock on in `FromWrappedSigningKeySlowly`.
    wrapped_key_latency: Cell<TimeDelta>,
    /// Returned by `GenerateSigningKeySlowly`, once.
    generated_key: RefCell<Option<FakeSigningKey>>,
    /// Moves the clock on in `GenerateSigningKeySlowly`.
    generated_key_latency: Cell<TimeDelta>,
    wrapped_key_calls: RefCell<Vec<Vec<u8>>>,
    generate_calls: RefCell<Vec<Vec<SignatureKind>>>,
    delete_calls: RefCell<Vec<Vec<Vec<u8>>>>,
}

impl FakeKeyProvider {
    fn new(ticks: Rc<Cell<TimeTicks>>) -> Self {
        Self {
            ticks,
            wrapped_key: RefCell::new(None),
            wrapped_key_latency: Cell::new(TimeDelta::ZERO),
            generated_key: RefCell::new(None),
            generated_key_latency: Cell::new(TimeDelta::ZERO),
            wrapped_key_calls: RefCell::new(Vec::new()),
            generate_calls: RefCell::new(Vec::new()),
            delete_calls: RefCell::new(Vec::new()),
        }
    }

    fn advance(&self, delta: TimeDelta) {
        self.ticks.set(self.ticks.get() + delta);
    }
}

impl UnexportableKeyProvider for FakeKeyProvider {
    type SigningKey = FakeSigningKey;

    fn signing_key_from_wrapped_slowly(&self, wrapped_key: &[u8]) -> Option<FakeSigningKey> {
        self.wrapped_key_calls
            .borrow_mut()
            .push(wrapped_key.to_vec());
        self.advance(self.wrapped_key_latency.get());
        self.wrapped_key.borrow_mut().take()
    }

    fn generate_signing_key_slowly(&self, algorithms: &[SignatureKind]) -> Option<FakeSigningKey> {
        self.generate_calls.borrow_mut().push(algorithms.to_vec());
        self.advance(self.generated_key_latency.get());
        self.generated_key.borrow_mut().take()
    }

    fn as_stateful_unexportable_key_provider(
        &self,
    ) -> Option<&dyn StatefulUnexportableKeyProvider> {
        Some(self as &dyn StatefulUnexportableKeyProvider)
    }

    fn select_algorithm(&self, _algorithms: &[SignatureKind]) -> Option<SignatureKind> {
        None
    }
}

impl StatefulUnexportableKeyProvider for FakeKeyProvider {
    fn delete_wrapped_keys_slowly(&self, wrapped_keys: Vec<Vec<u8>>) {
        self.delete_calls.borrow_mut().push(wrapped_keys);
    }
}

/// The clock that the fake provider moves.
struct FakeTickClock {
    ticks: Rc<Cell<TimeTicks>>,
}

impl TickClock for FakeTickClock {
    fn now_ticks(&self) -> TimeTicks {
        self.ticks.get()
    }
}

type Store = BrowserBoundKeyStoreDesktop<FakeKeyProvider, FakeTickClock>;

/// The store of the fixture, with its clock and histograms.
struct Fixture {
    histograms: Histograms,
    store: Store,
}

impl Fixture {
    /// The fixture with a key provider.
    fn new() -> Self {
        let ticks = Rc::new(Cell::new(TimeTicks::default()));
        let histograms = Histograms::default();
        let store = Store::new(
            Some(FakeKeyProvider::new(Rc::clone(&ticks))),
            FakeTickClock {
                ticks: Rc::clone(&ticks),
            },
            histograms.clone(),
        );
        Self { histograms, store }
    }

    /// The store that the test makes with no provider (`nullptr`).
    fn with_null_key_provider() -> Self {
        let ticks = Rc::new(Cell::new(TimeTicks::default()));
        let histograms = Histograms::default();
        let store = Store::new(
            None,
            FakeTickClock {
                ticks: Rc::clone(&ticks),
            },
            histograms.clone(),
        );
        Self { histograms, store }
    }

    /// The provider of the store, which the fixture always has.
    fn provider(&self) -> &FakeKeyProvider {
        self.store
            .key_provider
            .as_ref()
            .unwrap_or_else(|| panic!("the fixture has a key provider"))
    }
}

/// `kCredentialId`.
fn credential_id() -> Vec<u8> {
    vec![0, 1, 2, 3, 4]
}

/// `kAllowedCredentials`: ES256, an unsupported EdDSA, and RS256.
fn allowed_credentials() -> CredentialInfoList {
    [
        CoseAlgorithmIdentifier::Es256,
        CoseAlgorithmIdentifier::EdDsa,
        CoseAlgorithmIdentifier::Rs256,
    ]
    .into_iter()
    .map(|algorithm| CredentialInfo {
        algorithm: algorithm as i32,
        ..Default::default()
    })
    .collect()
}

/// The algorithms that a new key is asked for, from [`allowed_credentials`].
fn expected_algorithms() -> Vec<SignatureKind> {
    vec![SignatureKind::EcdsaSha256, SignatureKind::RsaPkcs1Sha256]
}

/// `ExpectUniqueTimeSample`: one sample, of the latency in milliseconds.
fn expect_unique_time_sample(histograms: &Histograms, name: &str, latency: TimeDelta) {
    assert_eq!(histograms.samples(name), vec![latency.in_millis()]);
}

/// `ExpectTotalCount`.
fn expect_total_count(histograms: &Histograms, name: &str, count: usize) {
    assert_eq!(histograms.total(name), count);
}

/// The samples of the histograms that the store records, in all. `Histograms`
/// has no count by prefix, so the names are listed.
fn total_of_store_histograms(histograms: &Histograms) -> usize {
    [
        "GetKeyLatency.KeyFound",
        "GetKeyLatency.KeyNotFound",
        "CreateKeyLatency",
        "DeviceSupportsHardwareKeysLatency.Supported",
        "DeviceSupportsHardwareKeysLatency.NotSupported",
    ]
    .iter()
    .map(|suffix| {
        histograms.total(&format!(
            "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.{suffix}"
        ))
    })
    .sum()
}

#[test]
fn get_or_create_browser_bound_key_for_credential_id_get() {
    let fixture = Fixture::new();
    *fixture.provider().wrapped_key.borrow_mut() = Some(FakeSigningKey { id: 1 });

    let key = fixture
        .store
        .get_or_create_browser_bound_key_for_credential_id(
            &credential_id(),
            &allowed_credentials(),
        );
    assert!(key.is_some());
    assert_eq!(
        key.map(|key| key.signing_key().clone()),
        Some(FakeSigningKey { id: 1 })
    );
    assert_eq!(
        fixture.provider().wrapped_key_calls.borrow().clone(),
        vec![credential_id()]
    );
    assert!(fixture.provider().generate_calls.borrow().is_empty());
}

#[test]
fn get_or_create_browser_bound_key_for_credential_id_create() {
    let fixture = Fixture::new();
    *fixture.provider().generated_key.borrow_mut() = Some(FakeSigningKey { id: 2 });

    let key = fixture
        .store
        .get_or_create_browser_bound_key_for_credential_id(
            &credential_id(),
            &allowed_credentials(),
        );
    assert!(key.is_some());
    assert_eq!(
        key.map(|key| key.signing_key().clone()),
        Some(FakeSigningKey { id: 2 })
    );
    assert_eq!(
        fixture.provider().wrapped_key_calls.borrow().clone(),
        vec![credential_id()]
    );
    assert_eq!(
        fixture.provider().generate_calls.borrow().clone(),
        vec![expected_algorithms()]
    );
}

#[test]
fn get_or_create_browser_bound_key_for_credential_id_create_fails() {
    let fixture = Fixture::new();

    let key = fixture
        .store
        .get_or_create_browser_bound_key_for_credential_id(
            &credential_id(),
            &allowed_credentials(),
        );
    assert!(key.is_none());
    assert_eq!(
        fixture.provider().wrapped_key_calls.borrow().clone(),
        vec![credential_id()]
    );
    assert_eq!(
        fixture.provider().generate_calls.borrow().clone(),
        vec![expected_algorithms()]
    );
}

#[test]
fn get_or_create_browser_bound_key_for_credential_id_null_key_provider() {
    let fixture = Fixture::with_null_key_provider();

    let key = fixture
        .store
        .get_or_create_browser_bound_key_for_credential_id(
            &credential_id(),
            &allowed_credentials(),
        );
    assert!(key.is_none());
}

#[test]
fn delete_browser_bound_key() {
    let fixture = Fixture::new();

    fixture.store.delete_browser_bound_key(credential_id());
    assert_eq!(
        fixture.provider().delete_calls.borrow().clone(),
        vec![vec![credential_id()]]
    );
}

#[test]
fn delete_browser_bound_key_null_key_provider() {
    let fixture = Fixture::new();
    let null_store = Fixture::with_null_key_provider();

    null_store.store.delete_browser_bound_key(credential_id());
    // The provider of the fixture is not the provider of the null store.
    assert!(fixture.provider().delete_calls.borrow().is_empty());
}

#[test]
fn get_device_supports_hardware_keys() {
    let fixture = Fixture::new();

    assert!(!fixture.store.get_device_supports_hardware_keys());
}

#[test]
fn get_device_supports_hardware_keys_null_key_provider() {
    let fixture = Fixture::with_null_key_provider();

    assert!(!fixture.store.get_device_supports_hardware_keys());
}

#[test]
fn metrics_get_or_create_browser_bound_key_for_credential_id_get() {
    let fixture = Fixture::new();
    let get_key_latency = TimeDelta::from_micros(10);
    fixture.provider().wrapped_key_latency.set(get_key_latency);
    *fixture.provider().wrapped_key.borrow_mut() = Some(FakeSigningKey { id: 1 });

    fixture
        .store
        .get_or_create_browser_bound_key_for_credential_id(
            &credential_id(),
            &allowed_credentials(),
        );

    expect_unique_time_sample(
        &fixture.histograms,
        "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.GetKeyLatency.KeyFound",
        get_key_latency,
    );
    expect_total_count(
        &fixture.histograms,
        "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.GetKeyLatency.KeyNotFound",
        0,
    );
    expect_total_count(
        &fixture.histograms,
        "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.CreateKeyLatency",
        0,
    );
}

#[test]
fn metrics_get_or_create_browser_bound_key_for_credential_id_create() {
    let fixture = Fixture::new();
    let get_key_latency = TimeDelta::from_micros(10);
    let create_key_latency = TimeDelta::from_micros(20);
    fixture.provider().wrapped_key_latency.set(get_key_latency);
    fixture
        .provider()
        .generated_key_latency
        .set(create_key_latency);
    *fixture.provider().generated_key.borrow_mut() = Some(FakeSigningKey { id: 2 });

    fixture
        .store
        .get_or_create_browser_bound_key_for_credential_id(
            &credential_id(),
            &allowed_credentials(),
        );

    expect_unique_time_sample(
        &fixture.histograms,
        "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.GetKeyLatency.KeyNotFound",
        get_key_latency,
    );
    expect_unique_time_sample(
        &fixture.histograms,
        "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.CreateKeyLatency",
        create_key_latency,
    );
    expect_total_count(
        &fixture.histograms,
        "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.GetKeyLatency.KeyFound",
        0,
    );
}

#[test]
fn metrics_get_device_supports_hardware_keys() {
    let fixture = Fixture::new();

    assert!(!fixture.store.get_device_supports_hardware_keys());
    expect_unique_time_sample(
        &fixture.histograms,
        "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.DeviceSupportsHardwareKeysLatency.NotSupported",
        TimeDelta::default(),
    );
}

#[test]
fn metrics_get_device_supports_hardware_keys_multiple_calls() {
    let fixture = Fixture::new();

    // There shouldn't be any recorded metrics before the first call.
    assert_eq!(
        fixture.histograms.total(
            "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.DeviceSupportsHardwareKeysLatency.Supported"
        ) + fixture.histograms.total(
            "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.DeviceSupportsHardwareKeysLatency.NotSupported"
        ),
        0
    );

    // The first call to GetDeviceSupportsHardwareKeys() should be recorded.
    fixture.store.get_device_supports_hardware_keys();
    assert_eq!(total_of_store_histograms(&fixture.histograms), 1);

    // Subsequent calls should not be recorded, as the result should be cached.
    fixture.store.get_device_supports_hardware_keys();
    assert_eq!(total_of_store_histograms(&fixture.histograms), 1);
}
