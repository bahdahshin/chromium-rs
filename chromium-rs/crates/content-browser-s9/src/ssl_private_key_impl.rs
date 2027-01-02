// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/ssl_private_key_impl.h` and `.cc`.
//!
//! `SSLPrivateKeyImpl` is the browser side of `network::mojom::SSLPrivateKey`:
//! it signs with a `net::SSLPrivateKey` for the network service.
//!
//! The C++ `WrapCallbackWithDefaultInvokeIfNotRun` runs the reply with
//! `ERR_FAILED` and an empty signature when the callback is dropped without
//! running. Here the reply holds the mojo callback in a guard whose `Drop`
//! does that.

use std::sync::Arc;

use chromium_mojom::services::network::public::mojom::url_loader_network_service_observer::SSLPrivateKey as MojomSSLPrivateKey;
use net_base_s2::net_error_list::ERR_FAILED;
use net_url_request_s3::ssl_private_key::SSLPrivateKey;

/// The mojo callback of `Sign`: gets the net error and the signature.
type SignReply = Box<dyn FnOnce(i32, Vec<u8>)>;

/// The mojo reply of `Sign`. It replies with `ERR_FAILED` and an empty
/// signature if it is dropped without a result.
struct DefaultInvokeIfNotRun {
    callback: Option<SignReply>,
}

impl DefaultInvokeIfNotRun {
    fn take(&mut self) -> Option<SignReply> {
        self.callback.take()
    }
}

impl Drop for DefaultInvokeIfNotRun {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            callback(ERR_FAILED, Vec::new());
        }
    }
}

/// `SSLPrivateKeyImpl`.
pub struct SSLPrivateKeyImpl {
    ssl_private_key: Arc<dyn SSLPrivateKey>,
}

impl SSLPrivateKeyImpl {
    /// The constructor.
    pub fn new(ssl_private_key: Arc<dyn SSLPrivateKey>) -> Self {
        SSLPrivateKeyImpl { ssl_private_key }
    }
}

impl MojomSSLPrivateKey for SSLPrivateKeyImpl {
    /// `Sign`: signs `input` with `algorithm` and replies with the net error
    /// and the signature.
    fn sign(&self, algorithm: u16, input: Vec<u8>, callback: Box<dyn FnOnce(i32, Vec<u8>)>) {
        // In some cases, `ssl_private_key_` may abandon the callback. See
        // https://crbug.com/40651689.
        let mut guard = DefaultInvokeIfNotRun {
            callback: Some(callback),
        };
        self.ssl_private_key.sign(
            algorithm,
            &input,
            Box::new(move |net_error, signature: &[u8]| {
                if let Some(callback) = guard.take() {
                    callback(net_error, signature.to_vec());
                }
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::{ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED, OK};
    use net_url_request_s3::ssl_private_key::SignCallback;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Mutex;

    /// Answers every `sign` with `reply`, and records the calls.
    struct FakeKey {
        reply: Option<(i32, Vec<u8>)>,
        calls: Mutex<Vec<(u16, Vec<u8>)>>,
    }

    impl SSLPrivateKey for FakeKey {
        fn get_provider_name(&self) -> String {
            String::new()
        }

        fn get_algorithm_preferences(&self) -> Vec<u16> {
            Vec::new()
        }

        fn sign(&self, algorithm: u16, input: &[u8], callback: SignCallback) {
            self.calls
                .lock()
                .expect("the calls are not poisoned")
                .push((algorithm, input.to_vec()));
            match &self.reply {
                Some((error, signature)) => callback(*error, signature),
                // Drops the callback without running it.
                None => drop(callback),
            }
        }
    }

    /// The replies of the mojo callback, in order.
    type Replies = Rc<RefCell<Vec<(i32, Vec<u8>)>>>;

    fn reply_recorder(replies: &Replies) -> Box<dyn FnOnce(i32, Vec<u8>)> {
        let replies = replies.clone();
        Box::new(move |error, signature| replies.borrow_mut().push((error, signature)))
    }

    #[test]
    fn sign_passes_the_algorithm_and_input_and_replies_with_the_signature() {
        let key = Arc::new(FakeKey {
            reply: Some((OK, vec![1, 2, 3])),
            calls: Mutex::default(),
        });
        let impl_ = SSLPrivateKeyImpl::new(key.clone());
        let replies = Replies::default();
        impl_.sign(0x0804, vec![9, 8], reply_recorder(&replies));
        assert_eq!(
            *key.calls.lock().expect("the calls are not poisoned"),
            vec![(0x0804, vec![9, 8])]
        );
        assert_eq!(*replies.borrow(), vec![(OK, vec![1, 2, 3])]);
    }

    #[test]
    fn sign_passes_an_error_through() {
        let key = Arc::new(FakeKey {
            reply: Some((ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED, Vec::new())),
            calls: Mutex::default(),
        });
        let impl_ = SSLPrivateKeyImpl::new(key);
        let replies = Replies::default();
        impl_.sign(0x0401, Vec::new(), reply_recorder(&replies));
        assert_eq!(
            *replies.borrow(),
            vec![(ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED, Vec::new())]
        );
    }

    #[test]
    fn an_abandoned_sign_replies_with_err_failed() {
        let key = Arc::new(FakeKey {
            reply: None,
            calls: Mutex::default(),
        });
        let impl_ = SSLPrivateKeyImpl::new(key.clone());
        let replies = Replies::default();
        impl_.sign(0x0401, vec![7], reply_recorder(&replies));
        assert_eq!(
            key.calls.lock().expect("the calls are not poisoned").len(),
            1
        );
        assert_eq!(*replies.borrow(), vec![(ERR_FAILED, Vec::new())]);
    }
}
