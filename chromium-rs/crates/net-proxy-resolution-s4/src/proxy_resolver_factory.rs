// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_resolver_factory.{h,cc}`.
//!
//! `ProxyResolverFactory` is the trait that creates a `ProxyResolver` from a
//! PAC script. The C++ base class keeps the `expects_pac_bytes` flag; that
//! flag is kept here by [`ProxyResolverFactoryBase`], which implementors embed.
//! The method signatures are the same as those of the factory trait in
//! `net-proxy-resolution-s2`.

use std::sync::Arc;

use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_proxy_resolution_s1::pac_file_data::PacFileData;
use net_proxy_resolution_s1::proxy_resolver::ProxyResolver;

/// `ProxyResolverFactory::Request`: a handle to a request for a resolver.
/// Dropping it cancels the request. The C++ class has no methods, only its
/// destructor, so this trait has none either.
pub trait ProxyResolverFactoryRequest {}

/// `net::ProxyResolverFactory`.
pub trait ProxyResolverFactory {
    /// `expects_pac_bytes()`: see [`ProxyResolverFactoryBase::new`].
    fn expects_pac_bytes(&self) -> bool;

    /// `CreateProxyResolver`. If the request completes asynchronously, it
    /// returns `ERR_IO_PENDING` (-1) and runs `callback` with the result.
    /// If the result is OK, `resolver` holds the resolver. In the asynchronous
    /// case `request` is written, and dropping it cancels the request.
    fn create_proxy_resolver(
        &mut self,
        pac_script: &Arc<PacFileData>,
        resolver: &mut Option<Box<dyn ProxyResolver>>,
        callback: CompletionOnceCallback,
        request: &mut Option<Box<dyn ProxyResolverFactoryRequest>>,
    ) -> i32;
}

/// The state of the C++ `ProxyResolverFactory` base class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProxyResolverFactoryBase {
    expects_pac_bytes: bool,
}

impl ProxyResolverFactoryBase {
    /// `ProxyResolverFactory(bool expects_pac_bytes)`. The PAC script backend
    /// is given to the factory either as a URL or as the script text. If
    /// `expects_pac_bytes` is true, the `PacFileData` passed to
    /// `create_proxy_resolver` must hold the script bytes, not only the URL.
    pub fn new(expects_pac_bytes: bool) -> Self {
        Self { expects_pac_bytes }
    }

    /// `expects_pac_bytes()`.
    pub fn expects_pac_bytes(&self) -> bool {
        self.expects_pac_bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expects_pac_bytes_is_kept() {
        assert!(ProxyResolverFactoryBase::new(true).expects_pac_bytes());
        assert!(!ProxyResolverFactoryBase::new(false).expects_pac_bytes());
    }
}
