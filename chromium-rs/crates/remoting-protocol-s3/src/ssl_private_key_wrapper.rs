// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/ssl_private_key_wrapper.h` and
//! `remoting/base/ssl_private_key_wrapper.cc`.
//!
//! The C++ class implements the `network::mojom::SSLPrivateKey` Mojo interface.
//! Here the interface is the method [`SslPrivateKeyWrapper::sign`], whose
//! callback gets the `net::Error` as an `i32` and the signature bytes, as the
//! Mojo callback does.

use std::rc::{Rc, Weak};

use net_base_s2::net_error_list::ERR_FAILED;
use net_url_request_s3::ssl_private_key::SSLPrivateKey;

/// `kMaxSignatureInputSize`: the largest input that is signed.
const MAX_SIGNATURE_INPUT_SIZE: usize = 64 * 1024;

/// The callback of `SSLPrivateKeyWrapper::sign`: the error and the signature.
pub type SignCallback = Box<dyn FnOnce(i32, Vec<u8>)>;

/// `SSLPrivateKeyWrapper`: wraps a `net::SSLPrivateKey` for the Mojo interface.
pub struct SslPrivateKeyWrapper {
    ssl_private_key: Rc<dyn SSLPrivateKey>,
    /// Lives as long as the wrapper. Callbacks hold a `Weak` to it, which plays
    /// the role of the C++ `WeakPtrFactory`: a callback that arrives after the
    /// wrapper is gone is dropped without running.
    alive: Rc<()>,
}

impl SslPrivateKeyWrapper {
    /// Creates the wrapper around `ssl_private_key`.
    pub fn new(ssl_private_key: Rc<dyn SSLPrivateKey>) -> Self {
        Self {
            ssl_private_key,
            alive: Rc::new(()),
        }
    }

    /// `Sign()` of the Mojo interface. Inputs longer than 64 KB are refused with
    /// `ERR_FAILED` and an empty signature, without calling the key.
    pub fn sign(&self, algorithm: u16, input: &[u8], callback: SignCallback) {
        if input.len() > MAX_SIGNATURE_INPUT_SIZE {
            callback(ERR_FAILED, Vec::new());
            return;
        }
        let weak: Weak<()> = Rc::downgrade(&self.alive);
        self.ssl_private_key.sign(
            algorithm,
            input,
            Box::new(move |net_error, signature: &[u8]| {
                // The C++ callback is bound to a WeakPtr, so it does nothing once the
                // wrapper has been destroyed.
                if weak.upgrade().is_some() {
                    callback(net_error, signature.to_vec());
                }
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::{ERR_FAILED, OK};
    use net_url_request_s3::ssl_private_key::SignCallback as KeySignCallback;
    use std::cell::{Cell, RefCell};

    /// A key that records its calls and answers from a configured result.
    struct FakeKey {
        calls: RefCell<Vec<(u16, Vec<u8>)>>,
        result: Result<Vec<u8>, i32>,
        /// Whether the answer is delivered at once, or held until `release`.
        held: RefCell<Option<KeySignCallback>>,
        hold: bool,
    }

    impl FakeKey {
        fn new(result: Result<Vec<u8>, i32>, hold: bool) -> Self {
            Self {
                calls: RefCell::new(Vec::new()),
                result,
                held: RefCell::new(None),
                hold,
            }
        }
    }

    impl SSLPrivateKey for FakeKey {
        fn get_provider_name(&self) -> String {
            String::new()
        }
        fn get_algorithm_preferences(&self) -> Vec<u16> {
            Vec::new()
        }
        fn sign(&self, algorithm: u16, input: &[u8], callback: KeySignCallback) {
            self.calls.borrow_mut().push((algorithm, input.to_vec()));
            if self.hold {
                *self.held.borrow_mut() = Some(callback);
                return;
            }
            match &self.result {
                Ok(sig) => callback(OK, sig),
                Err(code) => callback(*code, &[]),
            }
        }
    }

    /// `kTestAlgorithm`: ecdsa_secp256r1_sha256.
    const TEST_ALGORITHM: u16 = 0x0403;
    /// `kTestSignature`.
    const TEST_SIGNATURE: [u8; 5] = [1, 2, 3, 4, 5];

    #[test]
    fn sign_passes_result_through() {
        let key = Rc::new(FakeKey::new(Ok(TEST_SIGNATURE.to_vec()), false));
        let wrapper = SslPrivateKeyWrapper::new(key.clone());
        let got = Rc::new(RefCell::new(None));
        let got2 = Rc::clone(&got);
        wrapper.sign(
            TEST_ALGORITHM,
            b"test",
            Box::new(move |err, sig| *got2.borrow_mut() = Some((err, sig))),
        );
        assert_eq!(
            key.calls.borrow().as_slice(),
            &[(TEST_ALGORITHM, b"test".to_vec())]
        );
        assert_eq!(got.borrow().clone(), Some((OK, TEST_SIGNATURE.to_vec())));
    }

    #[test]
    fn sign_passes_error_through() {
        let key = Rc::new(FakeKey::new(Err(ERR_FAILED), false));
        let wrapper = SslPrivateKeyWrapper::new(key.clone());
        let got = Rc::new(RefCell::new(None));
        let got2 = Rc::clone(&got);
        wrapper.sign(
            TEST_ALGORITHM,
            b"test",
            Box::new(move |err, sig| *got2.borrow_mut() = Some((err, sig))),
        );
        assert_eq!(key.calls.borrow().len(), 1);
        assert_eq!(got.borrow().clone(), Some((ERR_FAILED, Vec::new())));
    }

    #[test]
    fn oversized_input_is_refused_without_calling_key() {
        let key = Rc::new(FakeKey::new(Ok(vec![1]), false));
        let wrapper = SslPrivateKeyWrapper::new(key.clone());
        // 70 KB, which is above the 64 KB limit.
        let input = vec![0xBBu8; 70 * 1024];
        let got = Rc::new(RefCell::new(None));
        let got2 = Rc::clone(&got);
        wrapper.sign(
            TEST_ALGORITHM,
            &input,
            Box::new(move |err, sig| *got2.borrow_mut() = Some((err, sig))),
        );
        assert!(key.calls.borrow().is_empty());
        assert_eq!(got.borrow().clone(), Some((ERR_FAILED, Vec::new())));
    }

    #[test]
    fn input_at_limit_is_signed() {
        let key = Rc::new(FakeKey::new(Ok(vec![5]), false));
        let wrapper = SslPrivateKeyWrapper::new(key.clone());
        let input = vec![0u8; MAX_SIGNATURE_INPUT_SIZE];
        let ran = Rc::new(Cell::new(false));
        let ran2 = Rc::clone(&ran);
        wrapper.sign(1, &input, Box::new(move |_, _| ran2.set(true)));
        assert_eq!(key.calls.borrow().len(), 1);
        assert!(ran.get());
    }

    #[test]
    fn callback_is_dropped_when_wrapper_is_gone() {
        let key = Rc::new(FakeKey::new(Ok(vec![5]), true));
        let ran = Rc::new(Cell::new(false));
        {
            let wrapper = SslPrivateKeyWrapper::new(key.clone());
            let ran2 = Rc::clone(&ran);
            wrapper.sign(1, &[1], Box::new(move |_, _| ran2.set(true)));
        }
        let held = key.held.borrow_mut().take();
        if let Some(callback) = held {
            callback(OK, &[5]);
        }
        assert!(!ran.get());
    }
}
