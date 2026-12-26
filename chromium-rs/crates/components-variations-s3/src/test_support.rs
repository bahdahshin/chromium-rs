// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! SHA-1 for the tests. The obsolete primitives are a trait that the caller
//! supplies, and the tests need the real digest, as the C++ tests have it. SHA-1
//! is written here, from FIPS 180-4, since no crate offers it outside tests.

use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{
    PersistentPrefStore, PrefReadError, ReadErrorDelegate,
};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_segmentation_platform_s2::internal::constants::SEGMENTATION_CLIENT_RESULT_PREFS;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use std::cell::RefCell;
use std::rc::Rc;

/// The obsolete primitives with real SHA-1. HMAC and MD5 are not used by the
/// tests of this crate, so they are not available here.
pub struct ReferenceObsoletePrimitives;

impl ObsoletePrimitives for ReferenceObsoletePrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(Sha1State::new())
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by these tests")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by these tests")
    }
}

/// An incremental SHA-1.
#[derive(Clone)]
struct Sha1State {
    h: [u32; 5],
    buffer: Vec<u8>,
    length_bytes: u64,
}

impl Sha1State {
    fn new() -> Self {
        Sha1State {
            h: [
                0x6745_2301,
                0xefcd_ab89,
                0x98ba_dcfe,
                0x1032_5476,
                0xc3d2_e1f0,
            ],
            buffer: Vec::new(),
            length_bytes: 0,
        }
    }

    fn compress(h: &mut [u32; 5], block: &[u8]) {
        let mut w = [0u32; 80];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes([
                block[4 * i],
                block[4 * i + 1],
                block[4 * i + 2],
                block[4 * i + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = *h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5a82_7999),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        for (state, value) in h.iter_mut().zip([a, b, c, d, e]) {
            *state = state.wrapping_add(value);
        }
    }
}

impl HashState for Sha1State {
    fn update(&mut self, data: &[u8]) {
        self.length_bytes = self.length_bytes.wrapping_add(data.len() as u64);
        self.buffer.extend_from_slice(data);
        let full = self.buffer.len() / 64 * 64;
        let rest = self.buffer.split_off(full);
        for block in self.buffer.chunks_exact(64) {
            Sha1State::compress(&mut self.h, block);
        }
        self.buffer = rest;
    }

    fn finish(&mut self) -> Vec<u8> {
        let bit_length = self.length_bytes.wrapping_mul(8);
        let mut padding = vec![0x80u8];
        while (self.buffer.len() + padding.len()) % 64 != 56 {
            padding.push(0);
        }
        padding.extend_from_slice(&bit_length.to_be_bytes());
        let saved = self.length_bytes;
        self.update(&padding);
        self.length_bytes = saved;
        self.h.iter().flat_map(|word| word.to_be_bytes()).collect()
    }

    fn digest_size(&self) -> usize {
        20
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(self.clone())
    }
}

/// A user pref store that keeps its values in memory. It is always loaded, and
/// it has no disk writes, as in the test pref store of C++.
#[derive(Default)]
pub struct MemoryPrefStore {
    values: RefCell<Dict>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }

    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }

    fn remove_value(&self, key: &str, flags: u32) {
        // Only a value that was there is a change.
        if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
            self.report_value_changed(key, flags);
        }
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// A pref service with the client result pref registered, on an in-memory user
/// store.
pub fn make_pref_service_with_client_results() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    registry.register_preference(
        SEGMENTATION_CLIENT_RESULT_PREFS,
        Value::String(String::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}
