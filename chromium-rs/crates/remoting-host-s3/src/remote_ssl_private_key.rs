// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/remote_ssl_private_key.h` and `.cc`.
//!
//! The key lives in another process, which holds the signing operation. The
//! Mojo pipe to it is the trait `SslPrivateKeyRemote`, which the caller
//! supplies.

use std::sync::Arc;

use net_base_s2::net_error_list::ERR_FAILED;
use net_url_request_s3::ssl_private_key::{SSLPrivateKey, SignCallback};

/// The largest input that is sent to the remote key, in bytes (64 KB).
pub const MAX_SIGNATURE_INPUT_SIZE: usize = 64 * 1024;

/// The pipe to the remote `network::mojom::SSLPrivateKey`.
pub trait SslPrivateKeyRemote: Send + Sync {
    /// Whether the pipe was ever bound. The C++ `Remote::is_bound()`.
    fn is_bound(&self) -> bool;

    /// Whether the other end is still connected. The C++
    /// `Remote::is_connected()`.
    fn is_connected(&self) -> bool;

    /// Asks the remote end to sign `input`. The callback gets the net error
    /// and the signature. If the pipe drops the callback without running it,
    /// the callback is dropped.
    fn sign(&self, algorithm: u16, input: Vec<u8>, callback: Box<dyn FnOnce(i32, Vec<u8>)>);
}

/// Runs the callback with `ERR_FAILED` and an empty signature if it is dropped
/// without running. This is `mojo::WrapCallbackWithDefaultInvokeIfNotRun()`.
struct DefaultInvokeIfNotRun {
    callback: Option<SignCallback>,
}

impl Drop for DefaultInvokeIfNotRun {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            callback(ERR_FAILED, &[]);
        }
    }
}

/// A key that signs with the remote end of a Mojo pipe.
pub struct RemoteSSLPrivateKey {
    provider_name: String,
    algorithm_preferences: Vec<u16>,
    remote_key: Box<dyn SslPrivateKeyRemote>,
}

impl RemoteSSLPrivateKey {
    /// Creates a key. `remote_key` must be bound.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `remote_key` is not bound, as the C++ DCHECK
    /// does.
    pub fn new(
        provider_name: String,
        algorithm_preferences: Vec<u16>,
        remote_key: Box<dyn SslPrivateKeyRemote>,
    ) -> Self {
        debug_assert!(remote_key.is_bound());
        Self {
            provider_name,
            algorithm_preferences,
            remote_key,
        }
    }

    /// `RemoteSSLPrivateKey::OnDisconnected()`. The C++ only logs a warning
    /// here. Logging is left out of this port, so this does nothing. The port
    /// does not register it as a disconnect handler, so the caller decides
    /// whether to call it.
    pub fn on_disconnected(&self) {}
}

/// The result of a remote `Sign()`, converted to the net error type. Mirrors
/// `RemoteSSLPrivateKey::OnSignComplete()`.
fn on_sign_complete(callback: SignCallback, net_error: i32, signature: Vec<u8>) {
    callback(net_error, &signature);
}

impl SSLPrivateKey for RemoteSSLPrivateKey {
    fn get_provider_name(&self) -> String {
        self.provider_name.clone()
    }

    fn get_algorithm_preferences(&self) -> Vec<u16> {
        self.algorithm_preferences.clone()
    }

    fn sign(&self, algorithm: u16, input: &[u8], callback: SignCallback) {
        if input.len() > MAX_SIGNATURE_INPUT_SIZE {
            callback(ERR_FAILED, &[]);
            return;
        }

        if !self.remote_key.is_bound() || !self.remote_key.is_connected() {
            callback(ERR_FAILED, &[]);
            return;
        }

        let guard = DefaultInvokeIfNotRun {
            callback: Some(callback),
        };
        self.remote_key.sign(
            algorithm,
            input.to_vec(),
            Box::new(move |net_error: i32, signature: Vec<u8>| {
                let mut guard = guard;
                if let Some(callback) = guard.callback.take() {
                    on_sign_complete(callback, net_error, signature);
                }
            }),
        );
    }
}

/// The key as a shared pointer, as the C++ code uses it.
pub fn new_remote_ssl_private_key(
    provider_name: String,
    algorithm_preferences: Vec<u16>,
    remote_key: Box<dyn SslPrivateKeyRemote>,
) -> Arc<RemoteSSLPrivateKey> {
    Arc::new(RemoteSSLPrivateKey::new(
        provider_name,
        algorithm_preferences,
        remote_key,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const TEST_ALGORITHM: u16 = 0x0403; // ecdsa_secp256r1_sha256
    const TEST_SIGNATURE: [u8; 5] = [1, 2, 3, 4, 5];

    #[derive(Default)]
    struct FakeState {
        receiver_bound: bool,
        drop_callback: bool,
        fail_sign: bool,
        last_algorithm: u16,
        last_input: Vec<u8>,
    }

    /// The fake remote key. `bind_new_pipe()` gives a handle to it, as
    /// `BindNewPipeAndPassRemote()` does.
    struct FakeSslPrivateKey {
        state: Arc<Mutex<FakeState>>,
    }

    impl FakeSslPrivateKey {
        fn new() -> Self {
            Self {
                state: Arc::new(Mutex::new(FakeState {
                    receiver_bound: true,
                    ..Default::default()
                })),
            }
        }

        fn bind_new_pipe(&self) -> Box<dyn SslPrivateKeyRemote> {
            self.with_state(|state| state.receiver_bound = true);
            Box::new(FakeRemote {
                state: self.state.clone(),
            })
        }

        fn close_receiver(&self) {
            self.with_state(|state| state.receiver_bound = false);
        }

        fn set_drop_callback(&self, drop_callback: bool) {
            self.with_state(|state| state.drop_callback = drop_callback);
        }

        fn set_fail_sign(&self, fail_sign: bool) {
            self.with_state(|state| state.fail_sign = fail_sign);
        }

        fn last_algorithm(&self) -> u16 {
            self.with_state(|state| state.last_algorithm)
        }

        fn last_input(&self) -> Vec<u8> {
            self.with_state(|state| state.last_input.clone())
        }

        fn with_state<T>(&self, f: impl FnOnce(&mut FakeState) -> T) -> T {
            match self.state.lock() {
                Ok(mut state) => f(&mut state),
                Err(poisoned) => f(&mut poisoned.into_inner()),
            }
        }
    }

    struct FakeRemote {
        state: Arc<Mutex<FakeState>>,
    }

    impl SslPrivateKeyRemote for FakeRemote {
        fn is_bound(&self) -> bool {
            true
        }

        fn is_connected(&self) -> bool {
            match self.state.lock() {
                Ok(state) => state.receiver_bound,
                Err(poisoned) => poisoned.into_inner().receiver_bound,
            }
        }

        fn sign(&self, algorithm: u16, input: Vec<u8>, callback: Box<dyn FnOnce(i32, Vec<u8>)>) {
            let (drop_callback, fail_sign) = {
                let mut state = match self.state.lock() {
                    Ok(state) => state,
                    Err(poisoned) => poisoned.into_inner(),
                };
                state.last_algorithm = algorithm;
                state.last_input = input;
                (state.drop_callback, state.fail_sign)
            };
            if drop_callback {
                // Intentionally drop the callback without running it.
                drop(callback);
                return;
            }
            if fail_sign {
                callback(ERR_FAILED, Vec::new());
            } else {
                callback(net_base_s2::net_error_list::OK, TEST_SIGNATURE.to_vec());
            }
        }
    }

    /// The net error and the signature that `Sign()` gave.
    type Slot = Option<(i32, Vec<u8>)>;

    /// Calls `Sign()` and returns the net error and the signature it gave.
    fn sign_and_wait(key: &RemoteSSLPrivateKey, input: &[u8]) -> (i32, Vec<u8>) {
        let result: Arc<Mutex<Slot>> = Arc::new(Mutex::new(None));
        let sink = result.clone();
        key.sign(
            TEST_ALGORITHM,
            input,
            Box::new(move |net_error: i32, signature: &[u8]| {
                if let Ok(mut slot) = sink.lock() {
                    *slot = Some((net_error, signature.to_vec()));
                }
            }),
        );
        let slot = match result.lock() {
            Ok(slot) => slot.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        slot.unwrap_or((i32::MIN, Vec::new()))
    }

    fn make_key(fake: &FakeSslPrivateKey) -> RemoteSSLPrivateKey {
        RemoteSSLPrivateKey::new(
            "TestProvider".to_owned(),
            vec![TEST_ALGORITHM],
            fake.bind_new_pipe(),
        )
    }

    #[test]
    fn getters_return_configured_values() {
        let fake = FakeSslPrivateKey::new();
        let key = make_key(&fake);

        assert_eq!("TestProvider", key.get_provider_name());
        assert_eq!(vec![TEST_ALGORITHM], key.get_algorithm_preferences());
    }

    #[test]
    fn sign_success() {
        let fake = FakeSslPrivateKey::new();
        let key = make_key(&fake);

        let input_data = b"hello".to_vec();
        let (net_error, signature) = sign_and_wait(&key, &input_data);

        assert_eq!(net_base_s2::net_error_list::OK, net_error);
        assert_eq!(TEST_SIGNATURE.to_vec(), signature);
        assert_eq!(TEST_ALGORITHM, fake.last_algorithm());
        assert_eq!(input_data, fake.last_input());
    }

    #[test]
    fn sign_fails_when_remote_fails() {
        let fake = FakeSslPrivateKey::new();
        fake.set_fail_sign(true);
        let key = make_key(&fake);

        let (net_error, signature) = sign_and_wait(&key, b"test");

        assert_eq!(ERR_FAILED, net_error);
        assert!(signature.is_empty());
    }

    #[test]
    fn sign_rejects_oversized_input() {
        let fake = FakeSslPrivateKey::new();
        let key = make_key(&fake);

        let oversized_input = vec![0xAA; MAX_SIGNATURE_INPUT_SIZE + 1];
        let (net_error, signature) = sign_and_wait(&key, &oversized_input);

        assert_eq!(ERR_FAILED, net_error);
        assert!(signature.is_empty());
        assert!(fake.last_input().is_empty());
    }

    #[test]
    fn sign_fails_when_disconnected_before_sign() {
        let fake = FakeSslPrivateKey::new();
        let remote = fake.bind_new_pipe();
        fake.close_receiver();

        let key = RemoteSSLPrivateKey::new("TestProvider".to_owned(), vec![TEST_ALGORITHM], remote);

        let (net_error, signature) = sign_and_wait(&key, b"data");

        assert_eq!(ERR_FAILED, net_error);
        assert!(signature.is_empty());
    }

    #[test]
    fn disconnect_during_sign_in_flight_fails_sign() {
        let fake = FakeSslPrivateKey::new();
        let key = make_key(&fake);

        fake.set_drop_callback(true);

        let input_data = b"pending".to_vec();
        let (net_error, signature) = sign_and_wait(&key, &input_data);
        fake.close_receiver();

        assert_eq!(ERR_FAILED, net_error);
        assert!(signature.is_empty());
    }

    #[test]
    fn destroy_object_during_sign_in_flight_fails_sign() {
        let fake = FakeSslPrivateKey::new();
        let key = make_key(&fake);

        fake.set_drop_callback(true);

        let input_data = b"pending".to_vec();
        let (net_error, signature) = sign_and_wait(&key, &input_data);
        drop(key);

        assert_eq!(ERR_FAILED, net_error);
        assert!(signature.is_empty());
    }
}
