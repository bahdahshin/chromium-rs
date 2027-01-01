// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/module/net_module.h` and `net/base/module/net_module.cc`.
//!
//! The C++ keeps one resource provider in a static variable. Here it is kept
//! per thread, as a `thread_local`, so that tests do not share it. The
//! ref-counted bytes that the C++ returns are `Rc<[u8]>`.

use std::cell::Cell;
use std::rc::Rc;

/// A function that returns the resource with `key`, or `None`.
pub type ResourceProvider = fn(key: i32) -> Option<Rc<[u8]>>;

thread_local! {
    static RESOURCE_PROVIDER: Cell<Option<ResourceProvider>> = const { Cell::new(None) };
}

/// The resource provider of the net module.
pub struct NetModule;

impl NetModule {
    /// Sets the function to call when the net module needs resources.
    pub fn set_resource_provider(func: Option<ResourceProvider>) {
        RESOURCE_PROVIDER.with(|provider| provider.set(func));
    }

    /// Calls the resource provider, if there is one, to get the resource with
    /// `key`. Returns `None` if the resource does not exist or if there is no
    /// resource provider.
    pub fn get_resource(key: i32) -> Option<Rc<[u8]>> {
        RESOURCE_PROVIDER
            .with(Cell::get)
            .and_then(|provider| provider(key))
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

    #[test]
    fn no_provider_gives_nothing() {
        NetModule::set_resource_provider(None);
        assert!(NetModule::get_resource(7).is_none());
    }

    #[test]
    fn provider_is_called() {
        NetModule::set_resource_provider(Some(provider));
        assert_eq!(
            Some(b"seven".as_slice()),
            NetModule::get_resource(7).as_deref()
        );
        assert!(NetModule::get_resource(8).is_none());
        NetModule::set_resource_provider(None);
    }
}
