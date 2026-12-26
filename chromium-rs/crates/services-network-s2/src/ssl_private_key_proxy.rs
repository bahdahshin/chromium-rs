// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/ssl_private_key_proxy.{h,cc}`.
//!
//! The proxy signs with a key that lives in another process, through a mojo
//! remote. The C++ proxy is reference counted, and each pending `Sign` holds a
//! reference, so the proxy lives until the signature arrives or the pipe goes.
//! Here a pending `Sign` holds an `Rc<SSLPrivateKeyProxy>` in its reply, and
//! the disconnect handler holds a `Weak`.
//!
//! The C++ `WrapCallbackWithDefaultInvokeIfNotRun` runs the callback with
//! `ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY` when the reply is dropped without
//! a result. Here the reply's `Drop` does that. When the remote disconnects,
//! the C++ drops the pending replies, so the proxy runs the callbacks of the
//! pending `Sign` calls at that point.
//!
//! The C++ `SingleThreadTaskRunner::GetCurrentDefault()` is the [`TaskQueue`]
//! that the proxy is given.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::url_loader_network_service_observer::SSLPrivateKey as MojomSSLPrivateKey;
use net_base_s2::net_error_list::{Error, ERR_IO_PENDING, ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY};
use net_url_request_s3::ssl_private_key::{SSLPrivateKey, SignCallback};

/// The callback of one `Sign` call. It is taken out by whichever of the reply,
/// the reply's drop, or the disconnect runs it first.
type PendingSign = Rc<RefCell<Option<SignCallback>>>;

/// `network::SSLPrivateKeyProxy`.
pub struct SSLPrivateKeyProxy {
    weak_self: Weak<Self>,
    provider_name: String,
    algorithm_preferences: Vec<u16>,
    /// `ssl_private_key_`. It is taken when the remote disconnects.
    ssl_private_key: RefCell<Option<Rc<Remote<dyn MojomSSLPrivateKey>>>>,
    /// The `Sign` calls that have not got a reply.
    pending: RefCell<Vec<PendingSign>>,
    task_queue: TaskQueue,
}

/// The reply of one `Sign` call. It keeps the proxy alive while the call is
/// pending. Dropped without a reply, it runs the callback with the default
/// error.
struct SignReply {
    /// Keeps the proxy alive while the call is pending.
    _proxy: Rc<SSLPrivateKeyProxy>,
    callback: PendingSign,
}

impl Drop for SignReply {
    fn drop(&mut self) {
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY, &[]);
        }
    }
}

impl SSLPrivateKeyProxy {
    /// `SSLPrivateKeyProxy(provider_name, algorithm_preferences, ssl_private_key)`.
    /// `ssl_private_key` is `None` for a null remote.
    pub fn new(
        provider_name: &str,
        algorithm_preferences: &[u16],
        ssl_private_key: Option<PendingRemote<dyn MojomSSLPrivateKey>>,
        task_queue: TaskQueue,
    ) -> Rc<Self> {
        let proxy = Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            provider_name: provider_name.to_string(),
            algorithm_preferences: algorithm_preferences.to_vec(),
            ssl_private_key: RefCell::new(ssl_private_key.map(|remote| Rc::new(remote.bind()))),
            pending: RefCell::new(Vec::new()),
            task_queue,
        });
        let remote = proxy.ssl_private_key.borrow().clone();
        if let Some(remote) = remote {
            let weak = Rc::downgrade(&proxy);
            remote.set_disconnect_handler(move || {
                if let Some(proxy) = weak.upgrade() {
                    proxy.handle_ssl_private_key_error();
                }
            });
        }
        proxy
    }

    /// `HandleSSLPrivateKeyError`: the remote disconnected. The remote is
    /// dropped, and the pending `Sign` calls get the default error.
    fn handle_ssl_private_key_error(&self) {
        let remote = self.ssl_private_key.borrow_mut().take();
        let pending = std::mem::take(&mut *self.pending.borrow_mut());
        drop(remote);
        for callback in pending {
            let callback = callback.borrow_mut().take();
            if let Some(callback) = callback {
                callback(ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY, &[]);
            }
        }
    }

    /// `Callback`: the reply of the remote. `net_error` is `OK` or an error.
    fn on_reply(reply: SignReply, net_error: i32, input: &[u8]) {
        debug_assert!(net_error <= 0);
        debug_assert!(net_error != ERR_IO_PENDING);
        let callback = reply.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(net_error as Error, input);
        }
    }
}

impl SSLPrivateKey for SSLPrivateKeyProxy {
    /// `GetProviderName`.
    fn get_provider_name(&self) -> String {
        self.provider_name.clone()
    }

    /// `GetAlgorithmPreferences`.
    fn get_algorithm_preferences(&self) -> Vec<u16> {
        self.algorithm_preferences.clone()
    }

    /// `Sign`. The callback is never run inside this call: it is posted when
    /// there is no connected remote.
    fn sign(&self, algorithm: u16, input: &[u8], callback: SignCallback) {
        let remote = self.ssl_private_key.borrow().clone();
        let remote = match remote {
            Some(remote) if remote.is_connected() => remote,
            _ => {
                self.task_queue
                    .post(move || callback(ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY, &[]));
                return;
            }
        };
        let Some(proxy) = self.weak_self.upgrade() else {
            // The proxy is alive while its method runs, so this is not reached.
            self.task_queue
                .post(move || callback(ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY, &[]));
            return;
        };
        let pending: PendingSign = Rc::new(RefCell::new(Some(callback)));
        {
            let mut calls = self.pending.borrow_mut();
            calls.retain(|call| call.borrow().is_some());
            calls.push(Rc::clone(&pending));
        }
        let reply = SignReply {
            _proxy: proxy,
            callback: pending,
        };
        let input = input.to_vec();
        remote.call(move |key| {
            key.sign(
                algorithm,
                input,
                Box::new(move |net_error, signature: Vec<u8>| {
                    SSLPrivateKeyProxy::on_reply(reply, net_error, &signature);
                }),
            );
        });
    }
}

#[cfg(test)]
mod tests {
    /// The callback of a mojo sign call that is still in flight.
    type PendingSignCallback = Box<dyn FnOnce(i32, Vec<u8>)>;

    use std::cell::{Cell, RefCell};

    use chromium_mojom::bindings::{pipe, Receiver};
    use net_base_s2::net_error_list::OK;
    use net_url_request_s3::ssl_private_key::SSL_SIGN_RSA_PSS_SHA256;

    use super::*;

    /// `SSL_SIGN_RSA_PSS_RSAE_SHA256`: the name that BoringSSL gives to the
    /// same code point as `SSL_SIGN_RSA_PSS_SHA256`.
    const SSL_SIGN_RSA_PSS_RSAE_SHA256: u16 = SSL_SIGN_RSA_PSS_SHA256;
    /// `SSL_SIGN_RSA_PKCS1_SHA256`.
    const SSL_SIGN_RSA_PKCS1_SHA256: u16 =
        net_url_request_s3::ssl_private_key::SSL_SIGN_RSA_PKCS1_SHA256;

    /// The result of a `Sign` call: the error, and the signature.
    type SignResult = Rc<RefCell<Option<(Error, Vec<u8>)>>>;

    /// A callback that stores its result.
    fn recording_callback(result: &SignResult) -> SignCallback {
        let result = Rc::clone(result);
        Box::new(move |error, signature: &[u8]| {
            *result.borrow_mut() = Some((error, signature.to_vec()));
        })
    }

    /// The mojo implementation of the tests. It keeps the reply of a `Sign`
    /// call, and sends it when the test asks.
    #[derive(Default)]
    struct DeferredMojoSSLPrivateKey {
        last_algorithm: Cell<u16>,
        last_input: RefCell<Vec<u8>>,
        pending_callback: RefCell<Option<PendingSignCallback>>,
        sign_requested: Cell<bool>,
    }

    impl DeferredMojoSSLPrivateKey {
        fn complete_sign(&self, net_error: i32, signature: Vec<u8>) {
            let callback = self.pending_callback.borrow_mut().take();
            let Some(callback) = callback else {
                panic!("CompleteSign needs a pending Sign call");
            };
            callback(net_error, signature);
        }
    }

    impl MojomSSLPrivateKey for DeferredMojoSSLPrivateKey {
        fn sign(&self, algorithm: u16, input: Vec<u8>, callback: Box<dyn FnOnce(i32, Vec<u8>)>) {
            self.last_algorithm.set(algorithm);
            *self.last_input.borrow_mut() = input;
            *self.pending_callback.borrow_mut() = Some(callback);
            self.sign_requested.set(true);
        }
    }

    /// The queue that delivers the calls, the mojo implementation, and its
    /// receiver. Dropping the receiver closes the pipe.
    struct Fixture {
        queue: TaskQueue,
        implementation: Rc<DeferredMojoSSLPrivateKey>,
        receiver: Option<Receiver<dyn MojomSSLPrivateKey>>,
        remote: Option<PendingRemote<dyn MojomSSLPrivateKey>>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let implementation = Rc::new(DeferredMojoSSLPrivateKey::default());
            let (remote, pending_receiver) = pipe::<dyn MojomSSLPrivateKey>(&queue);
            let receiver =
                pending_receiver.bind(Rc::clone(&implementation) as Rc<dyn MojomSSLPrivateKey>);
            Self {
                queue,
                implementation,
                receiver: Some(receiver),
                remote: Some(remote),
            }
        }

        /// `WaitForSignRequest`: runs the queue until the call has arrived.
        fn wait_for_sign_request(&self) {
            self.queue.run_until_idle();
            assert!(self.implementation.sign_requested.get());
        }

        /// `ClosePipe`.
        fn close_pipe(&mut self) {
            self.receiver = None;
        }

        fn proxy(&mut self, prefs: &[u16]) -> Rc<SSLPrivateKeyProxy> {
            SSLPrivateKeyProxy::new(
                "TestProvider",
                prefs,
                self.remote.take(),
                self.queue.clone(),
            )
        }
    }

    #[test]
    fn sign_success() {
        let mut fixture = Fixture::new();
        let algorithms = [SSL_SIGN_RSA_PSS_RSAE_SHA256, SSL_SIGN_RSA_PKCS1_SHA256];
        let proxy = fixture.proxy(&algorithms);
        assert_eq!(proxy.get_provider_name(), "TestProvider");
        assert_eq!(proxy.get_algorithm_preferences(), algorithms.to_vec());

        let input = vec![1, 2, 3, 4];
        let signature = vec![9, 8, 7, 6];
        let result = Rc::new(RefCell::new(None));
        proxy.sign(
            SSL_SIGN_RSA_PSS_RSAE_SHA256,
            &input,
            recording_callback(&result),
        );
        fixture.wait_for_sign_request();
        assert_eq!(
            fixture.implementation.last_algorithm.get(),
            SSL_SIGN_RSA_PSS_RSAE_SHA256
        );
        assert_eq!(*fixture.implementation.last_input.borrow(), input);
        assert!(result.borrow().is_none());

        fixture.implementation.complete_sign(OK, signature.clone());
        assert_eq!(*result.borrow(), Some((OK, signature)));
    }

    #[test]
    fn sign_when_pipe_already_disconnected() {
        let mut fixture = Fixture::new();
        let proxy = fixture.proxy(&[SSL_SIGN_RSA_PSS_RSAE_SHA256]);

        // Disconnect the pipe, and see the disconnect handler run: the first
        // Sign() fails with ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY.
        let input = vec![1, 2, 3, 4];
        let disconnect_result = Rc::new(RefCell::new(None));
        proxy.sign(
            SSL_SIGN_RSA_PSS_RSAE_SHA256,
            &input,
            recording_callback(&disconnect_result),
        );
        fixture.close_pipe();
        fixture.queue.run_until_idle();
        assert_eq!(
            disconnect_result.borrow().as_ref().map(|result| result.0),
            Some(ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY)
        );

        // The next Sign() does not run its callback synchronously.
        let callback_ran_synchronously = Rc::new(Cell::new(false));
        let sign_result = Rc::new(RefCell::new(None));
        let flag = Rc::clone(&callback_ran_synchronously);
        let inner = recording_callback(&sign_result);
        proxy.sign(
            SSL_SIGN_RSA_PSS_RSAE_SHA256,
            &input,
            Box::new(move |error, signature: &[u8]| {
                flag.set(true);
                inner(error, signature);
            }),
        );
        assert!(!callback_ran_synchronously.get());
        fixture.queue.run_until_idle();
        assert!(callback_ran_synchronously.get());
        assert_eq!(
            *sign_result.borrow(),
            Some((ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY, Vec::new()))
        );
    }

    #[test]
    fn sign_with_null_remote() {
        let queue = TaskQueue::default();
        let proxy = SSLPrivateKeyProxy::new(
            "TestProvider",
            &[SSL_SIGN_RSA_PSS_RSAE_SHA256],
            None,
            queue.clone(),
        );
        let input = vec![1, 2, 3];
        let result = Rc::new(RefCell::new(None));
        proxy.sign(
            SSL_SIGN_RSA_PSS_RSAE_SHA256,
            &input,
            recording_callback(&result),
        );
        queue.run_until_idle();
        assert_eq!(
            *result.borrow(),
            Some((ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY, Vec::new()))
        );
    }

    #[test]
    fn sign_disconnected_while_in_flight() {
        let mut fixture = Fixture::new();
        let proxy = fixture.proxy(&[SSL_SIGN_RSA_PSS_RSAE_SHA256]);
        let input = vec![5, 6, 7, 8];
        let result = Rc::new(RefCell::new(None));
        proxy.sign(
            SSL_SIGN_RSA_PSS_RSAE_SHA256,
            &input,
            recording_callback(&result),
        );
        // The call is in flight once the receiver has it.
        fixture.wait_for_sign_request();
        assert!(result.borrow().is_none());

        // Close the pipe without a reply: the callback gets the error.
        fixture.close_pipe();
        fixture.queue.run_until_idle();
        assert_eq!(
            *result.borrow(),
            Some((ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY, Vec::new()))
        );
    }

    #[test]
    fn sign_disconnected_while_in_flight_after_external_ref_dropped() {
        let mut fixture = Fixture::new();
        let proxy = fixture.proxy(&[SSL_SIGN_RSA_PSS_RSAE_SHA256]);
        let input = vec![5, 6, 7, 8];
        let result = Rc::new(RefCell::new(None));
        proxy.sign(
            SSL_SIGN_RSA_PSS_RSAE_SHA256,
            &input,
            recording_callback(&result),
        );
        // The pending call keeps the proxy alive.
        drop(proxy);
        fixture.wait_for_sign_request();
        fixture.close_pipe();
        fixture.queue.run_until_idle();
        assert_eq!(
            *result.borrow(),
            Some((ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY, Vec::new()))
        );
    }
}
