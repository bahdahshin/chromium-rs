// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/module/net_module.h` and `net/base/module/net_module.cc`.
//!
//! The C++ keeps one resource provider in a static variable, which is one for
//! the whole process. Here it is a `static` `Mutex`, because a function pointer
//! can be shared between threads. The ref-counted bytes that the C++ returns are
//! `Rc<[u8]>`, which stay on the thread that asked for them.

use std::rc::Rc;
use std::sync::Mutex;

/// A function that returns the resource with `key`, or `None`.
pub type ResourceProvider = fn(key: i32) -> Option<Rc<[u8]>>;

/// The resource provider of the process. `None` until one is set.
static RESOURCE_PROVIDER: Mutex<Option<ResourceProvider>> = Mutex::new(None);

/// The resource provider of the net module.
pub struct NetModule;

impl NetModule {
    /// Sets the function to call when the net module needs resources.
    pub fn set_resource_provider(func: Option<ResourceProvider>) {
        let mut provider = RESOURCE_PROVIDER
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *provider = func;
    }

    /// Calls the resource provider, if there is one, to get the resource with
    /// `key`. Returns `None` if the resource does not exist or if there is no
    /// resource provider.
    pub fn get_resource(key: i32) -> Option<Rc<[u8]>> {
        let provider = *RESOURCE_PROVIDER
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        provider.and_then(|provider| provider(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(key: i32) -> Option<Rc<[u8]>> {
        if key == 7 {
            Some(Rc::from(&b"seven"[..]))
        } else {
            None
        }
    }

    /// The provider is one for the process, and the tests of this module run on
    /// several threads, so the states are checked in one test, in order.
    #[test]
    fn provider_is_set_for_the_process() {
        NetModule::set_resource_provider(None);
        assert!(NetModule::get_resource(7).is_none());

        NetModule::set_resource_provider(Some(provider));
        assert_eq!(
            Some(b"seven".as_slice()),
            NetModule::get_resource(7).as_deref()
        );
        assert!(NetModule::get_resource(8).is_none());

        // A provider set on another thread is seen here too.
        std::thread::spawn(|| NetModule::set_resource_provider(None))
            .join()
            .expect("the thread finishes");
        assert!(NetModule::get_resource(7).is_none());
    }
}
